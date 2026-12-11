//! Общий контракт Vessel Client ↔ Vessel Server (`/api/v1`).
//!
//! Только сериализуемые DTO — HTTP-зависимостей здесь нет, чтобы и клиент
//! (vessel-core), и сервер (crate vessel-server) использовали один источник
//! истины форм.

use serde::{Deserialize, Serialize};

use crate::{
    model::{PlaybackSource, ProviderKind, TrackRef},
    provider::{ArtistProfile, CollectionItem, CollectionKind, ImportedPlaylist, SearchPage},
};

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
}

fn redacted_opt<T>(v: &Option<T>) -> &'static str {
    if v.is_some() { "[REDACTED]" } else { "None" }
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

// ---------------------------------------------------------------------------
// CAPTCHA DTOs
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct CaptchaItem {
    pub id: usize,
    #[serde(default)]
    pub symbol: String, // пустая строка при серверном SVG-рендеринге (ответ не раскрывается в JSON)
    pub x: f32,         // процент 10..90
    pub y: f32,         // процент 15..85
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct CaptchaChallenge {
    pub id: String,
    #[serde(default)]
    pub targets: Vec<String>, // пусто при серверном SVG-рендеринге (порядок виден только на изображении)
    pub items: Vec<CaptchaItem>, // 6 координат кликабельных областей без текстовых ответов
    pub expires_in_secs: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_svg: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board_svg: Option<String>,
}

#[derive(Clone, Deserialize, Serialize, PartialEq)]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

impl std::fmt::Debug for ChangePasswordRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChangePasswordRequest")
            .field("current_password", &"[REDACTED]")
            .field("new_password", &"[REDACTED]")
            .finish()
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct CaptchaSolution {
    pub id: String,
    pub clicks: Vec<usize>, // последовательность id нажатых символов
}

// ---------------------------------------------------------------------------
// Auth DTOs
// ---------------------------------------------------------------------------

pub const ACCESS_TOKEN_PREFIX: &str = "vsl_acc_";
pub const REFRESH_TOKEN_PREFIX: &str = "vsl_ref_";
pub const DEVICE_TOKEN_PREFIX: &str = "vsl_dev_";
pub const LEGACY_SESSION_PREFIX: &str = "vsl_usr_";
pub const TOKEN_MODE_V2: &str = "v2";

#[derive(Clone, Deserialize, Serialize, PartialEq)]
pub struct RegisterRequest {
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub captcha_id: String,
    #[serde(default)]
    pub captcha_clicks: Vec<usize>,
    #[serde(default)]
    pub installation_id: Option<String>,
    #[serde(default)]
    pub device_label: Option<String>,
    /// Клиенты v1.8.0+ передают `Some("v2")` для получения пары `access_token` + `refresh_token`.
    /// Старые клиенты поле не шлют и получают обратно-совместимую 30-дневную сессию.
    #[serde(default)]
    pub token_mode: Option<String>,
}

impl std::fmt::Debug for RegisterRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RegisterRequest")
            .field("username", &self.username)
            .field("password", &"[REDACTED]")
            .field("captcha_id", &self.captcha_id)
            .field("installation_id", &self.installation_id)
            .field("device_label", &self.device_label)
            .field("token_mode", &self.token_mode)
            .finish()
    }
}

#[derive(Clone, Deserialize, Serialize, PartialEq)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub captcha_id: Option<String>,
    #[serde(default)]
    pub captcha_clicks: Option<Vec<usize>>,
    #[serde(default)]
    pub installation_id: Option<String>,
    #[serde(default)]
    pub device_label: Option<String>,
    #[serde(default)]
    pub token_mode: Option<String>,
}

impl std::fmt::Debug for LoginRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoginRequest")
            .field("username", &self.username)
            .field("password", &"[REDACTED]")
            .field("captcha_id", &self.captcha_id)
            .field("installation_id", &self.installation_id)
            .field("device_label", &self.device_label)
            .field("token_mode", &self.token_mode)
            .finish()
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct UserInfo {
    pub id: String,
    pub username: String,
    pub created_at_ms: i64,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub banner_url: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub bio: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct UpdateProfileRequest {
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub banner_url: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub bio: Option<String>,
}

#[derive(Clone, Deserialize, Serialize, PartialEq)]
pub struct AuthResponse {
    pub token: String,
    pub user: UserInfo,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access_expires_at_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
}

impl std::fmt::Debug for AuthResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuthResponse")
            .field("token", &"[REDACTED]")
            .field("user", &self.user)
            .field("access_token", &redacted_opt(&self.access_token))
            .field("refresh_token", &redacted_opt(&self.refresh_token))
            .field("access_expires_at_ms", &self.access_expires_at_ms)
            .field("session_id", &self.session_id)
            .finish()
    }
}

