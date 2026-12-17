mod parse;
#[cfg(test)]
mod tests;

use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use async_trait::async_trait;
use reqwest::Client;
use serde_json::Value;
use tokio::sync::Mutex;
use url::Url;

use crate::{
    config::PublicOnlyDnsResolver,
    model::{PlaybackCapability, PlaybackSource, ProviderKind, TrackRef},
    provider::{
        ArtistProfile, Attribution, CollectionItem, CollectionKind, ExternalLink, ImportedPlaylist,
        MusicProvider, SearchPage,
    },
};

pub use parse::{
    VkImportTarget, VkProfileTarget, base_audio_pair, extract_vk_artist_images, map_vk_audio_item,
    parse_vk_playlist_url, parse_vk_profile_input,
};

const VK_API_BASE: &str = "https://api.vk.com/method/";
const VK_API_VERSION: &str = "5.199";
pub const VK_ANDROID_UA: &str =
    "VKAndroidApp/8.99-19234 (Android 13; SDK 33; arm64-v8a; Pixel 7; ru; 2400x1080)";

/// Жёсткий интервал между вызовами `api.vk.com` (≤ 2.5 req/s) для защиты гостевого пула от flood control.
const VK_MIN_CALL_INTERVAL: Duration = Duration::from_millis(380);
const VK_PAGE_SIZE: usize = 200;
const VK_MAX_IMPORT_TRACKS: usize = 3_000;

static VK_RATE_GATE: OnceLock<Mutex<Instant>> = OnceLock::new();

async fn wait_vk_rate_slot() {
    let gate = VK_RATE_GATE
        .get_or_init(|| Mutex::new(Instant::now() - Duration::from_secs(10)));
    let mut last = gate.lock().await;
    let now = Instant::now();
    if let Some(rem) = VK_MIN_CALL_INTERVAL.checked_sub(now.saturating_duration_since(*last))
        && !rem.is_zero()
    {
        tokio::time::sleep(rem).await;
    }
    *last = Instant::now();
}

pub struct VkMusicProvider {
    http: Client,
    token: String,
}

impl VkMusicProvider {
    pub fn new(token: impl AsRef<str>) -> Result<Self> {
        Self::with_proxy(token, None)
    }

