mod artist;
mod auth;
mod client;
mod mapping;

pub use auth::normalize_cookie_string;

#[cfg(test)]
mod tests;

use anyhow::{Context, Result, bail};
use async_trait::async_trait;
use reqwest::Client;
use serde_json::Value;
use url::Url;

use crate::{
    model::{PlaybackCapability, PlaybackSource, ProviderKind, TrackOrigin, TrackRef},
    provider::{
        ArtistProfile, Attribution, CollectionItem, CollectionKind, ImportedPlaylist,
        MusicProvider, SearchPage,
    },
};

const MAX_SPOTIFY_PAGES: usize = 50;

pub struct SpotifyProvider {
    pub(crate) http: Client,
    pub(crate) auth: auth::AuthManager,
}

impl SpotifyProvider {
    pub fn new(value: impl AsRef<str>) -> Result<Self> {
        Self::with_proxy(value, None)
    }

    pub fn with_proxy(value: impl AsRef<str>, proxy: Option<&str>) -> Result<Self> {
        let value = value.as_ref().trim();
        let cookie = auth::normalize_cookie_string(value);
        if cookie.is_empty() {
            bail!("для Spotify нужна cookie sp_dc")
        }
        if !cookie.to_ascii_lowercase().contains("sp_dc=") {
            bail!("в строке нет cookie sp_dc — вставь хотя бы sp_dc")
        }
        let http = client::build_http_client(&cookie, proxy)?;
        let auth = auth::AuthManager::new(cookie);
        Ok(Self { http, auth })
    }

    /// Проверяет, что sp_dc действительно авторизован.
    pub async fn probe(&self) -> Result<()> {
        self.auth.probe(&self.http).await
    }

    /// Запрос к внутреннему GraphQL Pathfinder API.
    pub(crate) async fn pathfinder(
        &self,
        operation: &str,
        hash: &str,
        variables: Value,
    ) -> Result<Value> {
        client::pathfinder(&self.http, &self.auth, operation, hash, variables).await
    }

    /// Для отладки: pathfinder с явным хешем.
    pub async fn pathfinder_by_name(&self, operation: &str, variables: Value) -> Result<Value> {
        let hash = match operation {
            "queryArtistDiscographyAll" => client::ARTIST_DISCOGRAPHY_HASH,
            "queryArtistOverview" => client::ARTIST_OVERVIEW_HASH,
            "getAlbum" => client::GET_ALBUM_HASH,
            "fetchPlaylist" => client::FETCH_PLAYLIST_HASH,
            other => bail!("нет хеша для операции {other}"),
        };
        self.pathfinder(operation, hash, variables).await
    }

    async fn import_album(&self, id: &str, source: &Url) -> Result<ImportedPlaylist> {
        let variables = serde_json::json!({
            "uri": format!("spotify:album:{id}"),
            "locale": "",
            "offset": 0,
            "limit": 50,
        });
        let value = self
            .pathfinder("getAlbum", client::GET_ALBUM_HASH, variables)
            .await?;
        let album = value
            .pointer("/data/albumUnion")
            .context("Pathfinder не вернул albumUnion")?;
        let title = mapping::jstr(album, &["name"])
            .unwrap_or("Spotify альбом")
            .to_string();
        let artist = album
            .get("artists")
            .and_then(|a| a.get("items"))
            .and_then(Value::as_array)
            .and_then(|items| items.first())
            .and_then(|artist| artist.get("profile"))
            .and_then(|p| p.get("name"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let cover_url = album
            .get("coverArt")
            .and_then(|c| c.get("sources"))
            .and_then(Value::as_array)
            .and_then(|sources| mapping::best_image_source(sources))
            .and_then(|u| Url::parse(u).ok());
        let mut tracks = mapping::extract_album_tracks(&value);
        // Обложка альбома — каждому треку (в tracksV2 трек приходит без coverArt)
        for track in &mut tracks {
            if track.artwork_url.is_none() {
                track.artwork_url = cover_url.clone();
            }
        }
        // Догружаем остальные треки альбома (totalCount из tracksV2)
        let total = value
            .pointer("/data/albumUnion/tracksV2/totalCount")
            .and_then(Value::as_u64)
            .unwrap_or(tracks.len() as u64);
        let mut offset = 50usize;
        let mut pages = 0usize;
        while (offset as u64) < total && pages < MAX_SPOTIFY_PAGES {
            pages += 1;
            let variables = serde_json::json!({
                "uri": format!("spotify:album:{id}"),
                "locale": "",
                "offset": offset,
                "limit": 50,
            });
            let Ok(next_value) = self
                .pathfinder("getAlbum", client::GET_ALBUM_HASH, variables)
                .await
            else {
                break;
            };
            let more = mapping::extract_album_tracks(&next_value);
            let mut loaded = more.len();
            let mut more = more;
            for track in &mut more {
                if track.artwork_url.is_none() {
                    track.artwork_url = cover_url.clone();
                }
            }
            tracks.extend(more);
            if loaded == 0 {
                break;
            }
            offset += loaded;
            let _ = &mut loaded;
        }
        Ok(ImportedPlaylist {
            title,
            description: artist,
            source_url: source.clone(),
            cover_url,
            tracks,
        })
    }
}

#[async_trait]
impl MusicProvider for SpotifyProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Spotify
    }

