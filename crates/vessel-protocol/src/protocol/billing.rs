use serde::{Deserialize, Serialize};

/// Роль пользователя на сервере.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum UserRole {
    #[default]
    User,
    Moderator,
    Admin,
    #[serde(other)]
    Unknown,
}

impl UserRole {
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Moderator => "moderator",
            Self::Admin => "admin",
            Self::Unknown => "unknown",
        }
    }

    pub fn from_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "user" => Some(Self::User),
            "moderator" => Some(Self::Moderator),
            "admin" => Some(Self::Admin),
            _ => None,
        }
    }

    pub const fn is_admin(&self) -> bool {
        matches!(self, Self::Admin)
    }
}

/// Статус подписки пользователя.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum SubscriptionStatus {
    #[default]
    Active,
    Trialing,
    PastDue,
    Canceled,
    Expired,
    Revoked,
    #[serde(other)]
    Unknown,
}

impl SubscriptionStatus {
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Trialing => "trialing",
            Self::PastDue => "past_due",
            Self::Canceled => "canceled",
            Self::Expired => "expired",
            Self::Revoked => "revoked",
            Self::Unknown => "unknown",
        }
    }

    pub fn from_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "active" => Some(Self::Active),
            "trialing" => Some(Self::Trialing),
            "past_due" => Some(Self::PastDue),
            "canceled" => Some(Self::Canceled),
            "expired" => Some(Self::Expired),
            "revoked" => Some(Self::Revoked),
            _ => None,
        }
    }

    pub const fn grants_access(&self) -> bool {
        matches!(self, Self::Active | Self::Trialing)
    }
}

/// Расширяемый набор косметических привилегий тарифа.
/// Новые флаги можно добавлять в `extra` или поля с `#[serde(default)]` без поломки старых клиентов.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(default)]
pub struct CosmeticEntitlements {
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub badge: Option<String>,
    /// Подсветка бейджа подписки (доступна в Vessel+ и Елисей Pro).
    pub badge_glow: bool,
    /// Подсветка никнейма в профиле и комнатах.
    pub nick_glow: bool,
    pub custom_profile_theme: bool,
    pub animated_avatar: bool,
    pub animated_banner: bool,
    pub custom_status_emoji: bool,
    /// Отправка треков на оценку куратору @smokedope (Елисей Pro, скоро).
    pub smokedope_track_review: bool,
    /// Фановые перки поддержки автора (Елисей Pro).
    pub fun_perks: bool,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(type = "Record<string, unknown> | undefined"))]
    pub extra: std::collections::BTreeMap<String, serde_json::Value>,
}

const fn default_max_room_members() -> u32 {
    5
}

const fn default_max_saved_presets() -> u32 {
    2
}

const fn default_max_liked_tracks() -> u32 {
    5_000
}

const fn default_max_playlists() -> u32 {
    50
}

const fn default_max_playlist_tracks() -> u32 {
    5_000
}

const fn default_max_usernames() -> u32 {
    1
}

const fn default_max_showcase_items() -> u32 {
    3
}

/// Декларативные возможности тарифного плана.
/// Музыка, качество звука, 11-полосный EQ, «Моя волна» и локальный кэш всегда бесплатны.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(default)]
pub struct PlanFeatures {
    /// Включена ли жёсткая проверка лимитов (false до запуска платёжного шлюза).
    pub paywall_enforced: bool,
    #[serde(default = "default_max_room_members")]
    pub max_room_members: u32,
    #[serde(default = "default_max_saved_presets")]
    pub max_saved_presets: u32,
    #[serde(default = "default_max_liked_tracks")]
    pub max_liked_tracks: u32,
    #[serde(default = "default_max_playlists")]
    pub max_playlists: u32,
    #[serde(default = "default_max_playlist_tracks")]
    pub max_playlist_tracks: u32,
    #[serde(default = "default_max_usernames")]
    pub max_usernames: u32,
    #[serde(default = "default_max_showcase_items")]
    pub max_showcase_items: u32,
    pub profile_links_limit: u32,
    pub custom_discord_rpc: bool,
    pub premium_themes: bool,
    pub cosmetics: CosmeticEntitlements,
}

