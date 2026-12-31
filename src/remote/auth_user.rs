use anyhow::Result;

use super::{
    MAX_AUTH_JSON_BYTES, REQUEST_TIMEOUT, ServerClient, VaultTransportError,
    map_remote_err_to_vault, urlencoding,
};
use crate::protocol::{
        ActiveSessionsResponse, AuthResponse, CaptchaChallenge, DeletePlaylistRequest, LoginRequest,
        MigrateDataRequest, RegisterRequest, SavePlaylistRequest, SessionResponse,
        ToggleLikeRequest, ToggleLikeResponse, UpdateProfileRequest, UserInfo,
        UserLibraryResponse, UserPlaylistsResponse,
};

impl ServerClient {
    // -----------------------------------------------------------------------
    // Auth & Captcha
    // -----------------------------------------------------------------------

    pub async fn auth_captcha(&self) -> Result<CaptchaChallenge> {
        self.ensure_secure_transport()?;
        self.get_json("/auth/captcha", &[]).await
    }

    pub async fn auth_register(&self, req: &RegisterRequest) -> Result<AuthResponse> {
        self.ensure_secure_transport()?;
        self.post_json_mutating("/auth/register", req).await
    }

    pub async fn auth_login(&self, req: &LoginRequest) -> Result<AuthResponse> {
        self.ensure_secure_transport()?;
        self.post_json_mutating("/auth/login", req).await
    }

    pub async fn auth_session(&self, token: &str) -> Result<SessionResponse> {
        self.ensure_secure_transport()?;
        self.get_user_json("/auth/session", Some(token), &[]).await
    }

    pub async fn auth_sessions(&self, token: &str) -> Result<ActiveSessionsResponse> {
        self.ensure_secure_transport()?;
        self.get_user_json("/auth/sessions", Some(token), &[]).await
    }

    pub async fn auth_revoke_session(&self, token: &str, session_id: &str) -> Result<bool> {
        self.ensure_secure_transport()?;
        let path = format!("/auth/sessions/{}", urlencoding(session_id));
        let (_, response) = self
            .execute_mutating(&path, Some(token), |http, base| {
                http.delete(Self::endpoint_for(base, &path))
                    .timeout(REQUEST_TIMEOUT)
            })
            .await?;
        let val: serde_json::Value = Self::decode(response, &path).await?;
        Ok(val.get("ok").and_then(|v| v.as_bool()).unwrap_or(false))
    }

    pub async fn auth_logout(&self, token: &str) -> Result<()> {
        self.ensure_secure_transport()?;
        self.post_user_empty_mutating::<()>("/auth/logout", Some(token), None)
            .await
    }

    pub async fn auth_logout_all(&self, token: &str) -> Result<()> {
        self.ensure_secure_transport()?;
        self.post_user_empty_mutating::<()>("/auth/logout-all", Some(token), None)
            .await
    }

    pub async fn auth_change_password(
        &self,
        token: &str,
        req: &crate::protocol::ChangePasswordRequest,
    ) -> Result<()> {
        self.ensure_secure_transport()?;
        let _: serde_json::Value = self
            .post_user_json_mutating("/auth/change-password", Some(token), req)
            .await?;
        Ok(())
    }

    // -----------------------------------------------------------------------
    // User Storage & Sync
    // -----------------------------------------------------------------------

    pub async fn user_profile(&self, token: &str) -> Result<UserInfo> {
        self.get_user_json("/user/profile", Some(token), &[]).await
    }

    pub async fn get_account_entitlements(
        &self,
        token: &str,
    ) -> Result<crate::protocol::AccountEntitlements> {
        self.get_user_json("/account/entitlements", Some(token), &[])
            .await
    }

    pub async fn get_account_plans(
        &self,
        token: &str,
    ) -> Result<crate::protocol::PlansListResponse> {
        self.get_user_json("/account/plans", Some(token), &[]).await
    }

    pub async fn billing_status(&self) -> Result<crate::protocol::BillingStatusResponse> {
        self.ensure_secure_transport()?;
        self.get_json("/billing/status", &[]).await
    }