    fn attribution(&self) -> Attribution {
        Attribution {
            label: "Spotify".to_string(),
            url: Url::parse(client::WEB_URL).expect("статический адрес Spotify"),
        }
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    async fn search(&self, query: &str, cursor: Option<&str>) -> Result<SearchPage> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(SearchPage::default());
        }
        let offset = cursor
            .and_then(|value| value.parse().ok())
            .unwrap_or(0usize);
        let variables = serde_json::json!({
            "searchTerm": query,
            "offset": offset,
            "limit": client::PAGE_SIZE,
            "numberOfTopResults": 0,
            "includeAudiobooks": false,
            "includePreReleases": true,
        });
        let value = self
            .pathfinder("searchTracks", client::SEARCH_TRACKS_HASH, variables)
            .await?;
        let tracks = mapping::extract_pathfinder_tracks(&value);
        let next_cursor = if tracks.len() >= client::PAGE_SIZE {
            Some((offset + tracks.len()).to_string())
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
        let query = query.trim();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let (operation, hash) = match kind {
            CollectionKind::Playlist => ("searchPlaylists", client::SEARCH_PLAYLISTS_HASH),
            CollectionKind::Album => ("searchAlbums", client::SEARCH_ALBUMS_HASH),
            CollectionKind::Artist => ("searchArtists", client::SEARCH_ARTISTS_HASH),
        };
        let variables = serde_json::json!({
            "searchTerm": query,
            "offset": 0,
            "limit": 30,
            "numberOfTopResults": 0,
            "includeAudiobooks": false,
            "includePreReleases": true,
        });
        let value = self.pathfinder(operation, hash, variables).await?;
        let items = match kind {
            CollectionKind::Playlist => mapping::extract_pathfinder_playlists(&value),
            CollectionKind::Album => mapping::extract_pathfinder_albums(&value),
            CollectionKind::Artist => mapping::extract_pathfinder_artists(&value),
        };
        Ok(items)
    }

    /// Лайкнутые треки пользователя: Pathfinder fetchLibraryTracks.
    /// Работает на sp_dc (тот же web-player токен, что и поиск) — никакого
    /// Web API, никаких OAuth и квот. Пагинация по 50 с паузой 300мс.
    async fn liked_tracks(&self, _profile_url: Option<&str>) -> Result<Vec<TrackRef>> {
        const PAGE: usize = 50;

        let mut tracks = Vec::new();
        let mut offset = 0usize;
        let mut pages = 0usize;
        loop {
            if pages >= MAX_SPOTIFY_PAGES {
                break;
            }
            pages += 1;
            let variables = serde_json::json!({ "limit": PAGE, "offset": offset });
            let value = self
                .pathfinder("fetchLibraryTracks", client::LIBRARY_TRACKS_HASH, variables)
                .await
                .context("Spotify не отдал лайки (проверь вход через браузер)")?;
            let Some(items) = value
                .pointer("/data/me/library/tracks/items")
                .and_then(Value::as_array)
            else {
                break;
            };
            let loaded = items.len();
            for item in items {
                // items[].track = { _uri, data: Track }; map_pf_track ждёт Track с uri
                let Some(data) = item.pointer("/track/data") else {
                    continue;
                };
                let mut track_value = data.clone();
                if track_value.get("uri").is_none() {
                    if let Some(uri) = item.pointer("/track/_uri") {
                        track_value["uri"] = uri.clone();
                    }
                }
                if let Some(track) = mapping::map_pf_track(&track_value) {
                    tracks.push(track);
                }
            }
            if loaded < PAGE {
                break;
            }
            offset += loaded;
            // Пауза между страницами: вежливо к API
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        }
        Ok(tracks)
    }

