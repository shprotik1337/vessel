use serde::{Deserialize, Serialize};
use url::Url;

use super::redacted_opt;
use crate::model::{PlaybackSource, ProviderKind, TrackRef};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SearchPage {
    pub tracks: Vec<TrackRef>,
    pub next_cursor: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ImportedPlaylist {
    pub title: String,
    pub description: String,
    pub source_url: Url,
    pub cover_url: Option<Url>,
    pub tracks: Vec<TrackRef>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CollectionKind {
    Playlist,
    Album,
    Artist,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CollectionItem {
    pub kind: CollectionKind,
    pub provider: ProviderKind,
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub artwork_url: Option<Url>,
    pub web_url: Url,
    pub track_count: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExternalLink {
    pub name: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ArtistProfile {
    pub name: String,
    pub avatar_url: Option<Url>,
    pub popular_tracks: Vec<TrackRef>,
    pub releases: Vec<CollectionItem>,
    #[serde(default)]
    pub header_image_url: Option<Url>,
    #[serde(default)]
    pub monthly_listeners: Option<u64>,
    #[serde(default)]
    pub verified: bool,
    #[serde(default)]
    pub biography: Option<String>,
    #[serde(default)]
    pub external_links: Vec<ExternalLink>,
}

pub const API_PREFIX: &str = "/api/v1";
pub const API_VERSION: &str = "v1";

/// Заголовок, в котором клиент передаёт серверу свои учётные данные
/// (sp_dc, ARL, …). Значение — base64url(JSON `UserCredentials`).
/// Сервер НЕ хранит аккаунтов: каждый запрос работает под аккаунтом клиента.
pub const CREDENTIALS_HEADER: &str = "x-vessel-credentials";

/// Заголовок пользовательской сессии Vessel Server
pub const USER_SESSION_HEADER: &str = "x-vessel-session";

/// Заголовок анонимного идентификатора установки (для телеметрии и Моей волны без входа)
pub const DEVICE_ID_HEADER: &str = "x-vessel-device";

/// Учётные данные клиента для серверной обработки. Клиент собирает их из
/// своего SecretStore, сервер строит провайдера на каждый запрос из этих
/// полей вместо собственных сохранённых аккаунтов.
#[derive(Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct UserCredentials {
    #[serde(default)]
    pub soundcloud_client_id: Option<String>,
    #[serde(default)]
    pub soundcloud_oauth_token: Option<String>,
    #[serde(default)]
    pub yandex_token: Option<String>,
    #[serde(default)]
    pub deezer_arl: Option<String>,
    #[serde(default)]
    pub spotify_sp_dc: Option<String>,
    #[serde(default)]
    pub spotify_oauth_refresh: Option<String>,
    #[serde(default)]
    pub youtube_cookie: Option<String>,
    #[serde(default)]
    pub youtube_oauth_refresh: Option<String>,
    #[serde(default)]
    pub vk_token: Option<String>,
}

impl std::fmt::Debug for UserCredentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UserCredentials")
            .field("soundcloud_client_id", &redacted_opt(&self.soundcloud_client_id))
            .field("soundcloud_oauth_token", &redacted_opt(&self.soundcloud_oauth_token))
            .field("yandex_token", &redacted_opt(&self.yandex_token))
            .field("deezer_arl", &redacted_opt(&self.deezer_arl))
            .field("spotify_sp_dc", &redacted_opt(&self.spotify_sp_dc))
            .field("spotify_oauth_refresh", &redacted_opt(&self.spotify_oauth_refresh))
            .field("youtube_cookie", &redacted_opt(&self.youtube_cookie))
            .field("youtube_oauth_refresh", &redacted_opt(&self.youtube_oauth_refresh))
            .field("vk_token", &redacted_opt(&self.vk_token))
            .finish()
    }
}

/// Максимально допустимая длина заголовка `x-vessel-credentials` (в байтах) до декодирования.
pub const MAX_CREDENTIALS_HEADER_LEN: usize = 16 * 1024;

impl UserCredentials {
    /// true, если не передано ни одного ключа — заголовок можно не слать.
    pub fn is_empty(&self) -> bool {
        self.soundcloud_client_id.is_none()
            && self.soundcloud_oauth_token.is_none()
            && self.yandex_token.is_none()
            && self.deezer_arl.is_none()
            && self.spotify_sp_dc.is_none()
            && self.spotify_oauth_refresh.is_none()
            && self.youtube_cookie.is_none()
            && self.youtube_oauth_refresh.is_none()
            && self.vk_token.is_none()
    }

    /// base64url(JSON) для транспорта в заголовке.
    pub fn encode(&self) -> Result<String, serde_json::Error> {
        use base64::Engine;
        let json = serde_json::to_vec(self)?;
        Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(json))
    }

    /// Обратная операция: заголовок → credentials. Ограничивает сырой размер
    /// заголовка и отклоняет управляющие символы (`\r`, `\n`, `\0`) в полях.
    pub fn decode(raw: &str) -> Result<Self, anyhow::Error> {
        use anyhow::Context;
        use base64::Engine;
        let trimmed = raw.trim();
        if trimmed.len() > MAX_CREDENTIALS_HEADER_LEN {
            anyhow::bail!("заголовок учётных данных превышает допустимый размер");
        }
        let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(trimmed)
            .context("заголовок учётных данных повреждён (base64)")?;
        if bytes.len() > MAX_CREDENTIALS_HEADER_LEN {
            anyhow::bail!("раскодированные учётные данные превышают допустимый размер");
        }
        let creds: Self = serde_json::from_slice(&bytes)
            .context("заголовок учётных данных повреждён (JSON)")?;
        let fields = [
            creds.soundcloud_client_id.as_deref(),
            creds.soundcloud_oauth_token.as_deref(),
            creds.yandex_token.as_deref(),
            creds.deezer_arl.as_deref(),
            creds.spotify_sp_dc.as_deref(),
            creds.spotify_oauth_refresh.as_deref(),
            creds.youtube_cookie.as_deref(),
            creds.youtube_oauth_refresh.as_deref(),
            creds.vk_token.as_deref(),
        ];
        if fields
            .into_iter()
            .flatten()
            .any(|v| v.contains(['\r', '\n', '\0']))
        {
            anyhow::bail!("учётные данные содержат запрещённые управляющие символы");
        }
        Ok(creds)
    }
}

/// Сегмент провайдера в URL (`/providers/youtube_music/...`).
pub fn kind_segment(kind: ProviderKind) -> &'static str {
    match kind {
        ProviderKind::SoundCloud => "soundcloud",
        ProviderKind::YandexMusic => "yandex_music",
        ProviderKind::Deezer => "deezer",
        ProviderKind::Spotify => "spotify",
        ProviderKind::YouTubeMusic => "youtube_music",
        ProviderKind::VkMusic => "vk_music",
        ProviderKind::Local => "local",
    }
}