    pub fn with_proxy(token: impl AsRef<str>, proxy: Option<&str>) -> Result<Self> {
        let token = extract_vk_token(token.as_ref()).to_string();
        if token.is_empty() {
            bail!("VK Музыка: пустой токен доступа");
        }
        let mut builder = Client::builder()
            .user_agent(VK_ANDROID_UA)
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(20))
            .redirect(reqwest::redirect::Policy::none());
        if let Some(p) = proxy.map(str::trim).filter(|s| !s.is_empty()) {
            builder = builder
                .proxy(reqwest::Proxy::all(p).context("не удалось разобрать vk_proxy")?);
        } else {
            builder = builder.dns_resolver(Arc::new(PublicOnlyDnsResolver::server_strict()));
        }
        let http = builder
            .build()
            .context("Не удалось создать HTTP-клиент VK Музыки")?;
        Ok(Self { http, token })
    }

    pub async fn probe(&self) -> Result<()> {
        let _ = self.call_api("users.get", &[]).await?;
        Ok(())
    }

    async fn call_api(&self, method: &str, params: &[(&str, String)]) -> Result<Value> {
        wait_vk_rate_slot().await;

        let mut form: Vec<(&str, String)> = Vec::with_capacity(params.len() + 2);
        for (k, v) in params {
            form.push((*k, v.clone()));
        }
        form.push(("access_token", self.token.clone()));
        form.push(("v", VK_API_VERSION.to_string()));

        let url = format!("{VK_API_BASE}{method}");
        let resp = self
            .http
            .post(&url)
            .header(reqwest::header::USER_AGENT, VK_ANDROID_UA)
            .form(&form)
            .send()
            .await
            .with_context(|| format!("VK API: ошибка сети при вызове {method}"))?;

        let status = resp.status();
        let text = resp
            .text()
            .await
            .with_context(|| format!("VK API: ошибка чтения ответа {method}"))?;
        if !status.is_success() {
            bail!("VK API {method}: HTTP {status}");
        }
        let json: Value = serde_json::from_str(&text)
            .with_context(|| format!("VK API {method}: некорректный JSON"))?;

        if let Some(err) = json.get("error") {
            let code = err.get("error_code").and_then(Value::as_i64).unwrap_or(0);
            let msg = err
                .get("error_msg")
                .and_then(Value::as_str)
                .unwrap_or("неизвестная ошибка VK");
            return Err(format_vk_error(method, code, msg));
        }

        json.get("response")
            .cloned()
            .with_context(|| format!("VK API {method}: отсутствует поле response"))
    }

    async fn resolve_screen_name(&self, screen_name: &str) -> Result<i64> {
        let resp = self
            .call_api(
                "utils.resolveScreenName",
                &[("screen_name", screen_name.to_string())],
            )
            .await?;
        let obj_type = resp
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let obj_id = resp
            .get("object_id")
            .and_then(Value::as_i64)
            .filter(|&id| id > 0)
            .with_context(|| format!("Профиль ВКонтакте «{screen_name}» не найден"))?;
        match obj_type {
            "user" => Ok(obj_id),
            "group" | "page" | "event" => Ok(-obj_id),
            _ => bail!("Ссылка «{screen_name}» не является профилем или сообществом ВКонтакте"),
        }
    }

    async fn fetch_audio_pages(
        &self,
        owner_id: i64,
        playlist_id: Option<i64>,
        access_key: Option<&str>,
        max_tracks: usize,
    ) -> Result<Vec<TrackRef>> {
        let mut tracks = Vec::new();
        let mut offset = 0usize;

        while tracks.len() < max_tracks {
            let remaining = max_tracks - tracks.len();
            let count = remaining.min(VK_PAGE_SIZE);
            let mut params = vec![
                ("owner_id", owner_id.to_string()),
                ("count", count.to_string()),
                ("offset", offset.to_string()),
            ];
            if let Some(pl_id) = playlist_id {
                params.push(("album_id", pl_id.to_string()));
            }
            if let Some(key) = access_key {
                params.push(("access_key", key.to_string()));
            }

            let resp = self.call_api("audio.get", &params).await?;
            let total = resp.get("count").and_then(Value::as_u64).unwrap_or(0) as usize;
            let Some(items) = resp.get("items").and_then(Value::as_array) else {
                break;
            };
            if items.is_empty() {
                break;
            }
            for item in items {
                if let Some(track) = map_vk_audio_item(item) {
                    tracks.push(track);
                }
            }
            offset += items.len();
            if offset >= total || items.len() < count {
                break;
            }
        }

        Ok(tracks)
    }

    fn build_playback_source(url_str: &str, duration_ms: Option<u64>) -> Result<PlaybackSource> {
        let parsed = Url::parse(url_str.trim()).context("VK: некорректный URL аудиопотока")?;
        let lower = parsed.as_str().to_ascii_lowercase();
        let is_hls = lower.contains(".m3u8");
        let mime_type = if is_hls {
            Some("application/vnd.apple.mpegurl".to_string())
        } else {
            Some("audio/mpeg".to_string())
        };
        let mut headers = BTreeMap::new();
        headers.insert("User-Agent".to_string(), VK_ANDROID_UA.to_string());
        Ok(PlaybackSource {
            url: parsed,
            headers,
            mime_type,
            supports_range: !is_hls,
            expires_at_ms: None,
            capability: PlaybackCapability::Full,
            duration_ms,
            content_length: None,
        })
    }

    fn map_vk_release_item(
        item: &Value,
        kind: CollectionKind,
        for_artist_page: bool,
    ) -> Option<CollectionItem> {
        let owner_id = item.get("owner_id").and_then(Value::as_i64)?;
        let pl_id = item.get("id").and_then(Value::as_i64)?;
        let title = item.get("title").and_then(Value::as_str)?.trim();
        if title.is_empty() {
            return None;
        }
        let access_key = item
            .get("access_key")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let path_kind = if kind == CollectionKind::Album {
            "album"
        } else {
            "playlist"
        };
        let web_str = match access_key {
            Some(k) => format!("https://vk.com/music/{path_kind}/{owner_id}_{pl_id}_{k}"),
            None => format!("https://vk.com/music/{path_kind}/{owner_id}_{pl_id}"),
        };
        let web_url = Url::parse(&web_str).ok()?;
        let artwork_url = item
            .get("photo")
            .and_then(parse::extract_thumb_url)
            .or_else(|| {
                item.get("thumbs")
                    .and_then(Value::as_array)
                    .and_then(|arr| arr.first())
                    .and_then(parse::extract_thumb_url)
            });
        let track_count = item.get("count").and_then(Value::as_u64).unwrap_or(0) as usize;
        let year = item
            .get("year")
            .and_then(Value::as_u64)
            .filter(|&y| (1900..=2100).contains(&y));

        let subtitle = if for_artist_page && kind == CollectionKind::Album {
            let release_type = if track_count <= 3 {
                "Single"
            } else if track_count <= 6 {
                "EP"
            } else {
                "Album"
            };
            match year {
                Some(y) => format!("{y} • {release_type}"),
                None => release_type.to_string(),
            }
        } else {
            let artists_str = item
                .get("main_artists")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|a| a.get("name").and_then(Value::as_str))
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .filter(|s| !s.is_empty());
            match (artists_str, year) {
                (Some(a), Some(y)) => format!("{a} • {y}"),
                (Some(a), None) => a,
                (None, Some(y)) => y.to_string(),
                (None, None) => "VK Музыка".to_string(),
            }
        };

        Some(CollectionItem {
            kind,
            provider: ProviderKind::VkMusic,
            id: format!("{owner_id}_{pl_id}"),
            title: title.to_string(),
            subtitle,
            artwork_url,
            web_url,
            track_count,
        })
    }
}

