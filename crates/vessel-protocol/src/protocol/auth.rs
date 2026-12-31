use serde::{Deserialize, Serialize};

use super::redacted_opt;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct CaptchaItem {
    pub id: usize,
    #[serde(default)]
    pub symbol: String, // пустая строка при серверном SVG-рендеринге (ответ не раскрывается в JSON)
    pub x: f32,         // процент 10..90
    pub y: f32,         // процент 15..85
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct CaptchaChallenge {
    pub id: String,
    #[serde(default)]
    pub targets: Vec<String>, // пусто при серверном SVG-рендеринге (порядок виден только на изображении)
    pub items: Vec<CaptchaItem>, // 6 координат кликабельных областей без текстовых ответов
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub expires_in_secs: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub prompt_svg: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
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
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct RegisterRequest {
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub captcha_id: String,
    #[serde(default)]
    pub captcha_clicks: Vec<usize>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub installation_id: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub device_label: Option<String>,
    /// Клиенты v1.8.0+ передают `Some("v2")` для получения пары `access_token` + `refresh_token`.
    /// Старые клиенты поле не шлют и получают обратно-совместимую 30-дневную сессию.
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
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
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub captcha_id: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub captcha_clicks: Option<Vec<usize>>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub installation_id: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub device_label: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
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

fn default_profile_banner_pos() -> f32 {
    50.0
}

fn default_profile_banner_zoom() -> f32 {
    1.0
}

fn default_profile_background_mode() -> String {
    "banner".to_string()
}

fn default_profile_layout() -> String {
    "classic".to_string()
}

fn default_profile_name_font() -> String {
    "default".to_string()
}

fn default_profile_name_effect() -> String {
    "none".to_string()
}

fn default_profile_background_blur() -> f32 {
    4.0
}

fn default_profile_background_dim() -> f32 {
    45.0
}

fn default_profile_banner_blur() -> f32 {
    0.0
}

fn default_profile_banner_dim() -> f32 {
    15.0
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct ProfileStyle {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub accent_color: Option<String>,
    #[serde(default = "default_profile_banner_pos")]
    pub banner_pos_x: f32,
    #[serde(default = "default_profile_banner_pos")]
    pub banner_pos_y: f32,
    #[serde(default = "default_profile_banner_zoom")]
    pub banner_zoom: f32,
    #[serde(default = "default_profile_banner_blur")]
    pub banner_blur: f32,
    #[serde(default = "default_profile_banner_dim")]
    pub banner_dim: f32,
    #[serde(default = "default_profile_background_mode")]
    pub background_mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub background_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub background_color: Option<String>,
    #[serde(default = "default_profile_background_blur")]
    pub background_blur: f32,
    #[serde(default = "default_profile_background_dim")]
    pub background_dim: f32,
    #[serde(default = "default_profile_layout")]
    pub layout: String,
    #[serde(default = "default_profile_name_font")]
    pub name_font: String,
    #[serde(default = "default_profile_name_effect")]
    pub name_effect: String,
}

impl Default for ProfileStyle {
    fn default() -> Self {
        Self {
            accent_color: None,
            banner_pos_x: default_profile_banner_pos(),
            banner_pos_y: default_profile_banner_pos(),
            banner_zoom: default_profile_banner_zoom(),
            banner_blur: default_profile_banner_blur(),
            banner_dim: default_profile_banner_dim(),
            background_mode: default_profile_background_mode(),
            background_url: None,
            background_color: None,
            background_blur: default_profile_background_blur(),
            background_dim: default_profile_background_dim(),
            layout: default_profile_layout(),
            name_font: default_profile_name_font(),
            name_effect: default_profile_name_effect(),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct ProfileLink {
    pub kind: String,
    pub label: String,
    pub url: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct ProfileShowcaseItem {
    pub kind: String,
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub provider: Option<String>,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub subtitle: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub artwork_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub web_url: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct ProfileMediaUploadResponse {
    pub url: String,
    pub media_id: String,
    pub mime: String,
    pub animated: bool,
}

fn default_privacy_everyone() -> String {
    "everyone".to_string()
}

/// Настройки приватности аккаунта и профиля.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct ProfilePrivacySettings {
    /// "everyone" | "friends" | "nobody"
    #[serde(default = "default_privacy_everyone")]
    pub online_status: String,
    /// Статус и текущий трек: "everyone" | "friends" | "nobody"
    #[serde(default = "default_privacy_everyone")]
    pub activity: String,
    /// Количество друзей: "everyone" | "friends" | "nobody"
    #[serde(default = "default_privacy_everyone")]
    pub friends_count: String,
    /// Статистика прослушиваний профиля: "everyone" | "friends" | "nobody"
    #[serde(default = "default_privacy_everyone")]
    pub profile_stats: String,
    /// Дата регистрации / стаж: "everyone" | "friends" | "nobody"
    #[serde(default = "default_privacy_everyone")]
    pub activity_dates: String,
    /// Кто может отправлять заявки в друзья: "everyone" | "friends_of_friends" | "nobody"
    #[serde(default = "default_privacy_everyone")]
    pub friend_requests: String,
    /// Музыкальная витрина и любимые артисты: "everyone" | "friends" | "nobody"
    #[serde(default = "default_privacy_everyone")]
    pub showcase: String,
}

impl Default for ProfilePrivacySettings {
    fn default() -> Self {
        Self {
            online_status: default_privacy_everyone(),
            activity: default_privacy_everyone(),
            friends_count: default_privacy_everyone(),
            profile_stats: default_privacy_everyone(),
            activity_dates: default_privacy_everyone(),
            friend_requests: default_privacy_everyone(),
            showcase: default_privacy_everyone(),
        }
    }
}

impl ProfilePrivacySettings {
    fn norm_audience(raw: &str) -> String {
        match raw.trim().to_ascii_lowercase().as_str() {
            "everyone" | "friends" | "nobody" => raw.trim().to_ascii_lowercase(),
            _ => "everyone".to_string(),
        }
    }

    fn norm_friend_requests(raw: &str) -> String {
        match raw.trim().to_ascii_lowercase().as_str() {
            "everyone" | "friends_of_friends" | "nobody" => raw.trim().to_ascii_lowercase(),
            _ => "everyone".to_string(),
        }
    }

    pub fn normalized(&self) -> Self {
        Self {
            online_status: Self::norm_audience(&self.online_status),
            activity: Self::norm_audience(&self.activity),
            friends_count: Self::norm_audience(&self.friends_count),
            profile_stats: Self::norm_audience(&self.profile_stats),
            activity_dates: Self::norm_audience(&self.activity_dates),
            friend_requests: Self::norm_friend_requests(&self.friend_requests),
            showcase: Self::norm_audience(&self.showcase),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct UserInfo {
    pub id: String,
    pub username: String,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub created_at_ms: i64,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub display_name: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub avatar_url: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub banner_url: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub status: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub bio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub profile_style: Option<ProfileStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub profile_links: Option<Vec<ProfileLink>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub profile_showcase: Option<Vec<ProfileShowcaseItem>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub favorite_artists: Option<Vec<ProfileShowcaseItem>>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct UpdateProfileRequest {
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub display_name: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub avatar_url: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub banner_url: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub status: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub bio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub profile_style: Option<ProfileStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub profile_links: Option<Vec<ProfileLink>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub profile_showcase: Option<Vec<ProfileShowcaseItem>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub favorite_artists: Option<Vec<ProfileShowcaseItem>>,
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
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct ActiveSessionInfo {
    pub id: String,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub device_id: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub device_label: Option<String>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub created_at_ms: i64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub last_active_at_ms: i64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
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

