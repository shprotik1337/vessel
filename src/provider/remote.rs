//! Vessel Server как провайдер: `ServerClient` (HTTP-транспорт `/api/v1`) и
//! `ServerProvider` — реализация `MusicProvider` поверх удалённого сервера.
//!
//! Ключевой приём: сервер использует те же реализации провайдеров, что и
//! локальный режим, поэтому нормализованные DTO (`TrackRef`, `SearchPage`,
//! `PlaybackSource`…) идентичны и клиентский код не различает источник.

use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use async_trait::async_trait;
use serde::de::DeserializeOwned;
use url::Url;

use crate::{
    model::{PlaybackSource, ProviderKind, TrackRef},
    protocol::{
        API_PREFIX, AuthResponse, CREDENTIALS_HEADER, CaptchaChallenge, CollectionsResponse,
        DeletePlaylistRequest, GeniusArtistResponse, ImportPlaylistRequest,
        ImportedPlaylistResponse, LikedRequest, LoginRequest, MigrateDataRequest, PageResponse,
        ProfileResponse, RegisterRequest, RelatedRequest, ResolveSourceRequest,
        ResolveSourceResponse, SavePlaylistRequest, ServerInfo, SessionResponse, ToggleLikeRequest,
        ToggleLikeResponse, TracksResponse, UpdateProfileRequest, UserInfo, UserLibraryResponse,
        UserPlaylistsResponse, collection_segment, kind_segment,
    },
    provider::{
        ArtistProfile, CollectionItem, CollectionKind, ImportedPlaylist, MusicProvider, SearchPage,
    },
    secrets::SecretStore,
};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// Ошибки клиентского транспорта при работе с серверным Vault.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VaultTransportError {
    Unauthorized,
    Conflict,
    ServiceUnavailable,
    Network(String),
    Server {
        status: reqwest::StatusCode,
        detail: String,
    },
    Decode(String),
}

impl std::fmt::Display for VaultTransportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unauthorized => write!(f, "Не авторизован: сессия недействительна (HTTP 401)"),
            Self::Conflict => write!(f, "Конфликт версии учетных данных на сервере (HTTP 409)"),
            Self::ServiceUnavailable => write!(f, "Серверное хранилище Vault недоступно (HTTP 503)"),
            Self::Network(msg) => write!(f, "Сетевая ошибка при обращении к Vault: {msg}"),
            Self::Server { status, detail } => {
                write!(f, "Ошибка сервера Vault [{status}]: {detail}")
            }
            Self::Decode(msg) => write!(f, "Ошибка формата данных ответа Vault: {msg}"),
        }
    }
}

impl std::error::Error for VaultTransportError {}

/// HTTP-клиент одного экземпляра Vessel Server. Потокобезопасен, клонируется
/// дешёво (Arc внутри reqwest).
#[derive(Clone, Debug)]
pub struct ServerClient {
    base: String,
    token: String,
    /// Локальные секреты клиента: из них каждый запрос собирает учётные
    /// данные пользователя (`x-vessel-credentials`) — сервер работает под
    /// аккаунтом клиента, а не под своими.
    secrets: Option<SecretStore>,
    http: reqwest::Client,
}

impl ServerClient {
    pub fn new(base: &str, token: &str) -> Result<Self> {
        Self::with_secrets(base, token, None)
    }

    /// Тот же клиент, но с доступом к локальному SecretStore — запросы к
    /// серверу будут нести credentials пользователя (sp_dc/ARL/…).
    pub fn with_secrets(base: &str, token: &str, secrets: Option<SecretStore>) -> Result<Self> {
        let base = base.trim().trim_end_matches('/').to_string();
        let probe = Url::parse(&format!("{base}{API_PREFIX}/health"))
            .context("некорректный адрес Vessel Server")?;
        let _ = probe;
        let http = reqwest::Client::builder()
            .user_agent(concat!("vessel/", env!("CARGO_PKG_VERSION")))
            .danger_accept_invalid_certs(true)
            .connect_timeout(CONNECT_TIMEOUT)
            .build()
            .context("не удалось создать HTTP-клиент Vessel Server")?;
        Ok(Self {
            base,
            token: token.trim().to_string(),
            secrets,
            http,
        })
    }