    async fn artist_profile(&self, artist_id: &str) -> Result<ArtistProfile> {
        artist::artist_profile(self, artist_id).await
    }

    async fn artist_all_tracks(&self, artist_id: &str) -> Result<Vec<TrackRef>> {
        artist::artist_all_tracks(self, artist_id).await
    }

    async fn import_playlist(&self, source: &Url) -> Result<ImportedPlaylist> {
        if let Some(id) = client::entity_id(source, "album") {
            return self.import_album(&id, source).await;
        }
        let id = client::entity_id(source, "playlist")
            .context("не удалось определить ID плейлиста Spotify")?;
        let variables = serde_json::json!({
            "uri": format!("spotify:playlist:{id}"),
            "offset": 0,
            "limit": 50,
            "enableWatchFeedEntrypoint": false,
        });
        let value = self
            .pathfinder("fetchPlaylist", client::FETCH_PLAYLIST_HASH, variables)
            .await?;
        let playlist = value
            .pointer("/data/playlistV2")
            .context("Pathfinder не вернул playlistV2")?;
        let title = mapping::jstr(playlist, &["name"])
            .unwrap_or("Spotify плейлист")
            .to_string();
        let owner = playlist
            .get("ownerV2")
            .and_then(|o| o.get("data"))
            .and_then(|d| d.get("name"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let cover_url = playlist
            .get("images")
            .and_then(|i| i.get("items"))
            .and_then(Value::as_array)
            .and_then(|items| items.first().or_else(|| items.last()))
            .and_then(|img| img.get("sources"))
            .and_then(Value::as_array)
            .and_then(|sources| mapping::best_image_source(sources))
            .and_then(|u| Url::parse(u).ok());
        let mut tracks = mapping::extract_playlist_tracks(&value);
        // Догружаем остальные страницы плейлиста
        let mut offset = 50usize;
        let mut pages = 0usize;
        loop {
            if pages >= MAX_SPOTIFY_PAGES {
                break;
            }
            pages += 1;
            let variables = serde_json::json!({
                "uri": format!("spotify:playlist:{id}"),
                "offset": offset,
                "limit": 50,
                "enableWatchFeedEntrypoint": false,
            });
            let Ok(next_value) = self
                .pathfinder("fetchPlaylist", client::FETCH_PLAYLIST_HASH, variables)
                .await
            else {
                break;
            };
            let more = mapping::extract_playlist_tracks(&next_value);
            let loaded = more.len();
            tracks.extend(more);
            if loaded < 50 {
                break;
            }
            offset += loaded;
        }
        Ok(ImportedPlaylist {
            title,
            description: owner,
            source_url: source.clone(),
            cover_url,
            tracks,
        })
    }

    async fn related(&self, track: &TrackRef, limit: usize) -> Result<Vec<TrackRef>> {
        let uri = format!("spotify:track:{}", track.id);
        let value = self
            .pathfinder(
                "internalLinkRecommenderTrack",
                client::RELATED_TRACK_HASH,
                serde_json::json!({ "uri": uri }),
            )
            .await?;
        let items = value
            .pointer("/data/trackUnion/relatedContent/tracks/items")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        Ok(items
            .into_iter()
            .filter_map(|wrapper| {
                let item = wrapper
                    .get("track")
                    .and_then(|t| t.get("data"))
                    .unwrap_or(&wrapper);
                mapping::map_pf_track(item)
            })
            .take(limit)
            .collect())
    }

    async fn playback_source(&self, track: &TrackRef) -> Result<PlaybackSource> {
        // Spotify — только метаданные. Если трек уже скачан в общий кэш —
        // играем из него; иначе отказ: аудио Spotify не получаем никогда
        // (native premium-путь удалён), цепочка каталогов в Runtime
        // подставит Deezer/YouTube Music.
        crate::provider::cache::cached_source(track)
            .context("аудио Spotify: нет в кэше — играет цепочка каталогов Runtime")
    }
}

/// Анонимный fallback для публичных плейлистов и альбомов Spotify без `sp_dc`.
/// Читает `__NEXT_DATA__` со страницы `https://open.spotify.com/embed/{playlist|album}/{id}`
/// (до ~100 треков). Используется сервером, когда у пользователя нет своего `sp_dc`
/// и гостевой `sp_dc` недоступен или отклонён.
pub async fn import_public_embed(http: &Client, source: &Url) -> Result<ImportedPlaylist> {
    let host = source
        .host_str()
        .map(|h| h.to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(host.as_str(), "open.spotify.com" | "play.spotify.com") {
        bail!("неподдерживаемый хост Spotify");
    }

    let (kind, id) = if let Some(id) = client::entity_id(source, "playlist") {
        ("playlist", id)
    } else if let Some(id) = client::entity_id(source, "album") {
        ("album", id)
    } else {
        bail!("не удалось определить ID плейлиста или альбома Spotify");
    };

    if id.is_empty() || id.len() > 64 || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
        bail!("некорректный ID Spotify");
    }

    let embed_url = format!("https://open.spotify.com/embed/{kind}/{id}");
    let mut resp = http
        .get(&embed_url)
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
        )
        .timeout(std::time::Duration::from_secs(12))
        .send()
        .await
        .context("не удалось загрузить публичную страницу Spotify")?;

    let status = resp.status();
    if status == reqwest::StatusCode::NOT_FOUND || status == reqwest::StatusCode::FORBIDDEN {
        bail!("плейлист Spotify приватный или не найден");
    }
    if !status.is_success() {
        bail!("Spotify embed вернул HTTP {}", status.as_u16());
    }

    const MAX_EMBED_HTML_BYTES: usize = 2 * 1024 * 1024;
    let mut buf = Vec::with_capacity(64 * 1024);
    while let Some(chunk) = resp
        .chunk()
        .await
        .context("ошибка чтения ответа Spotify embed")?
    {
        if buf.len().saturating_add(chunk.len()) > MAX_EMBED_HTML_BYTES {
            bail!("ответ Spotify embed превысил лимит 2 МиБ");
        }
        buf.extend_from_slice(&chunk);
    }
    let html = String::from_utf8_lossy(&buf);
    let next_data = extract_next_data_json(&html)
        .context("в ответе Spotify embed отсутствует __NEXT_DATA__")?;
    let mut playlist = parse_embed_next_data_json(next_data, source)?;
    if kind == "playlist" {
        enrich_embed_track_artworks(http, &mut playlist.tracks).await;
    }
    Ok(playlist)
}

fn is_allowed_spotify_artwork_url(url: &Url) -> bool {
    if url.scheme() != "https" {
        return false;
    }
    let Some(host) = url.host_str().map(str::to_ascii_lowercase) else {
        return false;
    };
    matches!(
        host.as_str(),
        "i.scdn.co" | "mosaic.scdn.co" | "lineup-images.scdn.co" | "image-cdn-ak.spotifycdn.com" | "image-cdn-fa.spotifycdn.com"
    ) || host.ends_with(".scdn.co")
        || host.ends_with(".spotifycdn.com")
}

async fn enrich_embed_track_artworks(http: &Client, tracks: &mut [TrackRef]) {
    use futures_util::stream::{self, StreamExt};
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    const CACHE_TTL: Duration = Duration::from_secs(24 * 60 * 60);
    const MAX_CACHE_ENTRIES: usize = 4096;
    const OEMBED_CONCURRENCY: usize = 8;
    const OEMBED_BUDGET: Duration = Duration::from_secs(8);
    const MAX_OEMBED_BYTES: usize = 32 * 1024;

    static ARTWORK_CACHE: OnceLock<Mutex<HashMap<String, (Url, Instant)>>> = OnceLock::new();
    let cache = ARTWORK_CACHE.get_or_init(|| Mutex::new(HashMap::new()));

    let mut missing: Vec<(usize, String)> = Vec::new();
    {
        let mut guard = cache.lock().unwrap_or_else(|p| p.into_inner());
        let now = Instant::now();
        for (idx, track) in tracks.iter_mut().enumerate() {
            if track.artwork_url.is_some() {
                continue;
            }
            if let Some((cached_url, ts)) = guard.get(&track.id) {
                if now.duration_since(*ts) < CACHE_TTL {
                    track.artwork_url = Some(cached_url.clone());
                    continue;
                }
            }
            if !track.id.is_empty()
                && track.id.len() <= 64
                && track.id.bytes().all(|b| b.is_ascii_alphanumeric())
            {
                missing.push((idx, track.id.clone()));
            }
        }
        if guard.len() > MAX_CACHE_ENTRIES {
            guard.retain(|_, (_, ts)| now.duration_since(*ts) < CACHE_TTL);
            if guard.len() > MAX_CACHE_ENTRIES {
                guard.clear();
            }
        }
    }

    if missing.is_empty() {
        return;
    }

    let mut fetches = stream::iter(missing)
        .map(|(idx, track_id)| {
            let http = http.clone();
            async move {
                let oembed_url = format!(
                    "https://open.spotify.com/oembed?url=https://open.spotify.com/track/{track_id}"
                );
                let Ok(mut resp) = http
                    .get(&oembed_url)
                    .header("Accept", "application/json")
                    .timeout(Duration::from_secs(3))
                    .send()
                    .await
                else {
                    return (idx, track_id, None);
                };
                if !resp.status().is_success() {
                    return (idx, track_id, None);
                }
                let mut body = Vec::with_capacity(2048);
                while let Ok(Some(chunk)) = resp.chunk().await {
                    if body.len().saturating_add(chunk.len()) > MAX_OEMBED_BYTES {
                        return (idx, track_id, None);
                    }
                    body.extend_from_slice(&chunk);
                }
                let parsed: Option<Url> = serde_json::from_slice::<Value>(&body)
                    .ok()
                    .and_then(|v| v.get("thumbnail_url").and_then(Value::as_str).map(str::to_string))
                    .and_then(|raw| Url::parse(raw.trim()).ok())
                    .filter(|u| is_allowed_spotify_artwork_url(u));
                (idx, track_id, parsed)
            }
        })
        .buffer_unordered(OEMBED_CONCURRENCY);

    let deadline = tokio::time::Instant::now() + OEMBED_BUDGET;
    let mut newly_found: Vec<(String, Url)> = Vec::new();
    loop {
        match tokio::time::timeout_at(deadline, fetches.next()).await {
            Ok(Some((idx, track_id, Some(url)))) => {
                if let Some(track) = tracks.get_mut(idx) {
                    track.artwork_url = Some(url.clone());
                }
                newly_found.push((track_id, url));
            }
            Ok(Some((_, _, None))) => {}
            Ok(None) | Err(_) => break,
        }
    }

    if !newly_found.is_empty() {
        let mut guard = cache.lock().unwrap_or_else(|p| p.into_inner());
        let now = Instant::now();
        for (track_id, url) in newly_found {
            if guard.len() >= MAX_CACHE_ENTRIES {
                break;
            }
            guard.insert(track_id, (url, now));
        }
    }
}

fn extract_next_data_json(html: &str) -> Option<&str> {
    let marker = "id=\"__NEXT_DATA__\"";
    let idx = html.find(marker)?;
    let after_marker = &html[idx + marker.len()..];
    let gt = after_marker.find('>')?;
    let body = &after_marker[gt + 1..];
    let end = body.find("</script>")?;
    let json = body[..end].trim();
    (!json.is_empty()).then_some(json)
}

pub(crate) fn parse_embed_next_data_json(
    json_str: &str,
    source: &Url,
) -> Result<ImportedPlaylist> {
    let root: Value =
        serde_json::from_str(json_str).context("некорректный JSON в Spotify __NEXT_DATA__")?;
    let entity = root
        .pointer("/props/pageProps/state/data/entity")
        .context("Spotify embed не содержит данных плейлиста")?;

    let is_album = client::entity_id(source, "album").is_some()
        || entity
            .get("type")
            .and_then(Value::as_str)
            .is_some_and(|t| t.eq_ignore_ascii_case("album"));

    let title = entity
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Spotify плейлист")
        .to_string();
    let description = entity
        .get("subtitle")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default()
        .to_string();

    let cover_url = entity
        .pointer("/coverArt/sources")
        .and_then(Value::as_array)
        .and_then(|sources| mapping::best_image_source(sources))
        .or_else(|| {
            entity
                .pointer("/visualIdentity/image")
                .and_then(Value::as_array)
                .and_then(|sources| mapping::best_image_source(sources))
        })
        .and_then(|u| Url::parse(u).ok());

    let track_list = entity
        .get("trackList")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let mut tracks = Vec::with_capacity(track_list.len());
    for item in track_list {
        let uri = item.get("uri").and_then(Value::as_str).unwrap_or_default();
        let Some(track_id) = uri.strip_prefix("spotify:track:").filter(|id| !id.is_empty()) else {
            continue;
        };
        let track_title = item
            .get("title")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Unknown")
            .to_string();
        let artists: Vec<String> = item
            .get("subtitle")
            .and_then(Value::as_str)
            .map(|sub| {
                sub.split(',')
                    .map(|part| part.replace('\u{00a0}', " "))
                    .map(|part| part.trim().to_string())
                    .filter(|part| !part.is_empty())
                    .collect()
            })
            .filter(|list: &Vec<String>| !list.is_empty())
            .unwrap_or_else(|| vec!["Unknown".to_string()]);
        let duration_ms = item.get("duration").and_then(Value::as_u64);
        let explicit = item
            .get("isExplicit")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let Ok(web_url) = Url::parse(&format!("https://open.spotify.com/track/{track_id}")) else {
            continue;
        };
        let item_artwork = item
            .pointer("/coverArt/sources")
            .and_then(Value::as_array)
            .and_then(|sources| mapping::best_image_source(sources))
            .or_else(|| {
                item.pointer("/album/images")
                    .and_then(Value::as_array)
                    .and_then(|sources| mapping::best_image_source(sources))
            })
            .and_then(|u| Url::parse(u).ok())
            .or_else(|| if is_album { cover_url.clone() } else { None });
        tracks.push(TrackRef {
            provider: ProviderKind::Spotify,
            id: track_id.to_string(),
            title: track_title,
            artists,
            duration_ms,
            artwork_url: item_artwork,
            web_url,
            capability: PlaybackCapability::Full,
            genres: Vec::new(),
            explicit,
            drm: true,
            isrc: None,
            origin: TrackOrigin::Original,
            album_url: None,
            album_title: None,
        });
    }

    if tracks.is_empty() {
        bail!("в публичном плейлисте Spotify нет доступных треков");
    }

    Ok(ImportedPlaylist {
        title,
        description,
        source_url: source.clone(),
        cover_url,
        tracks,
    })
}

#[cfg(test)]
mod embed_tests {
    use super::*;

