use anyhow::Result;

use super::{ServerClient, urlencoding};
use crate::model::TrackRef;

impl ServerClient {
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
        self.get_user_json(
            &format!("/community/rooms/{}", urlencoding(room_id)),
            None,
            &[],
        )
        .await
    }

    pub async fn community_room_leave(&self, room_id: &str) -> Result<()> {
        self.post_user_empty::<serde_json::Value>(
            &format!("/community/rooms/{}/leave", urlencoding(room_id)),
            None,
            None,
        )
        .await
    }

    pub async fn community_room_close(&self, room_id: &str) -> Result<()> {
        self.post_user_empty::<serde_json::Value>(
            &format!("/community/rooms/{}/close", urlencoding(room_id)),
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
        self.post_user_json(
            &format!("/community/rooms/{}/sync", urlencoding(room_id)),
            None,
            req,
        )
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
        self.post_user_json(
            &format!("/community/rooms/{}/chat", urlencoding(room_id)),
            None,
            &req,
        )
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
        self.post_user_json(
            &format!("/community/rooms/{}/suggest", urlencoding(room_id)),
            None,
            &req,
        )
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
                &format!(
                    "/community/rooms/{}/suggestions/{}/decide",
                    urlencoding(room_id),
                    urlencoding(suggestion_id)
                ),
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
        self.post_user_json(
            &format!("/community/rooms/{}/kick", urlencoding(room_id)),
            None,
            &req,
        )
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
        self.post_user_json(
            &format!("/community/rooms/{}/transfer", urlencoding(room_id)),
            None,
            &req,
        )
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