#[derive(Clone, Deserialize, Serialize, PartialEq)]
pub struct RefreshTokenRequest {
    pub refresh_token: String,
}

impl std::fmt::Debug for RefreshTokenRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RefreshTokenRequest")
            .field("refresh_token", &"[REDACTED]")
            .finish()
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct ExchangeLegacySessionRequest {
    #[serde(default)]
    pub installation_id: Option<String>,
    #[serde(default)]
    pub device_label: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct ActiveSessionInfo {
    pub id: String,
    #[serde(default)]
    pub device_id: Option<String>,
    #[serde(default)]
    pub device_label: Option<String>,
    pub created_at_ms: i64,
    pub last_active_at_ms: i64,
    pub expires_at_ms: i64,
    pub current: bool,
    #[serde(default)]
    pub legacy: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct ActiveSessionsResponse {
    pub sessions: Vec<ActiveSessionInfo>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct DeviceChallengeResponse {
    pub challenge_id: String,
    pub nonce: String,
    pub difficulty_bits: u8,
    pub expires_at_ms: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct DeviceRegisterRequest {
    pub device_id: String,
    pub public_key_hex: String,
    pub challenge_id: String,
    pub pow_nonce: u64,
    pub signature_hex: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct DeviceTokenRequest {
    pub device_id: String,
    pub timestamp_ms: i64,
    pub nonce: String,
    pub signature_hex: String,
}

#[derive(Clone, Deserialize, Serialize, PartialEq)]
pub struct DeviceTokenResponse {
    pub token: String,
    pub expires_at_ms: i64,
}

impl std::fmt::Debug for DeviceTokenResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeviceTokenResponse")
            .field("token", &"[REDACTED]")
            .field("expires_at_ms", &self.expires_at_ms)
            .finish()
    }
}

pub fn device_register_signing_message(
    device_id: &str,
    challenge_id: &str,
    pow_nonce: u64,
) -> String {
    format!("vessel-device-register:v1:{device_id}:{challenge_id}:{pow_nonce}")
}

pub fn device_token_signing_message(device_id: &str, timestamp_ms: i64, nonce: &str) -> String {
    format!("vessel-device-token:v1:{device_id}:{timestamp_ms}:{nonce}")
}

pub fn device_pow_input(
    challenge_id: &str,
    challenge_nonce: &str,
    device_id: &str,
    pow_nonce: u64,
) -> String {
    format!("vessel-pow:v1:{challenge_id}:{challenge_nonce}:{device_id}:{pow_nonce}")
}

pub fn has_leading_zero_bits(bytes: &[u8], bits: u8) -> bool {
    let full_bytes = (bits / 8) as usize;
    let rem_bits = bits % 8;
    if bytes.len() < full_bytes + usize::from(rem_bits > 0) {
        return false;
    }
    if bytes[..full_bytes].iter().any(|&b| b != 0) {
        return false;
    }
    if rem_bits > 0 {
        let mask = 0xFFu8 << (8 - rem_bits);
        if (bytes[full_bytes] & mask) != 0 {
            return false;
        }
    }
    true
}

pub fn verify_device_pow(
    challenge_id: &str,
    challenge_nonce: &str,
    device_id: &str,
    pow_nonce: u64,
    difficulty_bits: u8,
) -> bool {
    use sha2::{Digest, Sha256};
    let input = device_pow_input(challenge_id, challenge_nonce, device_id, pow_nonce);
    let digest = Sha256::digest(input.as_bytes());
    has_leading_zero_bits(&digest, difficulty_bits)
}

pub const MAX_DEVICE_POW_DIFFICULTY_BITS: u8 = 24;
pub const MAX_DEVICE_POW_FIELD_LEN: usize = 128;

fn cap_pow_field(s: &str) -> &str {
    if s.len() <= MAX_DEVICE_POW_FIELD_LEN {
        return s;
    }
    let mut end = MAX_DEVICE_POW_FIELD_LEN;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

pub fn solve_device_pow(
    challenge_id: &str,
    challenge_nonce: &str,
    device_id: &str,
    difficulty_bits: u8,
) -> u64 {
    use sha2::{Digest, Sha256};
    use std::io::Write;
    // Защита от CPU-блокировки клиента вредоносным/некорректным сервером (макс. 24 бита = ~16 млн хешей)
    let capped = difficulty_bits.min(MAX_DEVICE_POW_DIFFICULTY_BITS);
    let cid = cap_pow_field(challenge_id);
    let cnonce = cap_pow_field(challenge_nonce);
    let did = cap_pow_field(device_id);
    let mut buf = Vec::with_capacity(
        "vessel-pow:v1:".len() + cid.len() + cnonce.len() + did.len() + 3 + 24,
    );
    buf.extend_from_slice(b"vessel-pow:v1:");
    buf.extend_from_slice(cid.as_bytes());
    buf.push(b':');
    buf.extend_from_slice(cnonce.as_bytes());
    buf.push(b':');
    buf.extend_from_slice(did.as_bytes());
    buf.push(b':');
    let prefix_len = buf.len();
    let mut nonce: u64 = 0;
    loop {
        buf.truncate(prefix_len);
        let _ = write!(&mut buf, "{nonce}");
        let digest = Sha256::digest(&buf);
        if has_leading_zero_bits(&digest, capped) {
            return nonce;
        }
        nonce = nonce.wrapping_add(1);
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct SessionResponse {
    pub user: UserInfo,
    pub active: bool,
}

// ---------------------------------------------------------------------------
// User Storage & Sync DTOs
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct MigrateDataRequest {
    pub library: Vec<TrackRef>,
    pub playlists: Vec<crate::model::Playlist>,
    pub history: Vec<TrackRef>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct UserLibraryResponse {
    pub tracks: Vec<TrackRef>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct UserPlaylistsResponse {
    pub playlists: Vec<crate::model::Playlist>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct ToggleLikeRequest {
    pub track: TrackRef,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct ToggleLikeResponse {
    pub liked: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct SavePlaylistRequest {
    pub playlist: crate::model::Playlist,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct DeletePlaylistRequest {
    pub id: uuid::Uuid,
}

// ---------------------------------------------------------------------------
// Followed Artists Synchronization DTOs
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct UserFollowedArtistsResponse {
    pub artists: Vec<crate::model::FollowedArtist>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct FollowArtistRequest {
    pub artist: crate::model::FollowedArtist,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct UnfollowArtistRequest {
    pub provider: crate::model::ProviderKind,
    pub id: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct SyncArtistsRequest {
    pub artists: Vec<crate::model::FollowedArtist>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct SyncArtistsResponse {
    pub artists: Vec<crate::model::FollowedArtist>,
}

// ---------------------------------------------------------------------------
// User Settings Synchronization DTOs
// ---------------------------------------------------------------------------

fn default_settings_schema_version() -> u32 {
    1
}

/// Синхронизируемые между устройствами пользовательские предпочтения.
/// Содержит ТОЛЬКО подтверждённые кросс-платформенные настройки.
/// Не содержит путей, привязок оборудования, секретов или локальной маршрутизации.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct SyncedUserSettings {
    #[serde(default = "default_settings_schema_version")]
    pub schema_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub customization: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_presets: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommendation_providers: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub include_playlists_in_recommendations: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub excluded_recommendation_playlist_ids: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_similar: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_agc: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autoplay_last: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crossfade_enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crossfade_sec: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history_limit: Option<usize>,
}

impl Default for SyncedUserSettings {
    fn default() -> Self {
        Self {
            schema_version: default_settings_schema_version(),
            language: None,
            theme: None,
            customization: None,
            user_presets: None,
            font: None,
            recommendation_providers: None,
            include_playlists_in_recommendations: None,
            excluded_recommendation_playlist_ids: None,
            auto_similar: None,
            audio_agc: None,
            autoplay_last: None,
            crossfade_enabled: None,
            crossfade_sec: None,
            history_limit: None,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct UserSettingsResponse {
    pub settings: Option<SyncedUserSettings>,
    pub version: i64,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct SaveUserSettingsRequest {
    pub settings: SyncedUserSettings,
    pub expected_version: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct SaveUserSettingsResponse {
    pub version: i64,
    pub updated_at_ms: i64,
}

// ---------------------------------------------------------------------------
// Vault & User Provider Credentials DTOs
// ---------------------------------------------------------------------------

#[derive(Clone, Deserialize, Serialize, PartialEq)]
pub struct SaveUserCredentialRequest {
    pub provider_kind: String,
    pub payload: serde_json::Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_version: Option<i64>,
}

impl std::fmt::Debug for SaveUserCredentialRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SaveUserCredentialRequest")
            .field("provider_kind", &self.provider_kind)
            .field("payload", &"[REDACTED]")
            .field("expected_version", &self.expected_version)
            .finish()
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct SaveUserCredentialResponse {
    pub provider_kind: String,
    pub version: i64,
    pub updated_at_ms: i64,
}

#[derive(Clone, Deserialize, Serialize, PartialEq)]
pub struct UserProviderCredentialItem {
    pub provider_kind: String,
    pub payload: serde_json::Value,
    pub version: i64,
    pub updated_at_ms: i64,
}

impl std::fmt::Debug for UserProviderCredentialItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UserProviderCredentialItem")
            .field("provider_kind", &self.provider_kind)
            .field("payload", &"[REDACTED]")
            .field("version", &self.version)
            .field("updated_at_ms", &self.updated_at_ms)
            .finish()
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct UserCredentialsResponse {
    pub credentials: Vec<UserProviderCredentialItem>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct DeleteUserCredentialResponse {
    pub provider_kind: String,
    pub deleted: bool,
}

// ---------------------------------------------------------------------------
// Genius & Rich Artist Enrichment DTOs
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct GeniusArtistResponse {
    pub name: String,
    pub header_image_url: Option<String>,
    pub avatar_url: Option<String>,
    pub biography: Option<String>,
    pub biography_dom: Option<serde_json::Value>,
    pub social_links: Vec<GeniusSocialLink>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct GeniusSocialLink {
    pub name: String,
    pub url: String,
}

// ---------------------------------------------------------------------------
// Телеметрия прослушиваний и серверная «Моя волна»
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TelemetryContext {
    Wave,
    Search,
    Playlist,
    Album,
    Artist,
    Favorites,
    Recent,
    Queue,
    #[default]
    Other,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TelemetryOutcome {
    Completed,
    Replay,
    Like,
    Unlike,
    EarlySkip,
    MidSkip,
    Skim,
    Error,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct PlaybackCollectionContext {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playlist_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playlist_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_url: Option<String>,
    #[serde(default)]
    pub is_album: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TelemetryEventPayload {
    pub event_id: String,
    pub track: TrackRef,
    pub outcome: TelemetryOutcome,
    #[serde(default)]
    pub context: TelemetryContext,
    #[serde(default)]
    pub active_played_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    pub occurred_at_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wave_session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_playlist_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_playlist_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_playlist_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_playlist_author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_playlist_cover: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_is_album: Option<bool>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct TelemetrySeedPayload {
    #[serde(default)]
    pub liked_tracks: Vec<TrackRef>,
    #[serde(default)]
    pub playlist_tracks: Vec<TrackRef>,
    #[serde(default)]
    pub followed_artists: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct TelemetryBatchRequest {
    #[serde(default)]
    pub events: Vec<TelemetryEventPayload>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<TelemetrySeedPayload>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct TelemetryBatchResponse {
    pub accepted: usize,
    #[serde(default)]
    pub merged_from_device: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ServerWaveStartRequest {
    #[serde(default)]
    pub mood: String,
    #[serde(default)]
    pub language: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style_cluster_id: Option<String>,
    #[serde(default)]
    pub novelty: String,
    #[serde(default)]
    pub providers: Vec<ProviderKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_mode: Option<String>,
    #[serde(default)]
    pub excluded_playlist_ids: Vec<String>,
    #[serde(default)]
    pub liked_tracks: Vec<TrackRef>,
    #[serde(default)]
    pub seed_tracks: Vec<TrackRef>,
    #[serde(default)]
    pub exclude_canonical_keys: Vec<String>,
    #[serde(default)]
    pub limit: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ServerWaveNextRequest {
    pub session_id: String,
    #[serde(default)]
    pub recent_events: Vec<TelemetryEventPayload>,
    #[serde(default)]
    pub exclude_canonical_keys: Vec<String>,
    #[serde(default)]
    pub limit: usize,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ServerWaveChunkResponse {
    pub session_id: String,
    #[serde(default)]
    pub tracks: Vec<TrackRef>,
    #[serde(default)]
    pub has_more: bool,
    #[serde(default)]
    pub taste_profile_ready: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ServerHomeRecommendationsRequest {
    #[serde(default)]
    pub providers: Vec<ProviderKind>,
    #[serde(default)]
    pub liked_tracks: Vec<TrackRef>,
    #[serde(default)]
    pub seed_tracks: Vec<TrackRef>,
    #[serde(default)]
    pub exclude_canonical_keys: Vec<String>,
    #[serde(default)]
    pub limit: usize,
    #[serde(default)]
    pub force_refresh: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ServerHomeRecommendationsResponse {
    #[serde(default)]
    pub tracks: Vec<TrackRef>,
    #[serde(default)]
    pub taste_profile_ready: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ServerExploreRequest {
    #[serde(default)]
    pub providers: Vec<ProviderKind>,
    #[serde(default)]
    pub liked_tracks: Vec<TrackRef>,
    #[serde(default)]
    pub seed_tracks: Vec<TrackRef>,
    #[serde(default)]
    pub limit: usize,
    #[serde(default)]
    pub force_refresh: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ServerExploreResponse {
    #[serde(default)]
    pub artists: Vec<crate::provider::CollectionItem>,
    #[serde(default)]
    pub albums: Vec<crate::provider::CollectionItem>,
    #[serde(default)]
    pub taste_profile_ready: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TastePreference {
    More,
    #[default]
    Medium,
    Less,
    None,
}

impl TastePreference {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::More => "more",
            Self::Medium => "medium",
            Self::Less => "less",
            Self::None => "none",
        }
    }

    pub fn from_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "more" => Self::More,
            "less" => Self::Less,
            "none" => Self::None,
            _ => Self::Medium,
        }
    }

    pub fn weight_multiplier(self) -> f64 {
        match self {
            Self::More => 1.65,
            Self::Medium => 1.0,
            Self::Less => 0.35,
            Self::None => 0.0,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct TasteArtistSummary {
    pub artist_norm: String,
    pub display_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artwork_url: Option<String>,
    #[serde(default)]
    pub score: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct TasteClusterInfo {
    pub cluster_id: String,
    pub percentage: u8,
    #[serde(default)]
    pub preference: TastePreference,
    #[serde(default)]
    pub artists: Vec<TasteArtistSummary>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct UserTasteResponse {
    #[serde(default)]
    pub clusters: Vec<TasteClusterInfo>,
    #[serde(default)]
    pub excluded_artists: Vec<String>,
    #[serde(default)]
    pub total_tracks_heard: u64,
    #[serde(default)]
    pub total_artists: u64,
    #[serde(default)]
    pub taste_profile_ready: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ExcludeTrackRequest {
    pub track: TrackRef,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ExcludeTrackResponse {
    pub canonical_key: String,
    pub artist_norm: String,
    #[serde(default)]
    pub artist_auto_suppressed: bool,
    #[serde(default)]
    pub excluded_count_for_artist: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ExcludeArtistRequest {
    pub artist_name: String,
    pub excluded: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ExcludeArtistResponse {
    pub artist_norm: String,
    pub excluded: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ServerTrackStationRequest {
    pub seed_track: TrackRef,
    #[serde(default)]
    pub providers: Vec<ProviderKind>,
    #[serde(default)]
    pub exclude_canonical_keys: Vec<String>,
    #[serde(default)]
    pub limit: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SetTastePreferenceRequest {
    pub cluster_id: String,
    pub preference: TastePreference,
    #[serde(default)]
    pub artist_norms: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct StatTrackItem {
    pub track: TrackRef,
    pub play_count: u64,
    pub total_played_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct StatArtistItem {
    pub artist_norm: String,
    pub display_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artwork_url: Option<String>,
    pub play_count: u64,
    pub total_played_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct StatRecentItem {
    pub track: TrackRef,
    pub played_at_ms: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct UserStatsResponse {
    pub period: String,
    #[serde(default)]
    pub total_listened_ms: u64,
    #[serde(default)]
    pub top_tracks: Vec<StatTrackItem>,
    #[serde(default)]
    pub top_artists: Vec<StatArtistItem>,
    #[serde(default)]
    pub recent_tracks: Vec<StatRecentItem>,
}

// ---------------------------------------------------------------------------
// Persistent Platform Charts & Public Playlists DTOs
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PlatformChartTrack {
    pub rank: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rank_delta: Option<i32>,
    pub track: TrackRef,
    pub play_count: u64,
    pub unique_listeners: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct PlatformChartArtist {
    pub rank: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rank_delta: Option<i32>,
    pub artist_norm: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<ProviderKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
    pub play_count: u64,
    pub unique_listeners: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct PlatformChartAlbum {
    pub rank: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rank_delta: Option<i32>,
    pub album_key: String,
    pub title: String,
    pub artist_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<ProviderKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artwork_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album_url: Option<String>,
    pub play_count: u64,
    pub unique_listeners: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct PlatformChartPlaylist {
    pub rank: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rank_delta: Option<i32>,
    /// "vessel" | "external"
    pub kind: String,
    /// UUID (для kind == "vessel") или канонический ключ URL (для kind == "external")
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<ProviderKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_url: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mosaic_artworks: Vec<String>,
    #[serde(default)]
    pub track_count: usize,
    pub play_count: u64,
    pub unique_listeners: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct PlatformChartsResponse {
    #[serde(default)]
    pub tracks: Vec<PlatformChartTrack>,
    #[serde(default)]
    pub playlists: Vec<PlatformChartPlaylist>,
    #[serde(default)]
    pub artists: Vec<PlatformChartArtist>,
    #[serde(default)]
    pub albums: Vec<PlatformChartAlbum>,
    #[serde(default)]
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PublicPlaylistResponse {
    pub playlist: crate::model::Playlist,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_id: Option<String>,
}

// ---------------------------------------------------------------------------
// Community: Friends, Rooms, Chat, Track Suggestions, Listeners Leaderboard
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct CommunityUser {
    pub id: String,
    pub username: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default)]
    pub online: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_track: Option<TrackRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_room_id: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct FriendItem {
    pub user: CommunityUser,
    pub since_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct FriendRequestItem {
    pub user: CommunityUser,
    /// "incoming" | "outgoing"
    pub direction: String,
    pub created_at_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ListenerEntry {
    pub rank: usize,
    pub user: CommunityUser,
    pub play_count: u64,
    pub total_played_ms: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ListenersLeaderboard {
    #[serde(default)]
    pub all_time: Vec<ListenerEntry>,
    #[serde(default)]
    pub monthly: Vec<ListenerEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub my_all_time: Option<ListenerEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub my_monthly: Option<ListenerEntry>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CommunityUserProfileResponse {
    pub user: CommunityUser,
    pub created_at_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub banner_url: Option<String>,
    /// "self" | "friends" | "incoming" | "outgoing" | "none"
    pub friendship_status: String,
    pub friends_count: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub all_time_rank: Option<usize>,
    pub all_time_plays: u64,
    pub all_time_played_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monthly_rank: Option<usize>,
    pub monthly_plays: u64,
    pub monthly_played_ms: u64,
    pub stats: UserStatsResponse,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RoomUserActionRequest {
    pub user_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RoomMemberInfo {
    pub user: CommunityUser,
    /// "host" | "guest"
    pub role: String,
    pub joined_at_ms: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct RoomPlaybackState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track: Option<TrackRef>,
    #[serde(default)]
    pub is_playing: bool,
    #[serde(default)]
    pub anchor_pos_ms: u64,
    #[serde(default)]
    pub anchor_server_ts_ms: i64,
    #[serde(default)]
    pub seq: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub queue: Vec<TrackRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queue_index: Option<usize>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RoomTrackSuggestion {
    pub id: String,
    pub room_id: String,
    pub track: TrackRef,
    pub suggested_by: CommunityUser,
    /// "pending" | "approved" | "rejected"
    pub status: String,
    pub created_at_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RoomChatMessage {
    pub id: String,
    pub room_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<CommunityUser>,
    /// "text" | "system" | "suggestion"
    pub kind: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<RoomTrackSuggestion>,
    pub created_at_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RoomSummary {
    pub id: String,
    pub code: String,
    pub title: String,
    pub owner: CommunityUser,
    pub is_private: bool,
    pub max_members: u32,
    pub member_count: u32,
    #[serde(default)]
    pub members_preview: Vec<CommunityUser>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_track: Option<TrackRef>,
    pub created_at_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RoomDetail {
    pub summary: RoomSummary,
    #[serde(default)]
    pub members: Vec<RoomMemberInfo>,
    pub playback: RoomPlaybackState,
    #[serde(default)]
    pub messages: Vec<RoomChatMessage>,
    #[serde(default)]
    pub suggestions: Vec<RoomTrackSuggestion>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct CommunityOverviewResponse {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub me: Option<CommunityUser>,
    #[serde(default)]
    pub friends: Vec<FriendItem>,
    #[serde(default)]
    pub incoming_requests: Vec<FriendRequestItem>,
    #[serde(default)]
    pub outgoing_requests: Vec<FriendRequestItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub my_room: Option<RoomDetail>,
    #[serde(default)]
    pub public_rooms: Vec<RoomSummary>,
    #[serde(default)]
    pub listeners: ListenersLeaderboard,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CommunityUsersSearchResponse {
    #[serde(default)]
    pub users: Vec<CommunityUser>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SendFriendRequestBody {
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub user_id: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct FriendTargetBody {
    pub user_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CreateRoomRequest {
    pub title: String,
    #[serde(default = "default_room_max_members")]
    pub max_members: u32,
    #[serde(default)]
    pub is_private: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial_track: Option<TrackRef>,
    #[serde(default)]
    pub initial_is_playing: bool,
    #[serde(default)]
    pub initial_pos_ms: u64,
}

fn default_room_max_members() -> u32 {
    2
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct JoinRoomRequest {
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub room_id: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RoomResponse {
    pub room: RoomDetail,
    pub server_ts_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RoomChatSendRequest {
    pub text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RoomSuggestTrackRequest {
    pub track: TrackRef,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RoomDecideSuggestionRequest {
    pub approve: bool,
    #[serde(default)]
    pub play_immediately: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RoomHostSyncRequest {
    #[serde(default)]
    pub track: Option<TrackRef>,
    pub is_playing: bool,
    pub position_ms: u64,
    #[serde(default)]
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queue: Option<Vec<TrackRef>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queue_index: Option<usize>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CommunityPresenceHeartbeatRequest {
    #[serde(default)]
    pub current_track: Option<TrackRef>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RoomWsClientMsg {
    Ping {
        client_ts_ms: i64,
    },
    HostSync {
        #[serde(default)]
        track: Option<TrackRef>,
        is_playing: bool,
        position_ms: u64,
        #[serde(default)]
        reason: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        queue: Option<Vec<TrackRef>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        queue_index: Option<usize>,
    },
    ChatSend {
        text: String,
    },
    SuggestTrack {
        track: TrackRef,
    },
    DecideSuggestion {
        suggestion_id: String,
        approve: bool,
        #[serde(default)]
        play_immediately: bool,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RoomWsServerMsg {
    Pong {
        client_ts_ms: i64,
        server_ts_ms: i64,
    },
    RoomSnapshot {
        room: RoomDetail,
        server_ts_ms: i64,
    },
    PlaybackUpdated {
        playback: RoomPlaybackState,
        server_ts_ms: i64,
        reason: String,
    },
    MembersUpdated {
        members: Vec<RoomMemberInfo>,
        member_count: u32,
    },
    ChatMessage {
        message: RoomChatMessage,
    },
    SuggestionsUpdated {
        suggestions: Vec<RoomTrackSuggestion>,
    },
    PlayApprovedTrack {
        track: TrackRef,
        play_immediately: bool,
    },
    RoomClosed {
        room_id: String,
        reason: String,
    },
    Kicked {
        room_id: String,
        reason: String,
    },
    Error {
        detail: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credentials_roundtrip() {
        let creds = UserCredentials {
            deezer_arl: Some("arl=abc-123".to_string()),
            spotify_sp_dc: Some("sp-dc-secret".to_string()),
            youtube_cookie: Some("SID=xxx; LOGIN_INFO=yyy".to_string()),
            ..UserCredentials::default()
        };
        let encoded = creds.encode().unwrap();
        let decoded = UserCredentials::decode(&encoded).unwrap();
        assert_eq!(decoded, creds);
        // пустые credentials — тоже валидны и не требуют заголовка
        assert!(UserCredentials::default().is_empty());
        assert!(!creds.is_empty());
        // мусор — понятная ошибка
        assert!(UserCredentials::decode("@@not-base64@@").is_err());
    }

    #[test]
    fn credentials_decode_enforces_size_limit_and_rejects_crlf_injection() {
        let oversized = "A".repeat(MAX_CREDENTIALS_HEADER_LEN + 1);
        assert!(UserCredentials::decode(&oversized).is_err());

        let injected = UserCredentials {
            spotify_sp_dc: Some("abc\r\nX-Injected: 1".to_string()),
            ..UserCredentials::default()
        };
        let encoded = injected.encode().unwrap();
        assert!(UserCredentials::decode(&encoded).is_err());

        let nul_injected = UserCredentials {
            deezer_arl: Some("arl\0evil".to_string()),
            ..UserCredentials::default()
        };
        assert!(UserCredentials::decode(&nul_injected.encode().unwrap()).is_err());
    }

    #[test]
    fn collection_from_segment_plural() {
        assert_eq!(
            collection_from_segment("playlist"),
            Some(CollectionKind::Playlist)
        );
        assert_eq!(
            collection_from_segment("playlists"),
            Some(CollectionKind::Playlist)
        );
        assert_eq!(
            collection_from_segment("album"),
            Some(CollectionKind::Album)
        );
        assert_eq!(
            collection_from_segment("albums"),
            Some(CollectionKind::Album)
        );
        assert_eq!(
            collection_from_segment("artist"),
            Some(CollectionKind::Artist)
        );
        assert_eq!(
            collection_from_segment("artists"),
            Some(CollectionKind::Artist)
        );
        assert_eq!(collection_from_segment("other"), None);
    }

    #[test]
    fn kind_segments_roundtrip() {
        for kind in [
            ProviderKind::SoundCloud,
            ProviderKind::YandexMusic,
            ProviderKind::Deezer,
            ProviderKind::Spotify,
            ProviderKind::YouTubeMusic,
        ] {
            let segment = kind_segment(kind);
            assert_eq!(kind_from_segment(segment), Some(kind));
        }
        assert_eq!(kind_from_segment("nope"), None);
    }

    #[test]
    fn server_info_json_contract() {
        let raw = r#"{
            "name": "My Vessel Server",
            "version": "0.2.0",
            "api_version": "v1",
            "capabilities": {"processing": true, "user_storage": false, "playback_relay": true},
            "providers": ["youtube_music", "spotify"]
        }"#;
        let info: ServerInfo = serde_json::from_str(raw).unwrap();
        assert_eq!(info.name, "My Vessel Server");
        assert!(info.capabilities.playback_relay);
        assert_eq!(info.providers.len(), 2);
        // минимальный ответ (без capabilities/providers) валиден
        let min: ServerInfo =
            serde_json::from_str(r#"{"name":"x","version":"1","api_version":"v1"}"#).unwrap();
        assert!(!min.capabilities.processing);
        assert!(min.providers.is_empty());
    }

    #[test]
    fn related_request_target_provider_roundtrip() {
        let req = RelatedRequest {
            track: TrackRef {
                provider: ProviderKind::SoundCloud,
                id: "123".to_string(),
                title: "Test".to_string(),
                artists: vec!["Artist".to_string()],
                duration_ms: None,
                artwork_url: None,
                web_url: url::Url::parse("https://example.com/track").unwrap(),
                capability: crate::model::PlaybackCapability::Full,
                genres: Vec::new(),
                explicit: false,
                drm: false,
                isrc: None,
                origin: crate::model::TrackOrigin::Original,
                album_url: None,
                album_title: None,
            },
            limit: 20,
            target_provider: Some(ProviderKind::Spotify),
        };
        let json = serde_json::to_string(&req).unwrap();
        assert!(json.contains("\"target_provider\":\"spotify\""));
        let parsed: RelatedRequest = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.target_provider, Some(ProviderKind::Spotify));
    }
}