    pub fn base_url(&self) -> &str {
        &self.base
    }

    pub fn auth_token(&self) -> &str {
        &self.token
    }

    pub fn session_token(&self) -> Option<String> {
        self.secrets.as_ref().and_then(|s| {
            s.get_named("vessel-user-session")
                .ok()
                .flatten()
                .filter(|v| !v.trim().is_empty())
                .or_else(|| {
                    s.get(crate::secrets::SecretKey::SessionToken)
                        .ok()
                        .flatten()
                        .filter(|v| !v.trim().is_empty())
                })
        })
    }

    fn endpoint(&self, path: &str) -> String {
        format!("{}{API_PREFIX}{path}", self.base)
    }

    async fn send(&self, request: reqwest::RequestBuilder) -> Result<reqwest::Response> {
        self.send_with_user(request, None).await
    }

    async fn send_with_user(
        &self,
        mut request: reqwest::RequestBuilder,
        session_token: Option<&str>,
    ) -> Result<reqwest::Response> {
        request = request.header(
            reqwest::header::AUTHORIZATION,
            format!("Bearer {}", self.token),
        );
        let owned_session = if session_token.is_none() {
            self.secrets
                .as_ref()
                .and_then(|s| {
                    s.get_named("vessel-user-session")
                        .ok()
                        .flatten()
                        .filter(|v| !v.trim().is_empty())
                        .or_else(|| {
                            s.get(crate::secrets::SecretKey::SessionToken)
                                .ok()
                                .flatten()
                                .filter(|v| !v.trim().is_empty())
                        })
                })
        } else {
            None
        };
        if let Some(session) = session_token.or(owned_session.as_deref()) {
            request = request.header(crate::protocol::USER_SESSION_HEADER, session);
        }
        if let Some(secrets) = &self.secrets {
            let device_id = secrets.ensure_installation_id();
            request = request.header(crate::protocol::DEVICE_ID_HEADER, device_id);
            let credentials = crate::runtime::providers::collect_credentials(secrets);
            if !credentials.is_empty() {
                if let Ok(encoded) = credentials.encode() {
                    request = request.header(CREDENTIALS_HEADER, encoded);
                }
            }
        }
        let response = request
            .send()
            .await
            .map_err(|error| anyhow!("Vessel Server недоступен: {error}"))?;
        Ok(response)
    }