pub fn kind_from_segment(segment: &str) -> Option<ProviderKind> {
    match segment {
        "soundcloud" => Some(ProviderKind::SoundCloud),
        "yandex_music" => Some(ProviderKind::YandexMusic),
        "deezer" => Some(ProviderKind::Deezer),
        "spotify" => Some(ProviderKind::Spotify),
        "youtube_music" => Some(ProviderKind::YouTubeMusic),
        "vk_music" | "vk" => Some(ProviderKind::VkMusic),
        "local" => Some(ProviderKind::Local),
        _ => None,
    }
}

/// Ответ `GET /api/v1/capabilities` — рукопожатие сервера (§9 задачи).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ServerInfo {
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub api_version: String,
    #[serde(default)]
    pub capabilities: ServerCapabilities,
    /// Сегменты провайдеров, доступных на этом сервере прямо сейчас.
    #[serde(default)]
    pub providers: Vec<String>,
    /// Сегменты провайдеров с активными проверенными гостевыми аккаунтами на сервере.
    #[serde(default)]
    pub guest_providers: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ServerCapabilities {
    /// Сервер обрабатывает запросы к провайдерам.
    #[serde(default)]
    pub processing: bool,
    /// Полный Vessel Server: хранит пользователей (users/*).
    #[serde(default)]
    pub user_storage: bool,
    /// Сервер умеет транзитом отдавать аудио (`/api/v1/s/{token}`).
    #[serde(default)]
    pub playback_relay: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PageResponse {
    pub page: SearchPage,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CollectionsResponse {
    pub items: Vec<CollectionItem>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TracksResponse {
    pub tracks: Vec<TrackRef>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProfileResponse {
    pub profile: ArtistProfile,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ImportedPlaylistResponse {
    pub playlist: ImportedPlaylist,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RelatedRequest {
    pub track: TrackRef,
    #[serde(default = "default_limit")]
    pub limit: usize,
    #[serde(default)]
    pub target_provider: Option<ProviderKind>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ImportPlaylistRequest {
    pub url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LikedRequest {
    #[serde(default)]
    pub profile_url: Option<String>,
}

/// Разрешение источника воспроизведения. `prefer_relay=true` — сервер обязан
/// вернуть транзитный путь, даже если URL не IP-привязанный (гео-клиент).
/// `preferred_source` — желаемый источник звука для метаданных ("auto" | "youtube_music" | "deezer").
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ResolveSourceRequest {
    pub track: TrackRef,
    #[serde(default)]
    pub prefer_relay: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preferred_source: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ResolveSourceResponse {
    pub source: PlaybackSource,
    /// Если задан — клиент обязан стримить через этот путь сервера вместо
    /// `source.url` (url в `source` тогда остаётся исходным, для информации).
    #[serde(default)]
    pub relay_path: Option<String>,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct ProbeProviderRequest {
    pub credential: String,
}

impl std::fmt::Debug for ProbeProviderRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProbeProviderRequest")
            .field("credential", &"[REDACTED]")
            .finish()
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ProbeProviderResponse {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

fn default_limit() -> usize {
    12
}

/// Строковый код CollectionKind для query-параметров.
pub fn collection_segment(kind: CollectionKind) -> &'static str {
    match kind {
        CollectionKind::Playlist => "playlist",
        CollectionKind::Album => "album",
        CollectionKind::Artist => "artist",
    }
}

pub fn collection_from_segment(segment: &str) -> Option<CollectionKind> {
    match segment.trim().to_ascii_lowercase().as_str() {
        "playlist" | "playlists" => Some(CollectionKind::Playlist),
        "album" | "albums" => Some(CollectionKind::Album),
        "artist" | "artists" => Some(CollectionKind::Artist),
        _ => None,
    }
}

