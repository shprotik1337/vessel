//! Канонические IPC DTO между Tauri (`src-tauri`) / `vessel-core` и фронтендом React (`apps/vessel-gui/src`).
//!
//! Вынесены в `vessel-protocol`, чтобы 100% IPC-контрактов генерировались детерминированно
//! через `ts-rs` в `apps/vessel-gui/src/api/generated/contracts.ts` без ручных дубликатов.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    model::{Playlist, ProviderKind, RepeatMode, TrackRef},
    protocol::{ArtistProfile, CollectionItem, RoomDetail, UserInfo},
};

pub const USER_PROFILE_FORMAT_VERSION: u32 = 1;

fn now_unix_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis().min(i64::MAX as u128) as i64)
        .unwrap_or(0)
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum PlaybackStatus {
    Playing,
    #[default]
    Paused,
    Buffering,
    Stopped,
    /// Трек не смог включиться (матч не найден / источник недоступен).
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct PlayerState {
    pub status: PlaybackStatus,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub position_ms: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub buffered_ms: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub duration_ms: u64,
    pub volume_percent: u8,
    pub shuffle: bool,
    pub repeat: RepeatMode,
}

impl Default for PlayerState {
    fn default() -> Self {
        Self {
            status: PlaybackStatus::Stopped,
            position_ms: 0,
            buffered_ms: 0,
            duration_ms: 0,
            volume_percent: 75,
            shuffle: false,
            repeat: RepeatMode::Off,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct HistoryEntry {
    pub track: TrackRef,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub played_at_ms: i64,
    pub completed: bool,
    pub skipped: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AccountState {
    #[default]
    #[serde(alias = "guest")]
    SignedOut,
    Restoring,
    Authenticated {
        username: String,
        user_id: String,
    },
}

impl AccountState {
    pub fn is_authenticated(&self) -> bool {
        matches!(self, AccountState::Authenticated { .. })
    }

    pub fn username(&self) -> Option<&str> {
        match self {
            AccountState::Authenticated { username, .. } => Some(username),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct UserProfile {
    #[cfg_attr(feature = "ts-bindings", ts(type = "string"))]
    pub id: Uuid,
    pub display_name: String,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub created_at_ms: i64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub updated_at_ms: i64,
    pub format_version: u32,
}

impl UserProfile {
    pub fn new(display_name: impl Into<String>) -> Self {
        let now = now_unix_ms();
        Self {
            id: Uuid::new_v4(),
            display_name: display_name.into(),
            created_at_ms: now,
            updated_at_ms: now,
            format_version: USER_PROFILE_FORMAT_VERSION,
        }
    }

    pub fn touch(&mut self) {
        self.updated_at_ms = now_unix_ms();
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum DiscordStatusFormat {
    Artist,
    Title,
    ArtistTitle,
    TitleArtist,
    #[default]
    #[serde(alias = "custom")]
    App,
}

#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(default)]
pub struct DiscordRpcSettings {
    pub status_format: DiscordStatusFormat,
    pub show_time: bool,
    pub show_artwork: bool,
    pub custom_artwork_url: String,
    pub show_small_icon: bool,
    pub show_paused: bool,
    pub show_room: bool,
    pub show_download_button: bool,
}

impl Default for DiscordRpcSettings {
    fn default() -> Self {
        Self {
            status_format: DiscordStatusFormat::App,
            show_time: true,
            show_artwork: true,
            custom_artwork_url: String::new(),
            show_small_icon: true,
            show_paused: true,
            show_room: true,
            show_download_button: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct ImageProxyConfig {
    pub server_url: String,
    pub routed_providers: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct ProviderStatus {
    pub kind: String,
    pub label: String,
    pub connected: bool,
    pub has_credentials: bool,
    pub enabled: bool,
    pub guest: bool,
    pub origin: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct FullState {
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub seq: u64,
    pub player: PlayerState,
    pub queue: Vec<TrackRef>,
    pub queue_index: Option<usize>,
    pub now_playing: Option<TrackRef>,
    pub library: Vec<TrackRef>,
    pub playlists: Vec<Playlist>,
    pub history: Vec<HistoryEntry>,
    pub providers: Vec<ProviderStatus>,
    pub volume_percent: u8,
    pub soundcloud_enabled: bool,
    pub yandex_enabled: bool,
    pub deezer_enabled: bool,
    pub spotify_enabled: bool,
    pub youtube_music_enabled: bool,
    pub vk_music_enabled: bool,
    pub status_message: String,
    pub user_profile: Option<UserProfile>,
    pub account_state: AccountState,
    pub server_offline: bool,
    pub needs_user_selection: bool,
    pub language: String,
    pub wave_source: String,
    pub image_proxy: Option<ImageProxyConfig>,
    pub discord_rpc: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct StatePlaybackSlice {
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub seq: u64,
    pub player: PlayerState,
    pub now_playing: Option<TrackRef>,
    pub volume_percent: u8,
    pub status_message: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct StateQueueSlice {
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub seq: u64,
    pub queue: Vec<TrackRef>,
    pub queue_index: Option<usize>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct StateLibrarySlice {
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub seq: u64,
    pub library: Vec<TrackRef>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct StateHistorySlice {
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub seq: u64,
    pub history: Vec<HistoryEntry>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct StatePlaylistsSlice {
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub seq: u64,
    pub playlists: Vec<Playlist>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct StateSessionSlice {
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub seq: u64,
    pub providers: Vec<ProviderStatus>,
    pub soundcloud_enabled: bool,
    pub yandex_enabled: bool,
    pub deezer_enabled: bool,
    pub spotify_enabled: bool,
    pub youtube_music_enabled: bool,
    pub vk_music_enabled: bool,
    pub user_profile: Option<UserProfile>,
    pub account_state: AccountState,
    pub server_offline: bool,
    pub needs_user_selection: bool,
    pub language: String,
    pub wave_source: String,
    pub image_proxy: Option<ImageProxyConfig>,
    pub discord_rpc: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct SearchOutcome {
    pub tracks: Vec<TrackRef>,
    pub failures: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct ProgressPayload {
    pub status: PlaybackStatus,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub position_ms: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub buffered_ms: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub duration_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct AuthResult {
    pub user: UserInfo,
    pub has_local_data: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct CloudSyncResult {
    pub tracks_count: usize,
    pub playlists_count: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct StorageStats {
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub tracks_bytes: u64,
    pub tracks_count: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub covers_bytes: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub lyrics_bytes: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub total_bytes: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct TrackTime {
    pub key: String,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub timestamp_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct LikesImportProgressPayload {
    pub provider: String,
    pub target: String,
    pub loaded: usize,
    pub synced: usize,
    pub done: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct CacheProgressPayload {
    pub completed: usize,
    pub total: usize,
    pub title: String,
    pub downloaded: usize,
    pub skipped: usize,
    pub failed: usize,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct DownloadBatchResult {
    pub downloaded: usize,
    pub skipped: usize,
    pub failed: usize,
    pub total: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct RoomCurrentState {
    pub room: Option<RoomDetail>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub clock_offset_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct SavedCustomFileInfo {
    pub url: String,
    pub name: String,
    pub kind: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct UpdateProgressPayload {
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub downloaded: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number | null"))]
    pub total: Option<u64>,
    pub percent: Option<f32>,
    pub stage: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct VerifiedUpdateInfo {
    pub has_update: bool,
    pub current_version: String,
    pub latest_version: String,
    pub release_name: String,
    pub release_notes: String,
    pub release_url: String,
    pub published_at: String,
    pub download_url: String,
    pub installer_name: String,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub installer_size: u64,
    pub signature_verified: bool,
    pub installer_sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct EqualizerBandDto {
    pub frequency: f32,
    pub gain_db: f32,
    pub q: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct GlobalHotkey {
    pub id: String,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub code: String,
    pub repeat: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct ResolvedArtistTarget {
    pub provider: ProviderKind,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct ResolvedArtistProfile {
    pub profile: ArtistProfile,
    pub target: Option<ResolvedArtistTarget>,
    pub fallback_tracks: Option<Vec<TrackRef>>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MixItem {
    pub id: usize,
    pub pill_color: String,
    pub pill_text_color: String,
    pub title: String,
    pub artist: String,
    pub related_artists: Vec<String>,
    pub cover_url: Option<String>,
    pub tracks: Vec<TrackRef>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct ExploreContent {
    pub artists: Vec<CollectionItem>,
    pub albums: Vec<CollectionItem>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct QueueContext {
    pub current_track: Option<TrackRef>,
    pub recent_played: Vec<TrackRef>,
    pub remaining_queue: Vec<TrackRef>,
    pub session_played_keys: HashSet<String>,
    pub feedback_skips: HashSet<String>,
    pub feedback_likes: HashSet<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct SmartShuffleResult {
    pub interleaved_queue: Vec<TrackRef>,
    pub injected_track_keys: HashSet<String>,
}