impl Default for PlanFeatures {
    fn default() -> Self {
        Self {
            paywall_enforced: false,
            max_room_members: default_max_room_members(),
            max_saved_presets: default_max_saved_presets(),
            max_liked_tracks: default_max_liked_tracks(),
            max_playlists: default_max_playlists(),
            max_playlist_tracks: default_max_playlist_tracks(),
            max_usernames: default_max_usernames(),
            max_showcase_items: default_max_showcase_items(),
            profile_links_limit: 0,
            custom_discord_rpc: false,
            premium_themes: false,
            cosmetics: CosmeticEntitlements::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct PlanInfo {
    pub code: String,
    pub name: String,
    pub active: bool,
    pub sort_order: i32,
    pub features: PlanFeatures,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct PlansListResponse {
    pub plans: Vec<PlanInfo>,
}

/// Итоговые права пользователя на текущий момент (возвращаются в `/api/v1/account/entitlements`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct AccountEntitlements {
    pub user_id: String,
    pub role: UserRole,
    pub plan_code: String,
    pub plan_name: String,
    pub status: SubscriptionStatus,
    pub is_paid: bool,
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub provider: Option<String>,
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable, type = "number | null"))]
    pub current_period_end_ms: Option<i64>,
    pub features: PlanFeatures,
}

impl AccountEntitlements {
    pub fn max_room_members(&self) -> u32 {
        self.features.max_room_members.max(2)
    }

    /// Фактический потолок участников комнаты: пока `paywall_enforced == false`,
    /// бесплатные пользователи сохраняют прежний лимит (5 участников).
    pub fn effective_max_room_members(&self) -> u32 {
        if self.features.paywall_enforced {
            self.max_room_members()
        } else {
            self.features.max_room_members.max(5)
        }
    }

    pub fn effective_max_showcase_items(&self) -> usize {
        if self.features.paywall_enforced {
            (self.features.max_showcase_items as usize).clamp(3, 10)
        } else {
            10
        }
    }

    pub fn effective_max_favorite_artists(&self) -> usize {
        if self.features.paywall_enforced {
            if self.is_paid { 5 } else { 2 }
        } else {
            5
        }
    }

    pub fn has_cosmetic_flag(&self, key: &str) -> bool {
        match key {
            "badge_glow" => self.features.cosmetics.badge_glow,
            "nick_glow" => self.features.cosmetics.nick_glow,
            "custom_profile_theme" => self.features.cosmetics.custom_profile_theme,
            "animated_avatar" => self.features.cosmetics.animated_avatar,
            "animated_banner" => self.features.cosmetics.animated_banner,
            "custom_status_emoji" => self.features.cosmetics.custom_status_emoji,
            "smokedope_track_review" => self.features.cosmetics.smokedope_track_review,
            "fun_perks" => self.features.cosmetics.fun_perks,
            "badge" => self.features.cosmetics.badge.as_deref().is_some_and(|s| !s.is_empty()),
            other => self
                .features
                .cosmetics
                .extra
                .get(other)
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AdminGrantSubscriptionRequest {
    pub user_id: String,
    pub plan_code: String,
    #[serde(default)]
    pub status: Option<SubscriptionStatus>,
    #[serde(default)]
    pub current_period_end_ms: Option<i64>,
    #[serde(default)]
    pub event_id: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AdminGrantSubscriptionResponse {
    pub entitlements: AccountEntitlements,
    pub duplicate: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AdminSetRoleRequest {
    pub role: UserRole,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AdminSetRoleResponse {
    pub user_id: String,
    pub role: UserRole,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AuditLogEntry {
    pub id: String,
    pub actor_id: String,
    pub actor_role: String,
    pub action: String,
    pub target_id: Option<String>,
    pub meta_json: String,
    pub created_at_ms: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AdminAuditLogResponse {
    pub entries: Vec<AuditLogEntry>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct BillingStatusResponse {
    pub platega_enabled: bool,
    pub methods: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct BillingCheckoutRequest {
    pub plan_code: String,
    pub period: String,
    pub payment_method: String,
    pub email: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub gift_username: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct BillingCheckoutResponse {
    pub order_id: String,
    pub payment_url: String,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub amount_rub: i64,
    pub status: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct BillingOrderStatusResponse {
    pub order_id: String,
    pub status: String,
    pub plan_code: String,
    pub period_code: String,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub amount_rub: i64,
    pub is_gift: bool,
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable, type = "number | null"))]
    pub confirmed_at_ms: Option<i64>,
}

