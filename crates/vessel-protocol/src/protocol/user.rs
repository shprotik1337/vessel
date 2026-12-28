use serde::{Deserialize, Serialize};

use crate::model::TrackRef;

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

pub const USER_LIBRARY_IMPORT_CHUNK_MAX: usize = 300;
pub const USER_PLAYLIST_APPEND_CHUNK_MAX: usize = 300;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct ToggleLikeRequest {
    pub track: TrackRef,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct ToggleLikeResponse {
    pub liked: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct ImportLibraryRequest {
    pub tracks: Vec<TrackRef>,
    /// Базовая метка времени (ms) для сохранения порядка треков внутри чанка
    /// (`liked_at_ms = base_liked_at_ms - index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_liked_at_ms: Option<i64>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct ImportLibraryResponse {
    pub added: usize,
    pub skipped_duplicates: usize,
    pub skipped_limit: usize,
    pub total_count: usize,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct SavePlaylistRequest {
    pub playlist: crate::model::Playlist,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct AppendPlaylistTracksRequest {
    pub playlist_id: uuid::Uuid,
    pub start_position: usize,
    pub tracks: Vec<TrackRef>,
    #[serde(default)]
    pub is_final: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at_ms: Option<i64>,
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
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct SyncedUserSettings {
    #[serde(default = "default_settings_schema_version")]
    pub schema_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub theme: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional, type = "unknown"))]
    pub customization: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional, type = "unknown"))]
    pub user_presets: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub font: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub recommendation_providers: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub include_playlists_in_recommendations: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub excluded_recommendation_playlist_ids: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub auto_similar: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub audio_agc: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub autoplay_last: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub crossfade_enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub crossfade_sec: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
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
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct UserSettingsResponse {
    pub settings: Option<SyncedUserSettings>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub version: i64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct SaveUserSettingsRequest {
    pub settings: SyncedUserSettings,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub expected_version: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct SaveUserSettingsResponse {
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub version: i64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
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
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct GeniusArtistResponse {
    pub name: String,
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub header_image_url: Option<String>,
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub avatar_url: Option<String>,
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub biography: Option<String>,
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable, type = "Record<string, unknown> | unknown[] | null"))]
    pub biography_dom: Option<serde_json::Value>,
    pub social_links: Vec<GeniusSocialLink>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct GeniusSocialLink {
    pub name: String,
    pub url: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct BugReportRequest {
    pub platform: String,
    pub app_version: String,
    pub summary: String,
    #[serde(default)]
    pub details: String,
    #[serde(default)]
    pub log_tail: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct BugReportResponse {
    pub report_id: String,
    pub accepted: bool,
}

