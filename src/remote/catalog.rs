use std::time::Duration;

use anyhow::{Context, Result, bail};
use url::Url;

use super::{REQUEST_TIMEOUT, ServerClient, urlencoding};
use crate::{
    model::{PlaybackSource, ProviderKind, TrackRef},
    protocol::{
        CollectionsResponse, ImportPlaylistRequest, ImportedPlaylistResponse, LikedRequest,
        PageResponse, ProfileResponse, RelatedRequest, ResolveSourceRequest, ResolveSourceResponse,
        ServerInfo, TracksResponse, collection_segment, kind_segment,
    },
    provider::{ArtistProfile, CollectionItem, CollectionKind, ImportedPlaylist, SearchPage},
};

impl ServerClient {
    /// Быстрая неавторизованная проверка доступности `/api/v1/health` (с failover на резервный узел).
    pub async fn health_check(&self) -> bool {
        match self
            .raw_send_with_failover(|http, base| {
                http.get(Self::endpoint_for(base, "/health"))
                    .timeout(Duration::from_secs(4))
            })
            .await
        {
            Ok((_, resp)) if resp.status().is_success() => true,
            Ok((failed_base, _)) => {
                if let Some(fallback_base) = self.resolve_failover_base(&failed_base).await {
                    if Self::is_secure_base_url(&fallback_base)
                        && let Ok(resp) = self
                            .http
                            .get(Self::endpoint_for(&fallback_base, "/health"))
                            .timeout(Duration::from_secs(4))
                            .send()
                            .await
                        && resp.status().is_success()
                    {
                        if self.official {
                            crate::config::mark_official_server_healthy(&fallback_base);
                        }
                        return true;
                    }
                }
                false
            }
            Err(_) => false,
        }
    }

    pub async fn info(&self) -> Result<ServerInfo> {
        // через execute_with_failover(): обязательный Authorization: Bearer + failover
        let info: ServerInfo = self.get_json("/capabilities", &[]).await?;
        let compat = crate::protocol::check_server_compatibility(&info, env!("CARGO_PKG_VERSION"));
        match compat {
            crate::protocol::ServerCompatibility::Compatible => Ok(info),
            crate::protocol::ServerCompatibility::ClientUpdateRequired {
                min_client_version, ..
            } => {
                crate::dlog!(
                    "[remote] клиент устарел: сервер требует версию >= {min_client_version}"
                );
                Err(anyhow::anyhow!(super::RemoteError::UpgradeRequired {
                    detail: format!(
                        "Эта версия Vessel устарела — обновите приложение до версии {min_client_version} или выше"
                    ),
                }))
            }
            crate::protocol::ServerCompatibility::UnsupportedApiVersion {
                server_api_version,
                expected_api_version,
            } => {
                crate::dlog!(
                    "[remote] несовместимая версия API сервера: {server_api_version} (ожидается {expected_api_version})"
                );
                Err(anyhow::anyhow!(super::RemoteError::UpgradeRequired {
                    detail: format!(
                        "Версия API сервера ({server_api_version}) не поддерживается этим клиентом (ожидается {expected_api_version})"
                    ),
                }))
            }
        }
    }

    /// Запрашивает `/api/v1/capabilities` и проверяет совместимость `api_version` и `min_client_version`.
    pub async fn check_compatibility(&self) -> Result<crate::protocol::ServerCompatibility> {
        let info: ServerInfo = self.get_json("/capabilities", &[]).await?;
        Ok(crate::protocol::check_server_compatibility(
            &info,
            env!("CARGO_PKG_VERSION"),
        ))
    }

    /// Проверяет пользовательский ключ/cookie провайдера строго на сервере (только для авторизованного аккаунта).
    pub async fn probe_provider(
        &self,
        kind: ProviderKind,
        credential: &str,
    ) -> Result<crate::protocol::ProbeProviderResponse> {
        let path = format!("/providers/{}/probe", kind_segment(kind));
        let body = crate::protocol::ProbeProviderRequest {
            credential: credential.to_string(),
        };
        self.post_json(&path, &body).await
    }

