use serde::{Deserialize, Serialize};

use super::CollectionItem;
use crate::model::{ProviderKind, TrackRef};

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
    pub artists: Vec<CollectionItem>,
    #[serde(default)]
    pub albums: Vec<CollectionItem>,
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