fn format_vk_error(method: &str, code: i64, msg: &str) -> anyhow::Error {
    match code {
        5 => anyhow::anyhow!("401 Unauthorized: VK токен недействителен ({msg})"),
        6 | 9 | 29 => anyhow::anyhow!("429 Too Many Requests: превышен лимит запросов VK API ({msg})"),
        14 => anyhow::anyhow!("429 Too Many Requests: VK запросил капчу, повторите попытку чуть позже"),
        15 | 201 => anyhow::anyhow!(
            "Список аудиозаписей скрыт настройками приватности ВК. Откройте в ВК «Настройки → Приватность → Кто видит список моих аудиозаписей → Все пользователи» на 1 минуту, повторите перенос и закройте обратно."
        ),
        100 => anyhow::anyhow!("Некорректные параметры запроса VK ({method}): {msg}"),
        113 => anyhow::anyhow!("Пользователь ВКонтакте не найден"),
        _ => anyhow::anyhow!("VK API {method} (код {code}): {msg}"),
    }
}

/// Строгий allowlist доменов VK, которые разрешено направлять через серверный `vk_proxy`
/// (исключает использование `vk_proxy` как SSRF-туннеля к произвольным адресам).
pub fn is_vk_proxy_host(host: &str) -> bool {
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    h == "api.vk.com"
        || h == "vkuseraudio.net"
        || h.ends_with(".vkuseraudio.net")
        || h == "userapi.com"
        || h.ends_with(".userapi.com")
        || h == "vkuserphoto.net"
        || h.ends_with(".vkuserphoto.net")
}

/// Извлекает чистый `vk1.a...` токен из URL вида `...#access_token=...&...` или сырой строки.
pub fn extract_vk_token(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some((_, after)) = trimmed.split_once("access_token=") {
        let tok = after.split('&').next().unwrap_or(after).trim();
        if !tok.is_empty() {
            return tok;
        }
    }
    trimmed
        .strip_prefix("Bearer ")
        .or_else(|| trimmed.strip_prefix("bearer "))
        .unwrap_or(trimmed)
        .trim()
}