    pub async fn search(
        &self,
        provider: ProviderKind,
        query: &str,
        cursor: Option<&str>,
    ) -> Result<SearchPage> {
        let mut pairs = vec![("q", query.to_string())];
        if let Some(cursor) = cursor {
            pairs.push(("cursor", cursor.to_string()));
        }
        let path = format!("/providers/{}/search", kind_segment(provider));
        let response: PageResponse = self
            .get_json(
                &path,
                &pairs
                    .iter()
                    .map(|(k, v)| (*k, v.clone()))
                    .collect::<Vec<_>>(),
            )
            .await?;
        Ok(response.page)
    }

    pub async fn search_collections(
        &self,
        provider: ProviderKind,
        query: &str,
        kind: CollectionKind,
    ) -> Result<Vec<CollectionItem>> {
        let path = format!("/providers/{}/collections", kind_segment(provider));
        let response: CollectionsResponse = self
            .get_json(
                &path,
                &[
                    ("q", query.to_string()),
                    ("type", collection_segment(kind).to_string()),
                ],
            )
            .await?;
        Ok(response.items)
    }

    pub async fn artist_profile(&self, provider: ProviderKind, id: &str) -> Result<ArtistProfile> {
        let path = format!(
            "/providers/{}/artists/{}",
            kind_segment(provider),
            urlencoding(id)
        );
        let response: ProfileResponse = self.get_json(&path, &[]).await?;
        Ok(response.profile)
    }

    pub async fn artist_all_tracks(
        &self,
        provider: ProviderKind,
        id: &str,
    ) -> Result<Vec<TrackRef>> {
        let path = format!(
            "/providers/{}/artists/{}/tracks",
            kind_segment(provider),
            urlencoding(id)
        );
        let response: TracksResponse = self.get_json(&path, &[]).await?;
        Ok(response.tracks)
    }

    pub async fn related(
        &self,
        target_provider: Option<ProviderKind>,
        track: &TrackRef,
        limit: usize,
    ) -> Result<Vec<TrackRef>> {
        let response: TracksResponse = self
            .post_json(
                "/tracks/related",
                &RelatedRequest {
                    track: track.clone(),
                    limit,
                    target_provider,
                },
            )
            .await?;
        Ok(response.tracks)
    }

    pub async fn import_playlist(
        &self,
        provider: ProviderKind,
        url: &str,
    ) -> Result<ImportedPlaylist> {
        let path = format!("/providers/{}/playlists/import", kind_segment(provider));
        let response: ImportedPlaylistResponse = self
            .post_json(
                &path,
                &ImportPlaylistRequest {
                    url: url.to_string(),
                },
            )
            .await?;
        Ok(response.playlist)
    }

    pub async fn personal_wave(
        &self,
        provider: ProviderKind,
        limit: usize,
    ) -> Result<Vec<TrackRef>> {
        let path = format!("/providers/{}/wave", kind_segment(provider));
        let response: TracksResponse = self
            .get_json(&path, &[("limit", limit.to_string())])
            .await?;
        Ok(response.tracks)
    }

    pub async fn liked_tracks(
        &self,
        provider: ProviderKind,
        profile_url: Option<&str>,
    ) -> Result<Vec<TrackRef>> {
        let path = format!("/providers/{}/liked", kind_segment(provider));
        let response: TracksResponse = self
            .post_json(
                &path,
                &LikedRequest {
                    profile_url: profile_url.map(str::to_string),
                    cursor: None,
                    paged: false,
                },
            )
            .await?;
        Ok(response.tracks)
    }

    pub async fn liked_tracks_page(
        &self,
        provider: ProviderKind,
        profile_url: Option<&str>,
        cursor: Option<&str>,
    ) -> Result<crate::protocol::LikedTracksPage> {
        let path = format!("/providers/{}/liked", kind_segment(provider));
        self.post_json(
            &path,
            &LikedRequest {
                profile_url: profile_url.map(str::to_string),
                cursor: cursor.map(str::to_string),
                paged: true,
            },
        )
        .await
    }