    #[test]
    fn parse_embed_next_data_extracts_playlist_and_tracks() {
        let html = r#"<html><head></head><body><script id="__NEXT_DATA__" type="application/json">{
            "props": {
                "pageProps": {
                    "state": {
                        "data": {
                            "entity": {
                                "name": "вайб",
                                "subtitle": "user123",
                                "coverArt": {
                                    "sources": [
                                        {"url": "https://i.scdn.co/image/cover1", "width": 640, "height": 640}
                                    ]
                                },
                                "trackList": [
                                    {
                                        "uri": "spotify:track:0KZi2EIPlUGzm75Mcp9MGo",
                                        "title": "VOGUE",
                                        "subtitle": "Don Toliver,\u00a0Tame Impala",
                                        "duration": 187906,
                                        "isExplicit": true
                                    }
                                ]
                            }
                        }
                    }
                }
            }
        }</script></body></html>"#;
        let json = extract_next_data_json(html).expect("extract __NEXT_DATA__");
        let source = Url::parse("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M").unwrap();
        let pl = parse_embed_next_data_json(json, &source).expect("parse embed");
        assert_eq!(pl.title, "вайб");
        assert_eq!(pl.description, "user123");
        assert_eq!(
            pl.cover_url.as_ref().map(Url::as_str),
            Some("https://i.scdn.co/image/cover1")
        );
        assert_eq!(pl.tracks.len(), 1);
        assert_eq!(pl.tracks[0].id, "0KZi2EIPlUGzm75Mcp9MGo");
        assert_eq!(pl.tracks[0].title, "VOGUE");
        assert_eq!(pl.tracks[0].artists, vec!["Don Toliver", "Tame Impala"]);
        assert_eq!(pl.tracks[0].duration_ms, Some(187906));
        assert!(pl.tracks[0].explicit);
        assert!(pl.tracks[0].artwork_url.is_none());

        let album_source = Url::parse("https://open.spotify.com/album/4yP0hdKOZPNshxUOjY0cZj").unwrap();
        let album = parse_embed_next_data_json(json, &album_source).expect("parse album embed");
        assert_eq!(
            album.tracks[0].artwork_url.as_ref().map(Url::as_str),
            Some("https://i.scdn.co/image/cover1")
        );
    }
}