    async fn get_json<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, String)],
    ) -> Result<T> {
        self.get_user_json(path, None, query).await
    }

    async fn get_user_json<T: DeserializeOwned>(
        &self,
        path: &str,
        session_token: Option<&str>,
        query: &[(&str, String)],
    ) -> Result<T> {
        let request = self.http.get(self.endpoint(path)).timeout(REQUEST_TIMEOUT);
        let request = query
            .iter()
            .fold(request, |acc, (key, value)| acc.query(&[(*key, &**value)]));
        let response = self.send_with_user(request, session_token).await?;
        Self::decode(response, path).await
    }

    async fn post_json<B: serde::Serialize, T: DeserializeOwned>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<T> {
        self.post_user_json(path, None, body).await
    }

    async fn post_user_json<B: serde::Serialize, T: DeserializeOwned>(
        &self,
        path: &str,
        session_token: Option<&str>,
        body: &B,
    ) -> Result<T> {
        let response = self
            .send_with_user(
                self.http
                    .post(self.endpoint(path))
                    .json(body)
                    .timeout(REQUEST_TIMEOUT),
                session_token,
            )
            .await?;
        Self::decode(response, path).await
    }

    async fn post_user_empty<B: serde::Serialize>(
        &self,
        path: &str,
        session_token: Option<&str>,
        body: Option<&B>,
    ) -> Result<()> {
        let mut request = self.http.post(self.endpoint(path)).timeout(REQUEST_TIMEOUT);
        if let Some(b) = body {
            request = request.json(b);
        }
        let response = self.send_with_user(request, session_token).await?;
        let status = response.status();
        if !status.is_success() {
            let detail = response
                .text()
                .await
                .unwrap_or_default()
                .lines()
                .next()
                .unwrap_or("")
                .to_string();
            bail!("Vessel Server [{status}] {path}: {}", detail.trim());
        }
        Ok(())
    }

    async fn decode<T: DeserializeOwned>(response: reqwest::Response, path: &str) -> Result<T> {
        let status = response.status();
        if !status.is_success() {
            let detail = response
                .text()
                .await
                .unwrap_or_default()
                .lines()
                .next()
                .unwrap_or("")
                .to_string();
            bail!("Vessel Server [{status}] {path}: {}", detail.trim());
        }
        response
            .json::<T>()
            .await
            .with_context(|| format!("Vessel Server вернул неожиданный ответ для {path}"))
    }

    pub async fn info(&self) -> Result<ServerInfo> {
        // через send(): обязательный Authorization: Bearer
        let response = self
            .send(
                self.http
                    .get(self.endpoint("/capabilities"))
                    .timeout(REQUEST_TIMEOUT),
            )
            .await?;
        Self::decode(response, "/capabilities").await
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
                },
            )
            .await?;
        Ok(response.tracks)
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
        let response: ResolveSourceResponse = self
            .post_json(
                &path,
                &ResolveSourceRequest {
                    track: track.clone(),
                    prefer_relay,
                    preferred_source,
                },
            )
            .await?;
        let mut source = response.source;
        if let Some(relay_path) = response.relay_path {
            let url = Url::parse(&format!("{}{}", self.base, relay_path))
                .context("Vessel Server вернул некорректный relay_path")?;
            source.url = url;
            source.headers.insert(
                "Authorization".to_string(),
                format!("Bearer {}", self.token),
            );
            source.supports_range = true;
        }
        Ok(source)
    }

    // -----------------------------------------------------------------------
    // Auth & Captcha
    // -----------------------------------------------------------------------

    pub async fn auth_captcha(&self) -> Result<CaptchaChallenge> {
        self.get_json("/auth/captcha", &[]).await
    }

    pub async fn auth_register(&self, req: &RegisterRequest) -> Result<AuthResponse> {
        self.post_json("/auth/register", req).await
    }

    pub async fn auth_login(&self, req: &LoginRequest) -> Result<AuthResponse> {
        self.post_json("/auth/login", req).await
    }

    pub async fn auth_session(&self, token: &str) -> Result<SessionResponse> {
        self.get_user_json("/auth/session", Some(token), &[]).await
    }

    pub async fn auth_logout(&self, token: &str) -> Result<()> {
        self.post_user_empty::<()>("/auth/logout", Some(token), None)
            .await
    }

    // -----------------------------------------------------------------------
    // User Storage & Sync
    // -----------------------------------------------------------------------

    pub async fn user_profile(&self, token: &str) -> Result<UserInfo> {
        self.get_user_json("/user/profile", Some(token), &[]).await
    }

    pub async fn user_update_profile(
        &self,
        token: &str,
        req: &UpdateProfileRequest,
    ) -> Result<UserInfo> {
        self.post_user_json("/user/profile", Some(token), req).await
    }

    pub async fn user_library(&self, token: &str) -> Result<UserLibraryResponse> {
        self.get_user_json("/user/library", Some(token), &[]).await
    }

    pub async fn user_library_toggle(
        &self,
        token: &str,
        req: &ToggleLikeRequest,
    ) -> Result<ToggleLikeResponse> {
        self.post_user_json("/user/library/toggle", Some(token), req)
            .await
    }

    pub async fn user_playlists(&self, token: &str) -> Result<UserPlaylistsResponse> {
        self.get_user_json("/user/playlists", Some(token), &[])
            .await
    }

    pub async fn user_playlists_save(&self, token: &str, req: &SavePlaylistRequest) -> Result<()> {
        self.post_user_empty("/user/playlists/save", Some(token), Some(req))
            .await
    }

    pub async fn user_playlists_delete(
        &self,
        token: &str,
        req: &DeletePlaylistRequest,
    ) -> Result<()> {
        self.post_user_empty("/user/playlists/delete", Some(token), Some(req))
            .await
    }

    pub async fn user_history(&self, token: &str) -> Result<UserLibraryResponse> {
        self.get_user_json("/user/history", Some(token), &[]).await
    }

    pub async fn user_migrate(&self, token: &str, req: &MigrateDataRequest) -> Result<()> {
        self.post_user_empty("/user/migrate", Some(token), Some(req))
            .await
    }

    pub async fn user_settings(
        &self,
        token: &str,
    ) -> Result<crate::protocol::UserSettingsResponse> {
        self.get_user_json("/user/settings", Some(token), &[]).await
    }

    pub async fn user_settings_save(
        &self,
        token: &str,
        req: &crate::protocol::SaveUserSettingsRequest,
    ) -> Result<crate::protocol::SaveUserSettingsResponse> {
        self.post_user_json("/user/settings", Some(token), req)
            .await
    }

    pub async fn user_followed_artists(
        &self,
        token: &str,
    ) -> Result<crate::protocol::UserFollowedArtistsResponse> {
        self.get_user_json("/user/artists", Some(token), &[]).await
    }

    pub async fn user_follow_artist(
        &self,
        token: &str,
        req: &crate::protocol::FollowArtistRequest,
    ) -> Result<()> {
        self.post_user_empty("/user/artists/follow", Some(token), Some(req))
            .await
    }

    pub async fn user_unfollow_artist(
        &self,
        token: &str,
        req: &crate::protocol::UnfollowArtistRequest,
    ) -> Result<()> {
        self.post_user_empty("/user/artists/unfollow", Some(token), Some(req))
            .await
    }

    pub async fn user_sync_artists(
        &self,
        token: &str,
        req: &crate::protocol::SyncArtistsRequest,
    ) -> Result<crate::protocol::SyncArtistsResponse> {
        self.post_user_json("/user/artists/sync", Some(token), req)
            .await
    }

    // -----------------------------------------------------------------------
    // Vault & User Provider Credentials (Этап 6.5.1.D)
    // -----------------------------------------------------------------------

    pub async fn user_credentials(
        &self,
        session_token: &str,
    ) -> Result<crate::protocol::UserCredentialsResponse, VaultTransportError> {
        let request = self
            .http
            .get(self.endpoint("/user/credentials"))
            .timeout(REQUEST_TIMEOUT);
        let response = self
            .send_with_user(request, Some(session_token))
            .await
            .map_err(|e| VaultTransportError::Network(e.to_string()))?;

        let status = response.status();
        if status == reqwest::StatusCode::UNAUTHORIZED {
            return Err(VaultTransportError::Unauthorized);
        }
        if status == reqwest::StatusCode::CONFLICT {
            return Err(VaultTransportError::Conflict);
        }
        if status == reqwest::StatusCode::SERVICE_UNAVAILABLE {
            return Err(VaultTransportError::ServiceUnavailable);
        }
        if !status.is_success() {
            let detail = response
                .text()
                .await
                .unwrap_or_default()
                .lines()
                .next()
                .unwrap_or("")
                .to_string();
            return Err(VaultTransportError::Server { status, detail });
        }
        response
            .json::<crate::protocol::UserCredentialsResponse>()
            .await
            .map_err(|e| VaultTransportError::Decode(e.to_string()))
    }

    pub async fn user_credentials_save(
        &self,
        session_token: &str,
        req: &crate::protocol::SaveUserCredentialRequest,
    ) -> Result<crate::protocol::SaveUserCredentialResponse, VaultTransportError> {
        let request = self
            .http
            .put(self.endpoint("/user/credentials"))
            .json(req)
            .timeout(REQUEST_TIMEOUT);
        let response = self
            .send_with_user(request, Some(session_token))
            .await
            .map_err(|e| VaultTransportError::Network(e.to_string()))?;

        let status = response.status();
        if status == reqwest::StatusCode::UNAUTHORIZED {
            return Err(VaultTransportError::Unauthorized);
        }
        if status == reqwest::StatusCode::CONFLICT {
            return Err(VaultTransportError::Conflict);
        }
        if status == reqwest::StatusCode::SERVICE_UNAVAILABLE {
            return Err(VaultTransportError::ServiceUnavailable);
        }
        if !status.is_success() {
            let detail = response
                .text()
                .await
                .unwrap_or_default()
                .lines()
                .next()
                .unwrap_or("")
                .to_string();
            return Err(VaultTransportError::Server { status, detail });
        }
        response
            .json::<crate::protocol::SaveUserCredentialResponse>()
            .await
            .map_err(|e| VaultTransportError::Decode(e.to_string()))
    }

    pub async fn user_credentials_delete(
        &self,
        session_token: &str,
        provider: &str,
    ) -> Result<crate::protocol::DeleteUserCredentialResponse, VaultTransportError> {
        let path = format!("/user/credentials/{provider}");
        let request = self
            .http
            .delete(self.endpoint(&path))
            .timeout(REQUEST_TIMEOUT);
        let response = self
            .send_with_user(request, Some(session_token))
            .await
            .map_err(|e| VaultTransportError::Network(e.to_string()))?;

        let status = response.status();
        if status == reqwest::StatusCode::UNAUTHORIZED {
            return Err(VaultTransportError::Unauthorized);
        }
        if status == reqwest::StatusCode::CONFLICT {
            return Err(VaultTransportError::Conflict);
        }
        if status == reqwest::StatusCode::SERVICE_UNAVAILABLE {
            return Err(VaultTransportError::ServiceUnavailable);
        }
        if !status.is_success() {
            let detail = response
                .text()
                .await
                .unwrap_or_default()
                .lines()
                .next()
                .unwrap_or("")
                .to_string();
            return Err(VaultTransportError::Server { status, detail });
        }
        response
            .json::<crate::protocol::DeleteUserCredentialResponse>()
            .await
            .map_err(|e| VaultTransportError::Decode(e.to_string()))
    }

    pub async fn genius_artist(&self, name: &str) -> Result<GeniusArtistResponse> {
        let pairs = [("q", name.to_string())];
        self.get_json("/genius/artist", &pairs).await
    }

    pub async fn lyrics(
        &self,
        track_name: Option<&str>,
        artist_name: Option<&str>,
        album_name: Option<&str>,
        duration: Option<f64>,
        q: Option<&str>,
        search: Option<bool>,
    ) -> Result<serde_json::Value> {
        let mut pairs: Vec<(&str, String)> = Vec::new();
        if let Some(t) = track_name {
            pairs.push(("track_name", t.to_string()));
        }
        if let Some(a) = artist_name {
            pairs.push(("artist_name", a.to_string()));
        }
        if let Some(al) = album_name {
            pairs.push(("album_name", al.to_string()));
        }
        if let Some(d) = duration {
            pairs.push(("duration", d.to_string()));
        }
        if let Some(query) = q {
            pairs.push(("q", query.to_string()));
        }
        if let Some(s) = search {
            pairs.push(("search", s.to_string()));
        }
        self.get_json("/lyrics", &pairs).await
    }

    pub async fn report_now_playing(&self, track: &TrackRef) -> Result<()> {
        self.post_user_empty("/platform/now-playing", None, Some(track))
            .await
    }

    pub async fn platform_now_playing(&self) -> Result<Vec<TrackRef>> {
        self.get_json("/platform/now-playing", &[]).await
    }

    pub async fn send_telemetry_batch(
        &self,
        req: &crate::protocol::TelemetryBatchRequest,
    ) -> Result<crate::protocol::TelemetryBatchResponse> {
        self.post_user_json("/telemetry/batch", None, req).await
    }

    pub async fn wave_start(
        &self,
        req: &crate::protocol::ServerWaveStartRequest,
    ) -> Result<crate::protocol::ServerWaveChunkResponse> {
        let response = self
            .send_with_user(
                self.http
                    .post(self.endpoint("/wave/start"))
                    .json(req)
                    .timeout(std::time::Duration::from_secs(30)),
                None,
            )
            .await?;
        Self::decode(response, "/wave/start").await
    }

    pub async fn wave_next(
        &self,
        req: &crate::protocol::ServerWaveNextRequest,
    ) -> Result<crate::protocol::ServerWaveChunkResponse> {
        let response = self
            .send_with_user(
                self.http
                    .post(self.endpoint("/wave/next"))
                    .json(req)
                    .timeout(std::time::Duration::from_secs(25)),
                None,
            )
            .await?;
        Self::decode(response, "/wave/next").await
    }

    pub async fn home_recommendations(
        &self,
        req: &crate::protocol::ServerHomeRecommendationsRequest,
    ) -> Result<crate::protocol::ServerHomeRecommendationsResponse> {
        let response = self
            .send_with_user(
                self.http
                    .post(self.endpoint("/recommendations/home"))
                    .json(req)
                    .timeout(std::time::Duration::from_secs(30)),
                None,
            )
            .await?;
        Self::decode(response, "/recommendations/home").await
    }

    pub async fn explore_recommendations(
        &self,
        req: &crate::protocol::ServerExploreRequest,
    ) -> Result<crate::protocol::ServerExploreResponse> {
        let response = self
            .send_with_user(
                self.http
                    .post(self.endpoint("/recommendations/explore"))
                    .json(req)
                    .timeout(std::time::Duration::from_secs(30)),
                None,
            )
            .await?;
        Self::decode(response, "/recommendations/explore").await
    }

    pub async fn user_taste(&self) -> Result<crate::protocol::UserTasteResponse> {
        self.get_user_json("/user/taste", None, &[]).await
    }

    pub async fn set_taste_preference(
        &self,
        req: &crate::protocol::SetTastePreferenceRequest,
    ) -> Result<crate::protocol::UserTasteResponse> {
        self.post_user_json("/user/taste/preferences", None, req)
            .await
    }

    pub async fn user_stats(&self, period: &str) -> Result<crate::protocol::UserStatsResponse> {
        let query = [("period", period.to_string())];
        self.get_user_json("/user/stats", None, &query).await
    }

    pub async fn exclude_track(
        &self,
        req: &crate::protocol::ExcludeTrackRequest,
    ) -> Result<crate::protocol::ExcludeTrackResponse> {
        self.post_user_json("/user/taste/exclude", None, req).await
    }

    pub async fn unexclude_track(
        &self,
        req: &crate::protocol::ExcludeTrackRequest,
    ) -> Result<()> {
        self.post_user_empty("/user/taste/unexclude", None, Some(req))
            .await
    }

    pub async fn exclude_artist(
        &self,
        req: &crate::protocol::ExcludeArtistRequest,
    ) -> Result<crate::protocol::ExcludeArtistResponse> {
        self.post_user_json("/user/taste/exclude-artist", None, req)
            .await
    }

    pub async fn track_station(
        &self,
        req: &crate::protocol::ServerTrackStationRequest,
    ) -> Result<crate::protocol::ServerWaveChunkResponse> {
        let response = self
            .send_with_user(
                self.http
                    .post(self.endpoint("/wave/station"))
                    .json(req)
                    .timeout(std::time::Duration::from_secs(30)),
                None,
            )
            .await?;
        Self::decode(response, "/wave/station").await
    }

    // --- Community: Friends, Rooms, Chat, Listeners ---

    pub async fn community_overview(&self) -> Result<crate::protocol::CommunityOverviewResponse> {
        self.get_user_json("/community/overview", None, &[]).await
    }

    pub async fn community_presence_heartbeat(
        &self,
        current_track: Option<TrackRef>,
    ) -> Result<()> {
        let req = crate::protocol::CommunityPresenceHeartbeatRequest { current_track };
        self.post_user_empty("/community/presence/heartbeat", None, Some(&req))
            .await
    }

    pub async fn community_friends_search(
        &self,
        query: &str,
    ) -> Result<crate::protocol::CommunityUsersSearchResponse> {
        let q = [("q", query.to_string())];
        self.get_user_json("/community/friends/search", None, &q)
            .await
    }

    pub async fn community_friends_request(
        &self,
        req: &crate::protocol::SendFriendRequestBody,
    ) -> Result<String> {
        let val: serde_json::Value = self
            .post_user_json("/community/friends/request", None, req)
            .await?;
        Ok(val
            .get("status")
            .and_then(|v| v.as_str())
            .unwrap_or("sent")
            .to_string())
    }

    pub async fn community_friends_accept(&self, user_id: &str) -> Result<()> {
        let req = crate::protocol::FriendTargetBody {
            user_id: user_id.to_string(),
        };
        self.post_user_empty("/community/friends/accept", None, Some(&req))
            .await
    }

    pub async fn community_friends_remove(&self, user_id: &str) -> Result<()> {
        let req = crate::protocol::FriendTargetBody {
            user_id: user_id.to_string(),
        };
        self.post_user_empty("/community/friends/remove", None, Some(&req))
            .await
    }

    pub async fn community_room_create(
        &self,
        req: &crate::protocol::CreateRoomRequest,
    ) -> Result<crate::protocol::RoomResponse> {
        self.post_user_json("/community/rooms", None, req).await
    }

    pub async fn community_room_join(
        &self,
        req: &crate::protocol::JoinRoomRequest,
    ) -> Result<crate::protocol::RoomResponse> {
        self.post_user_json("/community/rooms/join", None, req).await
    }

    pub async fn community_room_get(&self, room_id: &str) -> Result<crate::protocol::RoomResponse> {
        self.get_user_json(&format!("/community/rooms/{room_id}"), None, &[])
            .await
    }

    pub async fn community_room_leave(&self, room_id: &str) -> Result<()> {
        self.post_user_empty::<serde_json::Value>(
            &format!("/community/rooms/{room_id}/leave"),
            None,
            None,
        )
        .await
    }

    pub async fn community_room_close(&self, room_id: &str) -> Result<()> {
        self.post_user_empty::<serde_json::Value>(
            &format!("/community/rooms/{room_id}/close"),
            None,
            None,
        )
        .await
    }

    pub async fn community_room_host_sync(
        &self,
        room_id: &str,
        req: &crate::protocol::RoomHostSyncRequest,
    ) -> Result<crate::protocol::RoomPlaybackState> {
        self.post_user_json(&format!("/community/rooms/{room_id}/sync"), None, req)
            .await
    }

    pub async fn community_room_chat(
        &self,
        room_id: &str,
        text: &str,
    ) -> Result<crate::protocol::RoomChatMessage> {
        let req = crate::protocol::RoomChatSendRequest {
            text: text.to_string(),
        };
        self.post_user_json(&format!("/community/rooms/{room_id}/chat"), None, &req)
            .await
    }

    pub async fn community_room_suggest(
        &self,
        room_id: &str,
        track: &TrackRef,
    ) -> Result<crate::protocol::RoomTrackSuggestion> {
        let req = crate::protocol::RoomSuggestTrackRequest {
            track: track.clone(),
        };
        self.post_user_json(&format!("/community/rooms/{room_id}/suggest"), None, &req)
            .await
    }

    pub async fn community_room_decide_suggestion(
        &self,
        room_id: &str,
        suggestion_id: &str,
        approve: bool,
        play_immediately: bool,
    ) -> Result<Option<TrackRef>> {
        let req = crate::protocol::RoomDecideSuggestionRequest {
            approve,
            play_immediately,
        };
        let val: serde_json::Value = self
            .post_user_json(
                &format!("/community/rooms/{room_id}/suggestions/{suggestion_id}/decide"),
                None,
                &req,
            )
            .await?;
        Ok(val
            .get("approved_track")
            .and_then(|v| serde_json::from_value::<TrackRef>(v.clone()).ok()))
    }

    pub async fn community_room_kick(
        &self,
        room_id: &str,
        user_id: &str,
    ) -> Result<crate::protocol::RoomResponse> {
        let req = crate::protocol::RoomUserActionRequest {
            user_id: user_id.to_string(),
        };
        self.post_user_json(&format!("/community/rooms/{room_id}/kick"), None, &req)
            .await
    }

    pub async fn community_room_transfer(
        &self,
        room_id: &str,
        user_id: &str,
    ) -> Result<crate::protocol::RoomResponse> {
        let req = crate::protocol::RoomUserActionRequest {
            user_id: user_id.to_string(),
        };
        self.post_user_json(&format!("/community/rooms/{room_id}/transfer"), None, &req)
            .await
    }

    pub async fn community_user_profile(
        &self,
        user_id: &str,
        period: Option<&str>,
    ) -> Result<crate::protocol::CommunityUserProfileResponse> {
        let mut query = Vec::new();
        if let Some(p) = period.map(str::trim).filter(|s| !s.is_empty()) {
            query.push(("period", p.to_string()));
        }
        self.get_user_json(
            &format!("/community/users/{}/profile", urlencoding(user_id)),
            None,
            &query,
        )
        .await
    }
}