    pub async fn billing_checkout(
        &self,
        token: &str,
        req: &crate::protocol::BillingCheckoutRequest,
    ) -> Result<crate::protocol::BillingCheckoutResponse> {
        self.ensure_secure_transport()?;
        self.post_user_json_mutating("/billing/checkout", Some(token), req)
            .await
    }

    pub async fn billing_order_status(
        &self,
        token: &str,
        order_id: &str,
    ) -> Result<crate::protocol::BillingOrderStatusResponse> {
        self.ensure_secure_transport()?;
        let clean = order_id.trim();
        if clean.is_empty()
            || clean.len() > 128
            || !clean
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            anyhow::bail!("некорректный идентификатор заказа");
        }
        let path = format!("/billing/orders/{}", urlencoding(clean));
        self.get_user_json(&path, Some(token), &[]).await
    }

    pub async fn user_update_profile(
        &self,
        token: &str,
        req: &UpdateProfileRequest,
    ) -> Result<UserInfo> {
        self.post_user_json_mutating("/user/profile", Some(token), req)
            .await
    }

    pub async fn user_get_privacy(
        &self,
        token: &str,
    ) -> Result<crate::protocol::ProfilePrivacySettings> {
        self.get_user_json("/user/privacy", Some(token), &[]).await
    }

    pub async fn user_update_privacy(
        &self,
        token: &str,
        req: &crate::protocol::ProfilePrivacySettings,
    ) -> Result<crate::protocol::ProfilePrivacySettings> {
        self.post_user_json_mutating("/user/privacy", Some(token), req)
            .await
    }

    pub async fn user_upload_profile_media(
        &self,
        token: &str,
        slot: &str,
        bytes: Vec<u8>,
        content_type: &str,
    ) -> Result<crate::protocol::ProfileMediaUploadResponse> {
        self.ensure_secure_transport()?;
        if !matches!(slot, "avatar" | "banner" | "background") {
            anyhow::bail!("некорректный слот медиа профиля");
        }
        let path = format!("/user/profile/media?slot={slot}");
        let ct = content_type.to_string();
        let (_, response) = self
            .execute_mutating(&path, Some(token), |http, base| {
                http.post(Self::endpoint_for(base, &path))
                    .header("Content-Type", ct.as_str())
                    .body(bytes.clone())
                    .timeout(std::time::Duration::from_secs(30))
            })
            .await?;
        Self::decode(response, &path).await
    }

    pub async fn profile_download_media(&self, media_id: &str) -> Result<Vec<u8>> {
        let (hash, ext) = media_id
            .split_once('.')
            .ok_or_else(|| anyhow::anyhow!("некорректный идентификатор медиа профиля"))?;
        if hash.len() != 64
            || !hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
            || !matches!(ext, "webp" | "jpg" | "png" | "gif")
        {
            anyhow::bail!("некорректный идентификатор медиа профиля");
        }
        self.get_user_bytes_capped(
            &format!("/media/profile/{media_id}"),
            None,
            9 * 1024 * 1024,
        )
        .await
    }

    pub async fn user_library(&self, token: &str) -> Result<UserLibraryResponse> {
        self.get_user_json("/user/library", Some(token), &[]).await
    }

    pub async fn user_library_toggle(
        &self,
        token: &str,
        req: &ToggleLikeRequest,
    ) -> Result<ToggleLikeResponse> {
        // Неидемпотентный toggle: повтор на другой узел отменил бы действие пользователя.
        self.post_user_json_mutating("/user/library/toggle", Some(token), req)
            .await
    }

    pub async fn user_library_import(
        &self,
        token: &str,
        req: &crate::protocol::ImportLibraryRequest,
    ) -> Result<crate::protocol::ImportLibraryResponse> {
        self.post_user_json_mutating("/user/library/import", Some(token), req)
            .await
    }

    pub async fn user_playlists(&self, token: &str) -> Result<UserPlaylistsResponse> {
        self.get_user_json("/user/playlists", Some(token), &[])
            .await
    }

    pub async fn user_playlists_save(&self, token: &str, req: &SavePlaylistRequest) -> Result<()> {
        self.post_user_empty_mutating("/user/playlists/save", Some(token), Some(req))
            .await
    }

    pub async fn user_playlists_append(
        &self,
        token: &str,
        req: &crate::protocol::AppendPlaylistTracksRequest,
    ) -> Result<()> {
        self.post_user_empty_mutating("/user/playlists/append", Some(token), Some(req))
            .await
    }

    /// Сохраняет плейлист в облаке: маленькие (`<= 300` треков) — одним `playlists/save`,
    /// большие (`> 300` треков) — метаданные + первый чанк через `playlists/save`, затем хвост
    /// чанками по `USER_PLAYLIST_APPEND_CHUNK_MAX` через `playlists/append` (исключает 413 Payload Too Large).
    pub async fn user_playlists_save_chunked(
        &self,
        token: &str,
        playlist: &crate::model::Playlist,
    ) -> Result<()> {
        let chunk_max = crate::protocol::USER_PLAYLIST_APPEND_CHUNK_MAX;
        if playlist.tracks.len() <= chunk_max {
            let req = SavePlaylistRequest {
                playlist: playlist.clone(),
            };
            return self.user_playlists_save(token, &req).await;
        }

        let mut head = playlist.clone();
        head.tracks.truncate(chunk_max);
        self.user_playlists_save(token, &SavePlaylistRequest { playlist: head })
            .await?;

        let tail = &playlist.tracks[chunk_max..];
        let total_chunks = tail.len().div_ceil(chunk_max);
        for (chunk_idx, chunk) in tail.chunks(chunk_max).enumerate() {
            let start_position = chunk_max + chunk_idx * chunk_max;
            let is_final = chunk_idx + 1 == total_chunks;
            let req = crate::protocol::AppendPlaylistTracksRequest {
                playlist_id: playlist.id,
                start_position,
                tracks: chunk.to_vec(),
                is_final,
                updated_at_ms: Some(playlist.updated_at_ms),
            };
            self.user_playlists_append(token, &req).await?;
        }
        Ok(())
    }

    pub async fn user_playlists_delete(
        &self,
        token: &str,
        req: &DeletePlaylistRequest,
    ) -> Result<()> {
        self.post_user_empty_mutating("/user/playlists/delete", Some(token), Some(req))
            .await
    }

    pub async fn user_history(&self, token: &str) -> Result<UserLibraryResponse> {
        self.get_user_json("/user/history", Some(token), &[]).await
    }

    pub async fn user_migrate(&self, token: &str, req: &MigrateDataRequest) -> Result<()> {
        self.post_user_empty_mutating("/user/migrate", Some(token), Some(req))
            .await
    }

    pub async fn user_settings(
        &self,
        token: &str,
    ) -> Result<crate::protocol::UserSettingsResponse> {
        self.get_user_json("/user/settings", Some(token), &[]).await
    }

    pub async fn user_settings_save(
        &self,
        token: &str,
        req: &crate::protocol::SaveUserSettingsRequest,
    ) -> Result<crate::protocol::SaveUserSettingsResponse> {
        // Содержит оптимистическую блокировку expected_version: повтор на резерв даст ложный 409.
        self.post_user_json_mutating("/user/settings", Some(token), req)
            .await
    }

    pub async fn user_followed_artists(
        &self,
        token: &str,
    ) -> Result<crate::protocol::UserFollowedArtistsResponse> {
        self.get_user_json("/user/artists", Some(token), &[]).await
    }

    pub async fn user_follow_artist(
        &self,
        token: &str,
        req: &crate::protocol::FollowArtistRequest,
    ) -> Result<()> {
        self.post_user_empty_mutating("/user/artists/follow", Some(token), Some(req))
            .await
    }

    pub async fn user_unfollow_artist(
        &self,
        token: &str,
        req: &crate::protocol::UnfollowArtistRequest,
    ) -> Result<()> {
        self.post_user_empty_mutating("/user/artists/unfollow", Some(token), Some(req))
            .await
    }

    pub async fn user_sync_artists(
        &self,
        token: &str,
        req: &crate::protocol::SyncArtistsRequest,
    ) -> Result<crate::protocol::SyncArtistsResponse> {
        self.post_user_json_mutating("/user/artists/sync", Some(token), req)
            .await
    }

    // -----------------------------------------------------------------------
    // Vault & User Provider Credentials (Этап 6.5.1.D)
    // -----------------------------------------------------------------------

    pub async fn user_credentials(
        &self,
        session_token: &str,
    ) -> Result<crate::protocol::UserCredentialsResponse, VaultTransportError> {
        self.ensure_secure_transport()
            .map_err(|e| VaultTransportError::Network(e.to_string()))?;
        let (_, response) = self
            .execute_with_failover("/user/credentials", Some(session_token), |http, base| {
                http.get(Self::endpoint_for(base, "/user/credentials"))
                    .timeout(REQUEST_TIMEOUT)
            })
            .await
            .map_err(map_remote_err_to_vault)?;

        let status = response.status();
        if status == reqwest::StatusCode::UNAUTHORIZED {
            return Err(VaultTransportError::Unauthorized);
        }
        if status == reqwest::StatusCode::CONFLICT {
            return Err(VaultTransportError::Conflict);
        }
        if status == reqwest::StatusCode::SERVICE_UNAVAILABLE {
            return Err(VaultTransportError::ServiceUnavailable);
        }
        if !status.is_success() {
            let detail = Self::read_error_snippet(response).await;
            return Err(VaultTransportError::Server { status, detail });
        }
        Self::read_json_capped::<crate::protocol::UserCredentialsResponse>(
            response,
            MAX_AUTH_JSON_BYTES,
            "/user/credentials",
        )
        .await
        .map_err(|e| VaultTransportError::Decode(e.to_string()))
    }

    pub async fn user_credentials_save(
        &self,
        session_token: &str,
        req: &crate::protocol::SaveUserCredentialRequest,
    ) -> Result<crate::protocol::SaveUserCredentialResponse, VaultTransportError> {
        self.ensure_secure_transport()
            .map_err(|e| VaultTransportError::Network(e.to_string()))?;
        let (_, response) = self
            .execute_mutating("/user/credentials", Some(session_token), |http, base| {
                http.put(Self::endpoint_for(base, "/user/credentials"))
                    .json(req)
                    .timeout(REQUEST_TIMEOUT)
            })
            .await
            .map_err(map_remote_err_to_vault)?;

        let status = response.status();
        if status == reqwest::StatusCode::UNAUTHORIZED {
            return Err(VaultTransportError::Unauthorized);
        }
        if status == reqwest::StatusCode::CONFLICT {
            return Err(VaultTransportError::Conflict);
        }
        if status == reqwest::StatusCode::SERVICE_UNAVAILABLE {
            return Err(VaultTransportError::ServiceUnavailable);
        }
        if !status.is_success() {
            let detail = Self::read_error_snippet(response).await;
            return Err(VaultTransportError::Server { status, detail });
        }
        Self::read_json_capped::<crate::protocol::SaveUserCredentialResponse>(
            response,
            MAX_AUTH_JSON_BYTES,
            "/user/credentials",
        )
        .await
        .map_err(|e| VaultTransportError::Decode(e.to_string()))
    }

    pub async fn user_credentials_delete(
        &self,
        session_token: &str,
        provider: &str,
    ) -> Result<crate::protocol::DeleteUserCredentialResponse, VaultTransportError> {
        self.ensure_secure_transport()
            .map_err(|e| VaultTransportError::Network(e.to_string()))?;
        let path = format!("/user/credentials/{}", urlencoding(provider));
        let (_, response) = self
            .execute_mutating(&path, Some(session_token), |http, base| {
                http.delete(Self::endpoint_for(base, &path))
                    .timeout(REQUEST_TIMEOUT)
            })
            .await
            .map_err(map_remote_err_to_vault)?;

        let status = response.status();
        if status == reqwest::StatusCode::UNAUTHORIZED {
            return Err(VaultTransportError::Unauthorized);
        }
        if status == reqwest::StatusCode::CONFLICT {
            return Err(VaultTransportError::Conflict);
        }
        if status == reqwest::StatusCode::SERVICE_UNAVAILABLE {
            return Err(VaultTransportError::ServiceUnavailable);
        }
        if !status.is_success() {
            let detail = Self::read_error_snippet(response).await;
            return Err(VaultTransportError::Server { status, detail });
        }
        Self::read_json_capped::<crate::protocol::DeleteUserCredentialResponse>(
            response,
            MAX_AUTH_JSON_BYTES,
            &path,
        )
        .await
        .map_err(|e| VaultTransportError::Decode(e.to_string()))
    }
}
