use serde::{Deserialize, Serialize};

use super::{AccountEntitlements, ProfileLink, ProfileShowcaseItem, ProfileStyle, UserStatsResponse};
use crate::model::TrackRef;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct CommunityUser {
    pub id: String,
    pub username: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub avatar_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub status: Option<String>,
    #[serde(default)]
    pub online: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub current_track: Option<TrackRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub current_room_id: Option<String>,
    /// Активный косметический бейдж подписки (`"plus"`, `"elisey_pro"`, `"pro"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub plan_badge: Option<String>,
    /// Компактный стиль ника пользователя для отображения в Слушателях, Друзьях и Комнатах.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub nick_color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub name_font: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub name_effect: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct FriendItem {
    pub user: CommunityUser,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub since_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct FriendRequestItem {
    pub user: CommunityUser,
    /// "incoming" | "outgoing"
    pub direction: String,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub created_at_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct ListenerEntry {
    pub rank: usize,
    pub user: CommunityUser,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub play_count: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub total_played_ms: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct ListenersLeaderboard {
    #[serde(default)]
    pub all_time: Vec<ListenerEntry>,
    #[serde(default)]
    pub monthly: Vec<ListenerEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub my_all_time: Option<ListenerEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub my_monthly: Option<ListenerEntry>,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct CommunityUserProfileResponse {
    pub user: CommunityUser,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub created_at_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub bio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub banner_url: Option<String>,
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
    /// "self" | "friends" | "incoming" | "outgoing" | "none"
    pub friendship_status: String,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub friends_count: u64,
    #[serde(default = "default_true")]
    pub friends_count_visible: bool,
    #[serde(default = "default_true")]
    pub stats_visible: bool,
    #[serde(default = "default_true")]
    pub can_send_friend_request: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub all_time_rank: Option<usize>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub all_time_plays: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub all_time_played_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub monthly_rank: Option<usize>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub monthly_plays: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub monthly_played_ms: u64,
    pub stats: UserStatsResponse,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RoomUserActionRequest {
    pub user_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RoomSetMemberRoleRequest {
    pub user_id: String,
    /// "co_host" | "guest"
    pub role: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct RoomUpdateSettingsRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_members: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_private: Option<bool>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct RoomMemberInfo {
    pub user: CommunityUser,
    /// "host" | "co_host" | "guest"
    pub role: String,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub joined_at_ms: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct RoomPlaybackState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub track: Option<TrackRef>,
    #[serde(default)]
    pub is_playing: bool,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub anchor_pos_ms: u64,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub anchor_server_ts_ms: i64,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub seq: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub queue: Vec<TrackRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub queue_index: Option<usize>,
    /// ID участника (`host` или `co_host`), который последним обновил воспроизведение/очередь.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub controller_user_id: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct RoomTrackSuggestion {
    pub id: String,
    pub room_id: String,
    pub track: TrackRef,
    /// Для предложения альбома/плейлиста: список треков (если пуст — обычный одиночный трек `track`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<TrackRef>,
    /// Название предложенного альбома/плейлиста.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub collection_title: Option<String>,
    pub suggested_by: CommunityUser,
    /// "pending" | "approved" | "rejected"
    pub status: String,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub created_at_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct RoomChatMessage {
    pub id: String,
    pub room_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub user: Option<CommunityUser>,
    /// "text" | "system" | "suggestion"
    pub kind: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub suggestion: Option<RoomTrackSuggestion>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub created_at_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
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
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub current_track: Option<TrackRef>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub created_at_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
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
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct CommunityOverviewResponse {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub me: Option<CommunityUser>,
    #[serde(default)]
    pub friends: Vec<FriendItem>,
    #[serde(default)]
    pub incoming_requests: Vec<FriendRequestItem>,
    #[serde(default)]
    pub outgoing_requests: Vec<FriendRequestItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub my_room: Option<RoomDetail>,
    #[serde(default)]
    pub public_rooms: Vec<RoomSummary>,
    #[serde(default)]
    pub listeners: ListenersLeaderboard,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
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
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct RoomResponse {
    pub room: RoomDetail,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub server_ts_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RoomChatSendRequest {
    pub text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RoomSuggestTrackRequest {
    pub track: TrackRef,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<TrackRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collection_title: Option<String>,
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
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tracks: Vec<TrackRef>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        collection_title: Option<String>,
    },
    DecideSuggestion {
        suggestion_id: String,
        approve: bool,
        #[serde(default)]
        play_immediately: bool,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RoomWsServerMsg {
    Pong {
        #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
        client_ts_ms: i64,
        #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
        server_ts_ms: i64,
    },
    RoomSnapshot {
        room: RoomDetail,
        #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
        server_ts_ms: i64,
    },
    PlaybackUpdated {
        playback: RoomPlaybackState,
        #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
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
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tracks: Vec<TrackRef>,
        play_immediately: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
        approved_by_user_id: Option<String>,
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
    #[serde(other)]
    Unknown,
}

/// Типизированное серверное сообщение потока `/api/v1/community/ws`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CommunityWsServerMsg {
    CommunityUpdated {
        kind: String,
    },
    EntitlementsUpdated {
        entitlements: AccountEntitlements,
    },
    #[serde(other)]
    Unknown,
}