#[async_trait]
impl MusicProvider for VkMusicProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::VkMusic
    }

    fn attribution(&self) -> Attribution {
        Attribution {
            label: "VK Музыка".to_string(),
            url: Url::parse("https://vk.com/audio").expect("valid static URL"),
        }
    }

    async fn search(&self, query: &str, cursor: Option<&str>) -> Result<SearchPage> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(SearchPage::default());
        }
        let offset: usize = cursor.and_then(|c| c.parse().ok()).unwrap_or(0);
        let count = 30usize;
        let resp = self
            .call_api(
                "audio.search",
                &[
                    ("q", q.to_string()),
                    ("count", count.to_string()),
                    ("offset", offset.to_string()),
                    ("auto_complete", "1".to_string()),
                    ("sort", "2".to_string()),
                ],
            )
            .await?;

        let total = resp.get("count").and_then(Value::as_u64).unwrap_or(0) as usize;
        let tracks: Vec<TrackRef> = resp
            .get("items")
            .and_then(Value::as_array)
            .map(|items| items.iter().filter_map(map_vk_audio_item).collect())
            .unwrap_or_default();

        let next_offset = offset + tracks.len();
        let next_cursor = if !tracks.is_empty() && next_offset < total && next_offset < 300 {
            Some(next_offset.to_string())
        } else {
            None
        };

        Ok(SearchPage {
            tracks,
            next_cursor,
        })
    }

    async fn search_collections(
        &self,
        query: &str,
        kind: CollectionKind,
    ) -> Result<Vec<CollectionItem>> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        if kind == CollectionKind::Artist {
            let Ok(resp) = self
                .call_api(
                    "audio.searchArtists",
                    &[("q", q.to_string()), ("count", "12".to_string())],
                )
                .await
            else {
                return Ok(Vec::new());
            };
            let Some(items) = resp.get("items").and_then(Value::as_array) else {
                return Ok(Vec::new());
            };
            let mut out = Vec::new();
            for item in items {
                let Some(id) = item
                    .get("id")
                    .and_then(|v| {
                        v.as_str()
                            .map(str::to_string)
                            .or_else(|| v.as_i64().map(|n| n.to_string()))
                    })
                    .filter(|s| !s.trim().is_empty())
                else {
                    continue;
                };
                let Some(name) = item
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                else {
                    continue;
                };
                let slug = item
                    .get("domain")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&id);
                let Ok(web_url) = Url::parse(&format!("https://vk.com/artist/{slug}")) else {
                    continue;
                };
                let (artwork_url, _) = extract_vk_artist_images(item);
                out.push(CollectionItem {
                    kind: CollectionKind::Artist,
                    provider: ProviderKind::VkMusic,
                    id,
                    title: name.to_string(),
                    subtitle: "VK Музыка".to_string(),
                    artwork_url,
                    web_url,
                    track_count: 0,
                });
            }
            return Ok(out);
        }

        let method = match kind {
            CollectionKind::Album => "audio.searchAlbums",
            CollectionKind::Playlist => "audio.searchPlaylists",
            CollectionKind::Artist => unreachable!(),
        };
        let Ok(resp) = self
            .call_api(method, &[("q", q.to_string()), ("count", "12".to_string())])
            .await
        else {
            return Ok(Vec::new());
        };
        let Some(items) = resp.get("items").and_then(Value::as_array) else {
            return Ok(Vec::new());
        };
        let out = items
            .iter()
            .filter_map(|item| Self::map_vk_release_item(item, kind, false))
            .collect();
        Ok(out)
    }

    async fn artist_profile(&self, artist_id: &str) -> Result<ArtistProfile> {
        let clean_id = artist_id.trim();
        if clean_id.is_empty() {
            bail!("VK Музыка: пустой идентификатор артиста");
        }

        let artist_resp = self
            .call_api(
                "audio.getArtistById",
                &[
                    ("artist_id", clean_id.to_string()),
                    ("extended", "1".to_string()),
                ],
            )
            .await?;

        let name = artist_resp
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| anyhow::anyhow!("VK Музыка: артист не найден"))?
            .to_string();

        let (mut avatar_url, header_image_url) = extract_vk_artist_images(&artist_resp);
        let domain = artist_resp
            .get("domain")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let biography = artist_resp
            .get("bio")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let verified = domain.is_some()
            || artist_resp
                .get("pages")
                .and_then(Value::as_array)
                .is_some_and(|a| !a.is_empty());

        let mut external_links = Vec::new();
        let artist_slug = domain.unwrap_or(clean_id);
        external_links.push(ExternalLink {
            name: "VK Музыка".to_string(),
            url: format!("https://vk.com/artist/{artist_slug}"),
        });

        let popular_tracks = match self
            .call_api(
                "audio.getAudiosByArtist",
                &[
                    ("artist_id", clean_id.to_string()),
                    ("count", "50".to_string()),
                    ("offset", "0".to_string()),
                ],
            )
            .await
        {
            Ok(resp) => {
                let mut seen = std::collections::HashSet::new();
                resp.get("items")
                    .and_then(Value::as_array)
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(map_vk_audio_item)
                            .filter(|t| seen.insert(t.canonical_key()))
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default()
            }
            Err(_) => Vec::new(),
        };

        let releases = match self
            .call_api(
                "audio.getAlbumsByArtist",
                &[
                    ("artist_id", clean_id.to_string()),
                    ("count", "40".to_string()),
                    ("offset", "0".to_string()),
                ],
            )
            .await
        {
            Ok(resp) => resp
                .get("items")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(|it| Self::map_vk_release_item(it, CollectionKind::Album, true))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default(),
            Err(_) => Vec::new(),
        };

        if avatar_url.is_none() {
            avatar_url = releases
                .iter()
                .find_map(|r| r.artwork_url.clone())
                .or_else(|| popular_tracks.iter().find_map(|t| t.artwork_url.clone()));
        }

        Ok(ArtistProfile {
            name,
            avatar_url,
            popular_tracks,
            releases,
            header_image_url,
            monthly_listeners: None,
            verified,
            biography,
            external_links,
        })
    }

    async fn artist_all_tracks(&self, artist_id: &str) -> Result<Vec<TrackRef>> {
        let clean_id = artist_id.trim();
        if clean_id.is_empty() {
            bail!("VK Музыка: пустой идентификатор артиста");
        }
        let mut tracks = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut offset = 0usize;
        let max_tracks = 400usize;

        while tracks.len() < max_tracks {
            let resp = self
                .call_api(
                    "audio.getAudiosByArtist",
                    &[
                        ("artist_id", clean_id.to_string()),
                        ("count", "100".to_string()),
                        ("offset", offset.to_string()),
                    ],
                )
                .await?;
            let total = resp.get("count").and_then(Value::as_u64).unwrap_or(0) as usize;
            let Some(items) = resp.get("items").and_then(Value::as_array) else {
                break;
            };
            if items.is_empty() {
                break;
            }
            for item in items {
                if let Some(tr) = map_vk_audio_item(item)
                    && seen.insert(tr.id.clone())
                {
                    tracks.push(tr);
                    if tracks.len() >= max_tracks {
                        break;
                    }
                }
            }
            offset += items.len();
            if offset >= total || items.len() < 100 {
                break;
            }
        }
        Ok(tracks)
    }

    async fn import_playlist(&self, url: &Url) -> Result<ImportedPlaylist> {
        match parse_vk_playlist_url(url)? {
            VkImportTarget::Playlist {
                owner_id,
                playlist_id,
                access_key,
                is_album,
            } => {
                let mut meta_params = vec![
                    ("owner_id", owner_id.to_string()),
                    ("playlist_id", playlist_id.to_string()),
                ];
                if let Some(ref k) = access_key {
                    meta_params.push(("access_key", k.clone()));
                }
                let meta = self
                    .call_api("audio.getPlaylistById", &meta_params)
                    .await
                    .ok();

                let title = meta
                    .as_ref()
                    .and_then(|m| m.get("title"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| {
                        if is_album {
                            "Альбом VK".to_string()
                        } else {
                            "Плейлист VK".to_string()
                        }
                    });
                let description = meta
                    .as_ref()
                    .and_then(|m| m.get("description"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or("")
                    .to_string();
                let cover_url = meta.as_ref().and_then(|m| {
                    m.get("photo")
                        .and_then(parse::extract_thumb_url)
                        .or_else(|| {
                            m.get("thumbs")
                                .and_then(Value::as_array)
                                .and_then(|arr| arr.first())
                                .and_then(parse::extract_thumb_url)
                        })
                });

                let tracks = self
                    .fetch_audio_pages(
                        owner_id,
                        Some(playlist_id),
                        access_key.as_deref(),
                        VK_MAX_IMPORT_TRACKS,
                    )
                    .await?;
                if tracks.is_empty() {
                    bail!("Плейлист ВКонтакте пуст или недоступен");
                }
                let final_cover = cover_url.or_else(|| {
                    tracks.iter().find_map(|t| t.artwork_url.clone())
                });
                Ok(ImportedPlaylist {
                    title,
                    description,
                    source_url: url.clone(),
                    cover_url: final_cover,
                    tracks,
                })
            }
            VkImportTarget::OwnerAudios(owner_id) => {
                let tracks = self
                    .fetch_audio_pages(owner_id, None, None, VK_MAX_IMPORT_TRACKS)
                    .await?;
                if tracks.is_empty() {
                    bail!("У этого профиля/сообщества ВК нет открытых аудиозаписей");
                }
                let cover_url = tracks.iter().find_map(|t| t.artwork_url.clone());
                Ok(ImportedPlaylist {
                    title: format!("Аудиозаписи VK ({owner_id})"),
                    description: String::new(),
                    source_url: url.clone(),
                    cover_url,
                    tracks,
                })
            }
            VkImportTarget::ScreenName(sn) => {
                let owner_id = self.resolve_screen_name(&sn).await?;
                let tracks = self
                    .fetch_audio_pages(owner_id, None, None, VK_MAX_IMPORT_TRACKS)
                    .await?;
                if tracks.is_empty() {
                    bail!("У профиля «{sn}» нет открытых аудиозаписей");
                }
                let cover_url = tracks.iter().find_map(|t| t.artwork_url.clone());
                Ok(ImportedPlaylist {
                    title: format!("Музыка VK — {sn}"),
                    description: String::new(),
                    source_url: url.clone(),
                    cover_url,
                    tracks,
                })
            }
        }
    }

    async fn liked_tracks(&self, profile_url: Option<&str>) -> Result<Vec<TrackRef>> {
        let raw = profile_url
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "Укажите ваш юзернейм или ссылку на профиль ВК (например, durov или vk.com/durov)"
                )
            })?;

        let owner_id = match parse_vk_profile_input(raw)? {
            VkProfileTarget::OwnerId(id) => id,
            VkProfileTarget::ScreenName(sn) => self.resolve_screen_name(&sn).await?,
        };
        let tracks = self
            .fetch_audio_pages(owner_id, None, None, VK_MAX_IMPORT_TRACKS)
            .await?;
        if tracks.is_empty() {
            bail!(
                "В открытых аудиозаписях профиля ничего не найдено. Проверьте, что список аудиозаписей открыт для всех в настройках приватности ВК."
            );
        }
        Ok(tracks)
    }

    async fn related(&self, track: &TrackRef, limit: usize) -> Result<Vec<TrackRef>> {
        let Some(pair) = base_audio_pair(&track.id) else {
            return Ok(Vec::new());
        };
        let count = limit.clamp(1, 50);
        let resp = self
            .call_api(
                "audio.getRecommendations",
                &[
                    ("target_audio", pair),
                    ("count", count.to_string()),
                    ("shuffle", "1".to_string()),
                ],
            )
            .await?;
        let tracks = resp
            .get("items")
            .and_then(Value::as_array)
            .map(|items| items.iter().filter_map(map_vk_audio_item).collect())
            .unwrap_or_default();
        Ok(tracks)
    }

    async fn playback_source(&self, track: &TrackRef) -> Result<PlaybackSource> {
        let audio_id = track.id.trim().to_string();
        if audio_id.is_empty() {
            bail!("VK Музыка: пустой идентификатор трека");
        }
        let resp = self
            .call_api("audio.getById", &[("audios", audio_id)])
            .await?;
        if let Some(item) = resp.as_array().and_then(|arr| arr.first()) {
            if let Some(url_str) = item
                .get("url")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let dur_ms = item
                    .get("duration")
                    .and_then(Value::as_u64)
                    .filter(|&d| d > 0)
                    .map(|d| d * 1000)
                    .or(track.duration_ms);
                return Self::build_playback_source(url_str, dur_ms);
            }
            if item.get("content_restricted").and_then(Value::as_i64) == Some(2) {
                bail!("VK Музыка: трек недоступен в текущем регионе сервера");
            }
        }

        bail!("VK Музыка: аудиопоток для этого трека недоступен")
    }
}