fn urlencoding(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                String::from(byte as char)
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

fn provider_site(kind: ProviderKind) -> Url {
    let raw = match kind {
        ProviderKind::SoundCloud => "https://soundcloud.com",
        ProviderKind::YandexMusic => "https://music.yandex.ru",
        ProviderKind::Deezer => "https://www.deezer.com",
        ProviderKind::Spotify => "https://open.spotify.com",
        ProviderKind::YouTubeMusic => "https://music.youtube.com",
        ProviderKind::Local => "file:///",
    };
    Url::parse(raw).expect("статический URL правильный")
}

/// Провайдер, делегирующий MusicProvider на Vessel Server.
#[derive(Clone, Debug)]
pub struct ServerProvider {
    kind: ProviderKind,
    client: ServerClient,
    preferred_source: Option<String>,
}

impl ServerProvider {
    pub fn new(kind: ProviderKind, client: ServerClient) -> Self {
        Self {
            kind,
            client,
            preferred_source: None,
        }
    }

    pub fn with_preferred_source(
        kind: ProviderKind,
        client: ServerClient,
        preferred_source: Option<String>,
    ) -> Self {
        Self {
            kind,
            client,
            preferred_source,
        }
    }

    pub fn client(&self) -> &ServerClient {
        &self.client
    }

    pub fn set_preferred_source(&mut self, preferred: Option<String>) {
        self.preferred_source = preferred;
    }
}

#[async_trait]
impl MusicProvider for ServerProvider {
    fn kind(&self) -> ProviderKind {
        self.kind
    }

    fn is_remote(&self) -> bool {
        true
    }

    fn attribution(&self) -> crate::provider::Attribution {
        crate::provider::Attribution {
            label: format!("{} · Vessel Server", self.kind.label()),
            url: provider_site(self.kind),
        }
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    async fn search(&self, query: &str, cursor: Option<&str>) -> Result<SearchPage> {
        self.client.search(self.kind, query, cursor).await
    }

    async fn search_collections(
        &self,
        query: &str,
        kind: CollectionKind,
    ) -> Result<Vec<CollectionItem>> {
        self.client.search_collections(self.kind, query, kind).await
    }

    async fn artist_profile(&self, artist_id: &str) -> Result<ArtistProfile> {
        self.client.artist_profile(self.kind, artist_id).await
    }

    async fn artist_all_tracks(&self, artist_id: &str) -> Result<Vec<TrackRef>> {
        self.client.artist_all_tracks(self.kind, artist_id).await
    }

    async fn import_playlist(&self, url: &Url) -> Result<ImportedPlaylist> {
        self.client
            .import_playlist(self.kind, &url.to_string())
            .await
    }

    async fn related(&self, track: &TrackRef, limit: usize) -> Result<Vec<TrackRef>> {
        self.client.related(Some(self.kind), track, limit).await
    }

    async fn personal_wave(&self, limit: usize) -> Result<Vec<TrackRef>> {
        self.client.personal_wave(self.kind, limit).await
    }

    async fn liked_tracks(&self, profile_url: Option<&str>) -> Result<Vec<TrackRef>> {
        self.client.liked_tracks(self.kind, profile_url).await
    }

    async fn playback_source(&self, track: &TrackRef) -> Result<PlaybackSource> {
        // Офлайн и повторные прослушивания: локальный кэш важнее сервера
        if let Some(cached) = crate::provider::cache::cached_source(track) {
            return Ok(cached);
        }
        self.client
            .playback_source_with_preferred(track, true, self.preferred_source.clone())
            .await
    }
}