    /// Разрешает источник воспроизведения. Если сервер выставил `relay_path`
    /// — подменяем URL на серверный релей и прокидываем Authorization.
    pub async fn playback_source(
        &self,
        track: &TrackRef,
        prefer_relay: bool,
    ) -> Result<PlaybackSource> {
        self.playback_source_with_preferred(track, prefer_relay, None).await
    }

    /// Разрешает источник воспроизведения с явным указанием желаемого источника
    /// звука для метаданных (`"auto"` | `"youtube_music"` | `"deezer"`).
    pub async fn playback_source_with_preferred(
        &self,
        track: &TrackRef,
        prefer_relay: bool,
        preferred_source: Option<String>,
    ) -> Result<PlaybackSource> {
        let path = format!(
            "/providers/{}/playback/resolve",
            kind_segment(track.provider)
        );
        let body = ResolveSourceRequest {
            track: track.clone(),
            prefer_relay,
            preferred_source,
        };
        let (resolved_base, raw_response, active_bearer, active_session) = self
            .execute_with_failover_auth(&path, None, |http, base| {
                http.post(Self::endpoint_for(base, &path))
                    .json(&body)
                    .timeout(REQUEST_TIMEOUT)
            })
            .await?;
        let response: ResolveSourceResponse = Self::decode(raw_response, &path).await?;
        let mut source = response.source;
        if let Some(relay_path) = response.relay_path {
            if !relay_path.starts_with("/api/v1/s/")
                || relay_path.contains("://")
                || relay_path.contains("..")
                || relay_path.contains('\\')
            {
                bail!("Vessel Server вернул недопустимый relay_path");
            }
            let base_parsed =
                Url::parse(&resolved_base).context("некорректный базовый URL сервера")?;
            let url = Url::parse(&format!("{resolved_base}{relay_path}"))
                .context("Vessel Server вернул некорректный relay_path")?;
            if url.scheme() != base_parsed.scheme()
                || url.host_str() != base_parsed.host_str()
                || url.port_or_known_default() != base_parsed.port_or_known_default()
            {
                bail!("relay_path изменяет origin сервера");
            }
            source.url = url;
            source.headers.clear();
            source.headers.insert(
                "Authorization".to_string(),
                format!("Bearer {active_bearer}"),
            );
            if self.official {
                if let Some(session) = active_session {
                    source
                        .headers
                        .insert(crate::protocol::USER_SESSION_HEADER.to_string(), session);
                }
            }
        } else {
            // Запрет file://, smb://, приватных IP и открытого HTTP от удалённого сервера
            let allow_debug_local = cfg!(any(test, debug_assertions))
                && source.url.scheme() == "http"
                && matches!(
                    source.url.host_str(),
                    Some("127.0.0.1" | "localhost" | "[::1]" | "::1")
                );
            if source.url.scheme() != "https" && !allow_debug_local {
                bail!(
                    "удалённый сервер вернул небезопасный источник аудио ({})",
                    source.url.scheme()
                );
            }
            crate::config::validate_public_url(
                source.url.as_str(),
                !allow_debug_local,
                allow_debug_local,
            )
            .await
            .context("удалённый сервер вернул недопустимый адрес потока")?;
            // Строгий белый список заголовков для прямых CDN-ссылок от удалённого сервера:
            // исключает утечку Authorization/Cookie/Host/Proxy-Authorization/x-vessel-* и CRLF-инъекции.
            source.headers.retain(|k, v| {
                is_allowed_external_stream_header(k) && !v.contains(['\r', '\n', '\0'])
            });
        }
        Ok(source)
    }
}

fn is_allowed_external_stream_header(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "range"
            | "referer"
            | "origin"
            | "user-agent"
            | "accept"
            | "accept-language"
            | "accept-encoding"
    )
}
