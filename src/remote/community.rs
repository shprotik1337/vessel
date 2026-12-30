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
    ) -> Result<Option<String>> {
        let req = crate::protocol::CommunityPresenceHeartbeatRequest { current_track };
        self.post_user_empty_header(
            "/community/presence/heartbeat",
            None,
            Some(&req),
            "x-vessel-entitlements-hash",
        )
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
            .post_user_json_mutating("/community/friends/request", None, req)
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
        self.post_user_empty_mutating("/community/friends/accept", None, Some(&req))
            .await
    }

    pub async fn community_friends_remove(&self, user_id: &str) -> Result<()> {
        let req = crate::protocol::FriendTargetBody {
            user_id: user_id.to_string(),
        };
        self.post_user_empty_mutating("/community/friends/remove", None, Some(&req))
            .await
    }

    pub async fn community_room_create(
        &self,
        req: &crate::protocol::CreateRoomRequest,
    ) -> Result<crate::protocol::RoomResponse> {
        self.post_user_json_mutating("/community/rooms", None, req)
            .await
    }

    pub async fn community_room_join(
        &self,
        req: &crate::protocol::JoinRoomRequest,
    ) -> Result<crate::protocol::RoomResponse> {
        self.post_user_json_mutating("/community/rooms/join", None, req)
            .await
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
        self.post_user_empty_mutating::<serde_json::Value>(
            &format!("/community/rooms/{}/leave", urlencoding(room_id)),
            None,
            None,
        )
        .await
    }

    pub async fn community_room_close(&self, room_id: &str) -> Result<()> {
        self.post_user_empty_mutating::<serde_json::Value>(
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
        self.post_user_json_mutating(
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
        self.post_user_json_mutating(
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
        tracks: &[TrackRef],
        collection_title: Option<&str>,
    ) -> Result<crate::protocol::RoomTrackSuggestion> {
        let req = crate::protocol::RoomSuggestTrackRequest {
            track: track.clone(),
            tracks: tracks.to_vec(),
            collection_title: collection_title
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
        };
        self.post_user_json_mutating(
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
            .post_user_json_mutating(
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
        self.post_user_json_mutating(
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
        self.post_user_json_mutating(
            &format!("/community/rooms/{}/transfer", urlencoding(room_id)),
            None,
            &req,
        )
        .await
    }

    pub async fn community_room_set_role(
        &self,
        room_id: &str,
        user_id: &str,
        role: &str,
    ) -> Result<crate::protocol::RoomResponse> {
        let req = crate::protocol::RoomSetMemberRoleRequest {
            user_id: user_id.to_string(),
            role: role.to_string(),
        };
        self.post_user_json_mutating(
            &format!("/community/rooms/{}/role", urlencoding(room_id)),
            None,
            &req,
        )
        .await
    }

    pub async fn community_room_update_settings(
        &self,
        room_id: &str,
        req: &crate::protocol::RoomUpdateSettingsRequest,
    ) -> Result<crate::protocol::RoomResponse> {
        self.post_user_json_mutating(
            &format!("/community/rooms/{}/settings", urlencoding(room_id)),
            None,
            req,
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

    // --- Workshop (Мастерская) ---

    pub async fn workshop_list(
        &self,
        kind: Option<&str>,
        sort: Option<&str>,
        q: Option<&str>,
        installed: bool,
        limit: Option<usize>,
        offset: Option<usize>,
    ) -> Result<crate::protocol::WorkshopListResponse> {
        let mut query = Vec::new();
        if let Some(k) = kind.map(str::trim).filter(|s| !s.is_empty()) {
            query.push(("kind", k.to_string()));
        }
        if let Some(s) = sort.map(str::trim).filter(|s| !s.is_empty()) {
            query.push(("sort", s.to_string()));
        }
        if let Some(search) = q.map(str::trim).filter(|s| !s.is_empty()) {
            query.push(("q", search.to_string()));
        }
        if installed {
            query.push(("installed", "true".to_string()));
        }
        if let Some(lim) = limit {
            query.push(("limit", lim.to_string()));
        }
        if let Some(off) = offset {
            query.push(("offset", off.to_string()));
        }
        self.get_user_json("/workshop/items", None, &query).await
    }

    pub async fn workshop_publish(
        &self,
        req: &crate::protocol::WorkshopPublishRequest,
    ) -> Result<crate::protocol::WorkshopItem> {
        self.post_user_json_mutating_with_timeout(
            "/workshop/items",
            None,
            req,
            std::time::Duration::from_secs(30),
        )
        .await
    }

    pub async fn workshop_install(
        &self,
        item_id: &str,
    ) -> Result<crate::protocol::WorkshopInstallResponse> {
        let empty = serde_json::json!({});
        self.post_user_json_mutating(
            &format!("/workshop/items/{}/install", urlencoding(item_id)),
            None,
            &empty,
        )
        .await
    }

    pub async fn workshop_uninstall(
        &self,
        item_id: &str,
    ) -> Result<crate::protocol::WorkshopInstallResponse> {
        self.delete_user_json_mutating(
            &format!("/workshop/items/{}/install", urlencoding(item_id)),
            None,
        )
        .await
    }

    pub async fn workshop_delete(&self, item_id: &str) -> Result<()> {
        self.delete_user_empty_mutating(&format!("/workshop/items/{}", urlencoding(item_id)), None)
            .await
    }

    pub async fn workshop_report(&self, item_id: &str, reason: &str) -> Result<()> {
        let req = crate::protocol::WorkshopReportRequest {
            reason: reason.to_string(),
        };
        self.post_user_empty_mutating(
            &format!("/workshop/items/{}/report", urlencoding(item_id)),
            None,
            Some(&req),
        )
        .await
    }

    pub async fn workshop_download_media(&self, media_id: &str) -> Result<Vec<u8>> {
        let (hash, ext) = media_id
            .split_once('.')
            .ok_or_else(|| anyhow::anyhow!("некорректный идентификатор медиа"))?;
        if hash.len() != 64
            || !hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
            || !matches!(ext, "webp" | "jpg" | "png")
        {
            anyhow::bail!("некорректный идентификатор медиа");
        }
        self.get_user_bytes_capped(
            &format!("/workshop/media/{media_id}"),
            None,
            2 * 1024 * 1024,
        )
        .await
    }
}
