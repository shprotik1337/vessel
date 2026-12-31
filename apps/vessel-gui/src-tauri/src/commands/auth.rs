use vessel_core::{
    protocol::{
        AccountEntitlements, BillingCheckoutRequest, BillingCheckoutResponse,
        BillingOrderStatusResponse, BillingStatusResponse, CaptchaChallenge, LoginRequest,
        MigrateDataRequest, PlansListResponse, RegisterRequest, UpdateProfileRequest, UserInfo,
    },
    remote::ServerClient,
    secrets::SecretStore,
    user::AccountState,
};

use super::common::{lock, now_ms, CoreState};

async fn has_nonempty_local_data(storage: vessel_core::storage::Storage) -> bool {
    tauri::async_runtime::spawn_blocking(move || {
        !storage.library_tracks().unwrap_or_default().is_empty()
            || !storage.list_playlists().unwrap_or_default().is_empty()
            || !storage.list_followed_artists().unwrap_or_default().is_empty()
    })
    .await
    .unwrap_or(false)
}

async fn persist_cloud_snapshot_off_lock(
    storage: vessel_core::storage::Storage,
    expected_gen: u64,
    clear_first: bool,
    lib_tracks: Option<Vec<vessel_core::model::TrackRef>>,
    playlists: Option<Vec<vessel_core::model::Playlist>>,
    app_playlists_ref: Vec<vessel_core::model::Playlist>,
    extra_local_playlists: Vec<vessel_core::model::Playlist>,
    artists: Option<Vec<vessel_core::model::FollowedArtist>>,
) -> Option<Vec<vessel_core::model::Playlist>> {
    vessel_core::session_guard::with_vault_sync_blocking(move |guard| {
        if guard.current_generation() != expected_gen {
            return None;
        }
        let local_db = if playlists.is_some() {
            storage.list_playlists().unwrap_or_default()
        } else {
            Vec::new()
        };
        if clear_first {
            if guard.current_generation() != expected_gen {
                return None;
            }
            vessel_core::storage::flush_persist_worker(std::time::Duration::from_secs(3));
            if guard.current_generation() != expected_gen {
                return None;
            }
            if let Err(err) = storage.clear_user_session_data() {
                vessel_core::dlog!("[auth] persist_cloud_snapshot clear_user_session_data failed: {err}");
            }
        }
        let now = now_ms();
        if let Some(tracks) = lib_tracks {
            match storage.sync_library_from_cloud_if_gen(expected_gen, &tracks, now) {
                Ok(Some(_)) => {}
                Ok(None) => return None,
                Err(err) => {
                    vessel_core::dlog!("[auth] persist_cloud_snapshot sync_library_from_cloud failed: {err}");
                }
            }
        }
        let enriched_playlists = if let Some(mut list) = playlists {
            let db_ref = if extra_local_playlists.is_empty() {
                &local_db
            } else {
                &extra_local_playlists
            };
            for p in &mut list {
                enrich_playlist_metadata(p, &app_playlists_ref, db_ref);
                match storage.save_playlist_if_gen(expected_gen, p) {
                    Ok(true) => {}
                    Ok(false) => return None,
                    Err(_) => {}
                }
            }
            Some(list)
        } else {
            None
        };
        if let Some(artists) = artists {
            for a in artists {
                match storage.follow_artist_if_gen(expected_gen, &a) {
                    Ok(true) => {}
                    Ok(false) => return None,
                    Err(_) => {}
                }
            }
        }
        enriched_playlists
    })
    .await
}

pub use vessel_core::ipc::{AuthResult, CloudSyncResult};

/// Дополняет метаданные плейлиста для обратной совместимости со старыми серверами,
/// где is_album или artist_name могли отсутствовать.
fn enrich_playlist_metadata(
    p: &mut vessel_core::model::Playlist,
    local_playlists: &[vessel_core::model::Playlist],
    local_db: &[vessel_core::model::Playlist],
) {
    if !p.is_album {
        let is_album_from_local = local_playlists
            .iter()
            .find(|local| local.id == p.id)
            .map(|local| local.is_album)
            .unwrap_or(false);
        let is_album_from_db = local_db
            .iter()
            .find(|stored| stored.id == p.id)
            .map(|stored| stored.is_album)
            .unwrap_or(false);
        let is_album_from_canonical_url = p
            .source_url
            .as_ref()
            .map(|u| {
                let s = u.as_str().to_lowercase();
                s.contains("/album/")
                    || s.starts_with("spotify:album:")
                    || s.contains("browse/mpre")
                    || s.contains("list=olak5uy_")
            })
            .unwrap_or(false);

        if is_album_from_local || is_album_from_db || is_album_from_canonical_url {
            p.is_album = true;
        }
    }

    if p.artist_name.is_none() {
        if let Some(local) = local_playlists.iter().find(|l| l.id == p.id) {
            p.artist_name = local.artist_name.clone();
        } else if let Some(stored) = local_db.iter().find(|s| s.id == p.id) {
            p.artist_name = stored.artist_name.clone();
        }
    }
}

fn resolve_official_credentials_sync(preferred_url: Option<&str>) -> (String, String) {
    let mut url = preferred_url
        .map(vessel_core::config::normalize_server_url)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| vessel_core::config::active_official_server_url().to_string());

    if url.is_empty() {
        if let Ok(paths) = vessel_core::config::AppPaths::discover() {
            if let Ok(cfg) = vessel_core::config::AppConfig::load(&paths) {
                if let Some(server) = cfg
                    .vessel_servers
                    .iter()
                    .find(|s| s.id == vessel_core::config::OFFICIAL_SERVER_ID)
                {
                    let norm = vessel_core::config::normalize_server_url(&server.url);
                    if !norm.is_empty() {
                        url = norm.to_string();
                    }
                }
            }
        }
    }
    (url, String::new())
}

pub async fn official_client_async() -> Result<ServerClient, String> {
    let best = vessel_core::config::resolve_best_official_server_url().await;
    let (url, token) = resolve_official_credentials_sync(Some(best));
    ServerClient::official(&url, &token)
        .map_err(|e| format!("Не удалось инициализировать клиент сервера: {e}"))
}

pub async fn official_client_with_secrets(secrets: SecretStore) -> Result<ServerClient, String> {
    let best = vessel_core::config::resolve_best_official_server_url().await;
    let (url, token) = resolve_official_credentials_sync(Some(best));
    ServerClient::official_with_secrets(&url, &token, Some(secrets))
        .map_err(|e| format!("Не удалось инициализировать клиент сервера: {e}"))
}

/// Клиент официального сервера, строго привязанный к переданному токену (без чтения `SecretStore`).
pub async fn official_explicit_token_client(token: &str) -> Result<ServerClient, String> {
    let best = vessel_core::config::resolve_best_official_server_url().await;
    let (url, _) = resolve_official_credentials_sync(Some(best));
    ServerClient::official_explicit_token(&url, token)
        .map_err(|e| format!("Не удалось инициализировать клиент сервера: {e}"))
}

#[tauri::command]
pub async fn auth_get_captcha() -> Result<CaptchaChallenge, String> {
    let client = official_client_async().await?;
    client.auth_captcha().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn auth_register(
    app: tauri::AppHandle,
    core: CoreState<'_>,
    community: tauri::State<'_, std::sync::Arc<crate::community::CommunityManager>>,
    mut req: RegisterRequest,
) -> Result<AuthResult, String> {
    super::providers::cleanup_all_login_webviews(&app);
    let (secrets_file_init, storage_clone) = {
        let core = lock(&core);
        (core.paths.secrets_file.clone(), core.storage.clone())
    };
    let secrets_init = SecretStore::new(secrets_file_init.clone());
    if req.installation_id.as_deref().map_or(true, |s| s.trim().is_empty()) {
        req.installation_id = Some(secrets_init.ensure_installation_id_async().await);
    }
    if req.device_label.as_deref().map_or(true, |s| s.trim().is_empty()) {
        req.device_label = Some(vessel_core::remote::default_device_label());
    }
    req.token_mode = Some(vessel_core::protocol::TOKEN_MODE_V2.to_string());
    let client = official_client_with_secrets(secrets_init.clone()).await?;
    let resp = client.auth_register(&req).await.map_err(|e| {
        vessel_core::dlog!("[auth] register failed: {e:#}");
        e.to_string()
    })?;

    let (was_signed_out, prev_state) = {
        let core = lock(&core);
        (
            matches!(core.account_state, AccountState::SignedOut),
            core.account_state.clone(),
        )
    };

    let prev_user_id = match prev_state {
        AccountState::Authenticated { user_id, .. } => Some(user_id),
        AccountState::Restoring => secrets_init
            .get_named_async("vessel-user-id")
            .await
            .ok()
            .flatten(),
        AccountState::SignedOut => None,
    };
    let switched_user = prev_user_id
        .as_deref()
        .is_some_and(|old_uid| old_uid != resp.user.id);

    let has_local_data = if was_signed_out {
        has_nonempty_local_data(storage_clone.clone()).await
    } else {
        false
    };

    let resp_for_save = resp.clone();
    let secrets_for_save = secrets_init.clone();
    let old_uid_to_clear = switched_user.then_some(prev_user_id).flatten();
    let should_clear_db = !was_signed_out || !has_local_data;
    let storage_clear = storage_clone.clone();

    // Продвигаем поколение и обновляем in-memory состояние под коротким локом.
    let acct_gen = {
        let mut core = lock(&core);
        let acct_gen = vessel_core::vault_sync::next_account_generation();
        if switched_user {
            core.config.reset_account_preferences();
            core.app.config_dirty = true;
            crate::image_proxy::clear_image_cache();
        }
        if should_clear_db {
            core.app.gui_reset_session();
            core.runtime.clear_playback_context();
        }
        core.migration_pending = has_local_data;
        core.server_offline = false;
        core.account_state = AccountState::Authenticated {
            username: resp.user.username.clone(),
            user_id: resp.user.id.clone(),
        };
        acct_gen
    };

    // Все операции с DPAPI/keyring и SQLite — строго в spawn_blocking вне Mutex<GuiCore>.
    // Внутри `with_vault_sync_blocking` вызываем `clear_account_local_secrets_locked(guard, ...)`
    // (Type-State защита от self-deadlock VAULT_SYNC_LOCK).
    if switched_user {
        community.notify_logout(Some(&app));
    }
    vessel_core::session_guard::with_vault_sync_blocking(move |guard| {
        if guard.current_generation() != acct_gen {
            return;
        }
        if let Some(old_uid) = old_uid_to_clear {
            vessel_core::vault_sync::clear_account_local_secrets_locked(
                guard,
                &old_uid,
                &secrets_for_save,
            );
        } else {
            // Переход SignedOut (Гость) -> Authenticated: очищаем гостевые runtime-ключи провайдеров.
            vessel_core::vault_sync::clear_runtime_provider_secrets_locked(guard, &secrets_for_save);
        }
        if let Err(err) = secrets_for_save.save_auth_response(&resp_for_save) {
            vessel_core::dlog!("[auth] save_auth_response (register) failed: {err}");
        }
        if should_clear_db && guard.current_generation() == acct_gen {
            vessel_core::storage::flush_persist_worker(std::time::Duration::from_secs(3));
            if guard.current_generation() == acct_gen {
                if let Err(err) = storage_clear.clear_user_session_data() {
                    vessel_core::dlog!("[auth] clear_user_session_data (register) failed: {err}");
                }
            }
        }
    })
    .await;
    community.notify_auth_changed();

    {
        let mut core = lock(&core);
        if vessel_core::vault_sync::current_account_generation() == acct_gen {
            core.runtime.reload_providers();
            core.invalidate_state();
        }
    }

    Ok(AuthResult {
        user: resp.user,
        has_local_data,
    })
}

#[tauri::command]
pub async fn auth_login(
    app: tauri::AppHandle,
    core: CoreState<'_>,
    community: tauri::State<'_, std::sync::Arc<crate::community::CommunityManager>>,
    mut req: LoginRequest,
) -> Result<AuthResult, String> {
    super::providers::cleanup_all_login_webviews(&app);
    let (secrets_file_init, storage_clone) = {
        let core = lock(&core);
        (core.paths.secrets_file.clone(), core.storage.clone())
    };
    let secrets_init = SecretStore::new(secrets_file_init.clone());
    if req.installation_id.as_deref().map_or(true, |s| s.trim().is_empty()) {
        req.installation_id = Some(secrets_init.ensure_installation_id_async().await);
    }
    if req.device_label.as_deref().map_or(true, |s| s.trim().is_empty()) {
        req.device_label = Some(vessel_core::remote::default_device_label());
    }
    req.token_mode = Some(vessel_core::protocol::TOKEN_MODE_V2.to_string());
    let client = official_client_with_secrets(secrets_init.clone()).await?;
    let resp = client.auth_login(&req).await.map_err(|e| e.to_string())?;

    // 4 независимых HTTP-запроса выполняются параллельно через tokio::join!
    // СТРОГО через explicit-only клиент нового токена `resp.token` (исключает подмену
    // токеном предыдущего аккаунта A из SecretStore при переключении A -> B).
    let hydration_client = official_explicit_token_client(&resp.token).await?;
    let pre_login_gen = vessel_core::vault_sync::current_account_generation();
    crate::session_sync::drain_pending_library_imports(
        &storage_clone,
        &hydration_client,
        &resp.token,
        &resp.user.id,
        pre_login_gen,
    )
    .await;
    let (lib_res, pl_res, settings_res, artists_res) = tokio::join!(
        hydration_client.user_library(&resp.token),
        hydration_client.user_playlists(&resp.token),
        hydration_client.user_settings(&resp.token),
        hydration_client.user_followed_artists(&resp.token),
    );
    let lib = lib_res.ok();
    let pl = pl_res.ok();
    let cloud_settings = settings_res.ok();
    let cloud_artists = artists_res.ok();

    let (was_signed_out, prev_state, prev_app_playlists) = {
        let core = lock(&core);
        (
            matches!(core.account_state, AccountState::SignedOut),
            core.account_state.clone(),
            core.app.playlists.clone(),
        )
    };

    let prev_user_id = match prev_state {
        AccountState::Authenticated { user_id, .. } => Some(user_id),
        AccountState::Restoring => secrets_init
            .get_named_async("vessel-user-id")
            .await
            .ok()
            .flatten(),
        AccountState::SignedOut => None,
    };
    let switched_user = prev_user_id
        .as_deref()
        .is_some_and(|old_uid| old_uid != resp.user.id);
    let has_local_data = if was_signed_out {
        has_nonempty_local_data(storage_clone.clone()).await
    } else {
        false
    };

    let lib_tracks = lib.map(|l| l.tracks);
    let pl_list = pl.map(|p| p.playlists);
    let artist_list = cloud_artists.map(|a| a.artists);

    // Продвигаем поколение и обновляем базовое состояние под коротким локом.
    let acct_gen = {
        let mut core = lock(&core);
        let acct_gen = vessel_core::vault_sync::next_account_generation();
        if switched_user {
            core.config.reset_account_preferences();
            core.app.config_dirty = true;
            crate::image_proxy::clear_image_cache();
        }
        if !was_signed_out || !has_local_data {
            core.app.gui_reset_session();
            core.runtime.clear_playback_context();
        }
        core.migration_pending = has_local_data;
        core.server_offline = false;
        core.account_state = AccountState::Authenticated {
            username: resp.user.username.clone(),
            user_id: resp.user.id.clone(),
        };
        if let Some(ref cs) = cloud_settings {
            if let Some(ref s) = cs.settings {
                if let Some(ref lang) = s.language {
                    core.config.language = lang.clone();
                }
                if let Some(ref theme) = s.theme {
                    core.config.theme = theme.clone();
                }
                if let Some(ref rec) = s.recommendation_providers {
                    core.config.recommendation_providers = Some(rec.clone());
                }
                if let Some(incl) = s.include_playlists_in_recommendations {
                    core.config.include_playlists_in_recommendations = incl;
                }
                if let Some(ref excl) = s.excluded_recommendation_playlist_ids {
                    core.config.excluded_recommendation_playlist_ids = excl.clone();
                }
                if let Some(hist) = s.history_limit {
                    core.config.history_limit = hist.clamp(500, 10_000);
                }
                core.app.config_dirty = true;
            }
        }
        acct_gen
    };

    // Сохранение токенов и очистка секретов прежнего аккаунта — в spawn_blocking вне Mutex<GuiCore>.
    if switched_user {
        community.notify_logout(Some(&app));
    }
    let resp_for_save = resp.clone();
    let secrets_for_save = secrets_init.clone();
    let old_uid_to_clear = switched_user.then_some(prev_user_id).flatten();
    vessel_core::session_guard::with_vault_sync_blocking(move |guard| {
        if guard.current_generation() != acct_gen {
            return;
        }
        if let Some(old_uid) = old_uid_to_clear {
            vessel_core::vault_sync::clear_account_local_secrets_locked(
                guard,
                &old_uid,
                &secrets_for_save,
            );
        } else if was_signed_out {
            // Переход SignedOut (Гость) -> Authenticated: не позволяем гостевым runtime-ключам утечь в аккаунт.
            vessel_core::vault_sync::clear_runtime_provider_secrets_locked(guard, &secrets_for_save);
        }
        if let Err(err) = secrets_for_save.save_auth_response(&resp_for_save) {
            vessel_core::dlog!("[auth] save_auth_response (login) failed: {err}");
        }
    })
    .await;
    community.notify_auth_changed();

    // Запись облачного снапшота в SQLite — строго в spawn_blocking под проверкой `acct_gen`.
    if !has_local_data {
        let enriched_playlists = persist_cloud_snapshot_off_lock(
            storage_clone.clone(),
            acct_gen,
            true,
            lib_tracks.clone(),
            pl_list,
            prev_app_playlists,
            Vec::new(),
            artist_list,
        )
        .await;
        {
            let mut core = lock(&core);
            if vessel_core::vault_sync::current_account_generation() == acct_gen {
                if let Some(tracks) = lib_tracks {
                    core.app.library = tracks;
                }
                if let Some(playlists) = enriched_playlists {
                    core.app.playlists = playlists;
                }
            }
        }
    } else if !was_signed_out {
        let storage_bg = storage_clone.clone();
        vessel_core::session_guard::with_vault_sync_blocking(move |guard| {
            if guard.current_generation() == acct_gen {
                vessel_core::storage::flush_persist_worker(std::time::Duration::from_secs(3));
                if let Err(err) = storage_bg.clear_user_session_data() {
                    vessel_core::dlog!("[auth] clear_user_session_data (login) failed: {err}");
                }
            }
        })
        .await;
    }

    // Синхронизация учетных данных музыкальных провайдеров из серверного Vault (Этап 6.5.1.D)
    let vault_client = client.with_account_generation(acct_gen);
    let _ = vessel_core::vault_sync::sync_credentials_on_login(
        &vault_client,
        &resp.token,
        &resp.user.id,
        acct_gen,
        &secrets_init,
    )
    .await;

    {
        let mut core = lock(&core);
        if vessel_core::vault_sync::current_account_generation() == acct_gen {
            core.server_offline = false;
            core.runtime.reload_providers();
            core.invalidate_state();
        }
    }

    Ok(AuthResult {
        user: resp.user,
        has_local_data,
    })
}

#[tauri::command]
pub async fn auth_logout(
    app: tauri::AppHandle,
    core: CoreState<'_>,
    community: tauri::State<'_, std::sync::Arc<crate::community::CommunityManager>>,
) -> Result<(), String> {
    super::providers::cleanup_all_login_webviews(&app);
    community.notify_logout(Some(&app));
    // КРИТИЧНО: продвигаем поколение ПОД Mutex<GuiCore> ДО invalidate_state() и очистки состояния,
    // чтобы ни одна конкурентная задача не могла переписать состояние после logout.
    let (logout_gen, secrets_file, storage_clone, prev_state) = {
        let mut core = lock(&core);
        let logout_gen = vessel_core::vault_sync::next_account_generation();
        let prev_state = core.account_state.clone();
        core.account_state = AccountState::SignedOut;
        core.server_offline = false;
        core.migration_pending = false;
        core.config.reset_account_preferences();
        core.app.config_dirty = true;
        core.app.gui_reset_session();
        core.runtime.clear_playback_context();
        crate::image_proxy::clear_image_cache();
        core.invalidate_state();
        (
            logout_gen,
            core.paths.secrets_file.clone(),
            core.storage.clone(),
            prev_state,
        )
    };

    let secrets = SecretStore::new(secrets_file);
    // Все DPAPI/keyring/SQLite операции — в spawn_blocking вне Mutex<GuiCore>.
    // Проверяем `guard.current_generation() == logout_gen`, чтобы устаревший logout не снёс токен/БД нового входа.
    let (token_opt, had_user_id) =
        vessel_core::session_guard::with_vault_sync_blocking(move |guard| {
            if guard.current_generation() != logout_gen {
                return (None, false);
            }
            let user_id = match prev_state {
                AccountState::Authenticated { user_id, .. } => Some(user_id),
                AccountState::Restoring => secrets.get_named("vessel-user-id").ok().flatten(),
                AccountState::SignedOut => None,
            };
            let token = secrets.get_named("vessel-user-session").ok().flatten();
            if let Err(err) = secrets.clear_user_auth_tokens() {
                vessel_core::dlog!("[auth] clear_user_auth_tokens (logout) failed: {err}");
            }
            if let Some(ref uid) = user_id {
                vessel_core::vault_sync::clear_account_local_secrets_locked(guard, uid, &secrets);
            }
            vessel_core::storage::flush_persist_worker(std::time::Duration::from_secs(3));
            if guard.current_generation() == logout_gen {
                if let Err(err) = storage_clone.clear_user_session_data() {
                    vessel_core::dlog!("[auth] clear_user_session_data (logout) failed: {err}");
                }
            }
            (token, user_id.is_some())
        })
        .await;

    if had_user_id && vessel_core::vault_sync::current_account_generation() == logout_gen {
        let mut core = lock(&core);
        if vessel_core::vault_sync::current_account_generation() == logout_gen {
            core.runtime.reload_providers();
            core.app.config_dirty = true;
        }
    }

    if let Some(token) = token_opt {
        tokio::spawn(async move {
            // Строго explicit-only клиент: никогда не читает SecretStore и не отзывает сессию следующего юзера!
            if let Ok(client) = official_explicit_token_client(&token).await {
                let _ = client.auth_logout(&token).await;
            }
        });
    }

    Ok(())
}

#[tauri::command]
pub async fn auth_list_sessions(
    core: CoreState<'_>,
) -> Result<Vec<vessel_core::protocol::ActiveSessionInfo>, String> {
    let (client, token) = user_client_and_token(&core).await?;
    let resp = client
        .auth_sessions(&token)
        .await
        .map_err(|e| e.to_string())?;
    Ok(resp.sessions)
}

#[tauri::command]
pub async fn auth_revoke_session(
    core: CoreState<'_>,
    session_id: String,
) -> Result<bool, String> {
    let (client, token) = user_client_and_token(&core).await?;
    client
        .auth_revoke_session(&token, &session_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn auth_logout_all(
    app: tauri::AppHandle,
    core: CoreState<'_>,
    community: tauri::State<'_, std::sync::Arc<crate::community::CommunityManager>>,
) -> Result<(), String> {
    let secrets_file = {
        let core = lock(&core);
        core.paths.secrets_file.clone()
    };
    let secrets = SecretStore::new(secrets_file);
    let token_opt = secrets
        .get_named_async("vessel-user-session")
        .await
        .ok()
        .flatten();
    if let Some(token) = token_opt {
        // Explicit-only клиент гарантирует, что при 401/смене аккаунта не будет использован токен другого пользователя.
        if let Ok(client) = official_explicit_token_client(&token).await {
            let _ = client.auth_logout_all(&token).await;
        }
    }
    auth_logout(app, core, community).await
}

async fn user_client_and_token(core: &CoreState<'_>) -> Result<(ServerClient, String), String> {
    let start_gen = vessel_core::vault_sync::current_account_generation();
    let secrets_file = {
        let core = lock(core);
        core.paths.secrets_file.clone()
    };
    let secrets = SecretStore::new(secrets_file);
    let token = secrets
        .get_named_async("vessel-user-session")
        .await
        .ok()
        .flatten()
        .ok_or_else(|| "Пользователь не авторизован".to_string())?;
    if vessel_core::vault_sync::current_account_generation() != start_gen {
        return Err("Сессия аккаунта изменилась".to_string());
    }

    let client = official_client_with_secrets(secrets)
        .await?
        .with_account_generation(start_gen);
    Ok((client, token))
}

#[tauri::command]
pub async fn auth_get_profile(core: CoreState<'_>) -> Result<UserInfo, String> {
    let (client, token) = user_client_and_token(&core).await?;
    client.user_profile(&token).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn auth_get_privacy(
    core: CoreState<'_>,
) -> Result<vessel_core::protocol::ProfilePrivacySettings, String> {
    let (client, token) = user_client_and_token(&core).await?;
    client
        .user_get_privacy(&token)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn auth_update_privacy(
    core: CoreState<'_>,
    settings: vessel_core::protocol::ProfilePrivacySettings,
) -> Result<vessel_core::protocol::ProfilePrivacySettings, String> {
    let (client, token) = user_client_and_token(&core).await?;
    client
        .user_update_privacy(&token, &settings)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_account_entitlements(core: CoreState<'_>) -> Result<AccountEntitlements, String> {
    let (client, token) = user_client_and_token(&core).await?;
    client
        .get_account_entitlements(&token)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_account_plans(core: CoreState<'_>) -> Result<PlansListResponse, String> {
    let (client, token) = user_client_and_token(&core).await?;
    client
        .get_account_plans(&token)
        .await
        .map_err(|e| e.to_string())
}

fn is_allowed_platega_checkout_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 2048
        || trimmed.bytes().any(|b| b.is_ascii_control())
    {
        return false;
    }
    let Ok(parsed) = url::Url::parse(trimmed) else {
        return false;
    };
    if parsed.scheme() != "https" || !parsed.username().is_empty() || parsed.password().is_some() {
        return false;
    }
    let Some(host) = parsed.host_str().map(|h| h.trim_end_matches('.').to_ascii_lowercase()) else {
        return false;
    };
    host == "platega.io"
        || host.ends_with(".platega.io")
        || host == "platega.com"
        || host.ends_with(".platega.com")
}

#[tauri::command]
pub async fn billing_get_status() -> Result<BillingStatusResponse, String> {
    let client = official_client_async().await?;
    client.billing_status().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn billing_create_checkout(
    core: CoreState<'_>,
    req: BillingCheckoutRequest,
) -> Result<BillingCheckoutResponse, String> {
    let (client, token) = user_client_and_token(&core).await?;
    let resp = client
        .billing_checkout(&token, &req)
        .await
        .map_err(|e| e.to_string())?;
    if !is_allowed_platega_checkout_url(&resp.payment_url) {
        return Err("Платёжный шлюз вернул недопустимую ссылку на оплату".to_string());
    }
    Ok(resp)
}

#[tauri::command]
pub async fn billing_get_order_status(
    core: CoreState<'_>,
    order_id: String,
) -> Result<BillingOrderStatusResponse, String> {
    let (client, token) = user_client_and_token(&core).await?;
    client
        .billing_order_status(&token, &order_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn auth_update_profile(
    core: CoreState<'_>,
    req: UpdateProfileRequest,
) -> Result<UserInfo, String> {
    let start_gen = vessel_core::vault_sync::current_account_generation();
    let (client, token) = user_client_and_token(&core).await?;
    let client = client.with_account_generation(start_gen);
    let updated = client
        .user_update_profile(&token, &req)
        .await
        .map_err(|e| e.to_string())?;

    let secrets_file = {
        let mut core = lock(&core);
        if vessel_core::vault_sync::current_account_generation() != start_gen {
            return Ok(updated);
        }
        if let AccountState::Authenticated { username, .. } = &mut core.account_state {
            *username = updated.username.clone();
        }
        core.paths.secrets_file.clone()
    };
    let username_bg = updated.username.clone();
    vessel_core::session_guard::with_vault_sync_blocking(move |guard| {
        if guard.current_generation() == start_gen {
            let secrets = SecretStore::new(secrets_file);
            let _ = secrets.set_named("vessel-user-username", &username_bg);
        }
    })
    .await;

    Ok(updated)
}

#[tauri::command]
pub async fn auth_upload_profile_media(
    core: CoreState<'_>,
    slot: String,
    data_base64: String,
) -> Result<vessel_core::protocol::ProfileMediaUploadResponse, String> {
    use base64::Engine as _;
    let slot = slot.trim().to_ascii_lowercase();
    if !matches!(slot.as_str(), "avatar" | "banner" | "background") {
        return Err("Некорректный слот медиа профиля".to_string());
    }
    let trimmed = data_base64.trim();
    let payload = trimmed
        .split_once(";base64,")
        .map(|(_, b64)| b64)
        .unwrap_or(trimmed);
    if payload.len() > 12 * 1024 * 1024 {
        return Err("Файл слишком велик (максимум 8 МБ)".to_string());
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(payload.trim())
        .map_err(|_| "Повреждённые данные изображения".to_string())?;
    if bytes.is_empty() || bytes.len() > 8 * 1024 * 1024 {
        return Err("Размер изображения должен быть до 8 МБ".to_string());
    }
    let mime = super::common::detect_safe_raster_mime(&bytes).ok_or_else(|| {
        "Разрешены только растровые изображения PNG, JPEG, WebP или GIF".to_string()
    })?;
    let (client, token) = user_client_and_token(&core).await?;
    client
        .user_upload_profile_media(&token, &slot, bytes, mime)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn auth_migrate_data(core: CoreState<'_>) -> Result<(), String> {
    let start_gen = vessel_core::vault_sync::current_account_generation();
    let (secrets_file, storage_clone, prev_app_playlists) = {
        let core = lock(&core);
        (
            core.paths.secrets_file.clone(),
            core.storage.clone(),
            core.app.playlists.clone(),
        )
    };
    let storage_read = storage_clone.clone();
    let (local_library, local_playlists, local_history, local_artists) =
        tauri::async_runtime::spawn_blocking(move || {
            (
                storage_read
                    .library_tracks()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|t| !super::common::is_local_or_file_track(t))
                    .collect::<Vec<_>>(),
                storage_read
                    .list_playlists()
                    .unwrap_or_default()
                    .into_iter()
                    .map(|mut p| {
                        p.tracks.retain(|t| !super::common::is_local_or_file_track(t));
                        p
                    })
                    .collect::<Vec<_>>(),
                storage_read
                    .recent_history(100)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|h| h.track)
                    .filter(|t| !super::common::is_local_or_file_track(t))
                    .collect::<Vec<_>>(),
                storage_read.list_followed_artists().unwrap_or_default(),
            )
        })
        .await
        .map_err(|e| e.to_string())?;

    if vessel_core::vault_sync::current_account_generation() != start_gen {
        return Err("Сессия аккаунта изменилась, миграция отменена".to_string());
    }
    let secrets = SecretStore::new(secrets_file);
    let token = secrets
        .get_named_async("vessel-user-session")
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Нет активной сессии пользователя".to_string())?;
    if vessel_core::vault_sync::current_account_generation() != start_gen {
        return Err("Сессия аккаунта изменилась, миграция отменена".to_string());
    }

    let client = official_client_with_secrets(secrets)
        .await?
        .with_account_generation(start_gen);
    let req = MigrateDataRequest {
        library: local_library,
        playlists: local_playlists.clone(),
        history: local_history,
    };

    client
        .user_migrate(&token, &req)
        .await
        .map_err(|e| e.to_string())?;

    if !local_artists.is_empty() {
        let sync_req = vessel_core::protocol::SyncArtistsRequest {
            artists: local_artists,
        };
        let _ = client.user_sync_artists(&token, &sync_req).await;
    }

    let (lib_res, pl_res, artists_res) = tokio::join!(
        client.user_library(&token),
        client.user_playlists(&token),
        client.user_followed_artists(&token),
    );
    let lib = lib_res.map_err(|e| e.to_string())?;
    let pl = pl_res.map_err(|e| e.to_string())?;
    let cloud_artists = artists_res.ok().map(|a| a.artists);

    let enriched_playlists = persist_cloud_snapshot_off_lock(
        storage_clone,
        start_gen,
        true,
        Some(lib.tracks.clone()),
        Some(pl.playlists),
        prev_app_playlists,
        local_playlists,
        cloud_artists,
    )
    .await;

    {
        let mut core = lock(&core);
        if vessel_core::vault_sync::current_account_generation() == start_gen {
            core.app.gui_reset_session();
            core.migration_pending = false;
            core.app.library = lib.tracks;
            if let Some(playlists) = enriched_playlists {
                core.app.playlists = playlists;
            }
            core.invalidate_state();
        }
    }

    Ok(())
}

/// Пропуск миграции гостевых данных после входа/регистрации:
/// загружает облачные данные аккаунта и ТОЛЬКО после успеха очищает гостевую SQLite
/// (при обрыве сети локальные данные не теряются).
#[tauri::command]
pub async fn auth_skip_migration(core: CoreState<'_>) -> Result<(), String> {
    let start_gen = vessel_core::vault_sync::current_account_generation();
    let (secrets_file, storage_clone) = {
        let mut core = lock(&core);
        if !core.account_state.is_authenticated() {
            core.migration_pending = false;
            return Ok(());
        }
        (core.paths.secrets_file.clone(), core.storage.clone())
    };
    if vessel_core::vault_sync::current_account_generation() != start_gen {
        return Err("Сессия аккаунта изменилась, миграция отменена".to_string());
    }
    let secrets = SecretStore::new(secrets_file);
    let token = secrets
        .get_named_async("vessel-user-session")
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Нет активной сессии пользователя".to_string())?;
    if vessel_core::vault_sync::current_account_generation() != start_gen {
        return Err("Сессия аккаунта изменилась, миграция отменена".to_string());
    }

    let client = official_client_with_secrets(secrets)
        .await?
        .with_account_generation(start_gen);
    let (lib_res, pl_res, artists_res) = tokio::join!(
        client.user_library(&token),
        client.user_playlists(&token),
        client.user_followed_artists(&token),
    );
    let lib = lib_res.map_err(|e| format!("Не удалось загрузить библиотеку из облака: {e}"))?;
    let pl = pl_res.map_err(|e| format!("Не удалось загрузить плейлисты из облака: {e}"))?;
    let cloud_artists = artists_res
        .map_err(|e| format!("Не удалось загрузить подписки на артистов из облака: {e}"))?;

    let enriched_playlists = persist_cloud_snapshot_off_lock(
        storage_clone,
        start_gen,
        true,
        Some(lib.tracks.clone()),
        Some(pl.playlists),
        Vec::new(),
        Vec::new(),
        Some(cloud_artists.artists),
    )
    .await;

    {
        let mut core = lock(&core);
        if vessel_core::vault_sync::current_account_generation() == start_gen {
            core.app.gui_reset_session();
            core.migration_pending = false;
            core.app.library = lib.tracks;
            if let Some(playlists) = enriched_playlists {
                core.app.playlists = playlists;
            }
            core.invalidate_state();
        }
    }

    Ok(())
}

#[tauri::command]
pub async fn auth_download_cloud_data(core: CoreState<'_>) -> Result<CloudSyncResult, String> {
    let start_gen = vessel_core::vault_sync::current_account_generation();
    let (secrets_file, storage_clone, app_playlists) = {
        let core = lock(&core);
        (
            core.paths.secrets_file.clone(),
            core.storage.clone(),
            core.app.playlists.clone(),
        )
    };
    if vessel_core::vault_sync::current_account_generation() != start_gen {
        return Err("Сессия аккаунта изменилась, миграция отменена".to_string());
    }
    let secrets = SecretStore::new(secrets_file);
    let token = secrets
        .get_named_async("vessel-user-session")
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Нет активной сессии пользователя".to_string())?;
    if vessel_core::vault_sync::current_account_generation() != start_gen {
        return Err("Сессия аккаунта изменилась, миграция отменена".to_string());
    }

    let client = official_client_with_secrets(secrets)
        .await?
        .with_account_generation(start_gen);
    let active_uid = {
        let core = lock(&core);
        match &core.account_state {
            AccountState::Authenticated { user_id, .. } => Some(user_id.clone()),
            _ => None,
        }
    };
    if let Some(uid) = active_uid.as_deref() {
        crate::session_sync::drain_pending_library_imports(
            &storage_clone,
            &client,
            &token,
            uid,
            start_gen,
        )
        .await;
    }
    let (lib_res, pl_res) = tokio::join!(client.user_library(&token), client.user_playlists(&token));
    let lib = lib_res.map_err(|e| e.to_string())?;
    let pl = pl_res.map_err(|e| e.to_string())?;

    let tracks_count = lib.tracks.len();
    let playlists_count = pl.playlists.len();

    let enriched_playlists = persist_cloud_snapshot_off_lock(
        storage_clone,
        start_gen,
        false,
        Some(lib.tracks.clone()),
        Some(pl.playlists),
        app_playlists,
        Vec::new(),
        None,
    )
    .await;

    {
        let mut core = lock(&core);
        if vessel_core::vault_sync::current_account_generation() == start_gen {
            core.app.library = lib.tracks;
            if let Some(playlists) = enriched_playlists {
                core.app.playlists = playlists;
            }
        }
    }

    Ok(CloudSyncResult {
        tracks_count,
        playlists_count,
    })
}

#[tauri::command]
pub async fn auth_get_account_state(core: CoreState<'_>) -> Result<AccountState, String> {
    let core = lock(&core);
    Ok(core.account_state.clone())
}

#[tauri::command]
pub async fn auth_get_user_settings(
    core: CoreState<'_>,
) -> Result<vessel_core::protocol::UserSettingsResponse, String> {
    let secrets_file = {
        let core = lock(&core);
        if matches!(core.account_state, AccountState::SignedOut) {
            return Ok(vessel_core::protocol::UserSettingsResponse {
                settings: None,
                version: 0,
                updated_at_ms: 0,
            });
        }
        core.paths.secrets_file.clone()
    };
    let secrets = SecretStore::new(secrets_file);
    let token = secrets
        .get_named_async("vessel-user-session")
        .await
        .ok()
        .flatten()
        .ok_or_else(|| "Пользователь не авторизован".to_string())?;

    let client = official_client_with_secrets(secrets).await?;
    client
        .user_settings(&token)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn auth_save_user_settings(
    core: CoreState<'_>,
    req: vessel_core::protocol::SaveUserSettingsRequest,
) -> Result<vessel_core::protocol::SaveUserSettingsResponse, String> {
    let secrets_file = {
        let core = lock(&core);
        if matches!(core.account_state, AccountState::SignedOut) {
            return Err("Гостевой режим: сохранение в облако отключено".to_string());
        }
        core.paths.secrets_file.clone()
    };
    let secrets = SecretStore::new(secrets_file);
    let token = secrets
        .get_named_async("vessel-user-session")
        .await
        .ok()
        .flatten()
        .ok_or_else(|| "Пользователь не авторизован".to_string())?;

    let client = official_client_with_secrets(secrets).await?;
    client
        .user_settings_save(&token, &req)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn auth_sync_settings(
    core: CoreState<'_>,
    local_settings: Option<vessel_core::protocol::SyncedUserSettings>,
) -> Result<vessel_core::protocol::UserSettingsResponse, String> {
    let (start_gen, secrets_file, is_signed_out) = {
        let core = lock(&core);
        (
            vessel_core::vault_sync::current_account_generation(),
            core.paths.secrets_file.clone(),
            matches!(core.account_state, AccountState::SignedOut),
        )
    };
    if is_signed_out {
        return Ok(vessel_core::protocol::UserSettingsResponse {
            settings: None,
            version: 0,
            updated_at_ms: 0,
        });
    }
    let secrets = SecretStore::new(secrets_file);
    let Some(token) = secrets
        .get_named_async("vessel-user-session")
        .await
        .ok()
        .flatten()
    else {
        return Ok(vessel_core::protocol::UserSettingsResponse {
            settings: None,
            version: 0,
            updated_at_ms: 0,
        });
    };
    if vessel_core::vault_sync::current_account_generation() != start_gen {
        return Ok(vessel_core::protocol::UserSettingsResponse {
            settings: None,
            version: 0,
            updated_at_ms: 0,
        });
    }
    let client = official_client_with_secrets(secrets)
        .await?
        .with_account_generation(start_gen);

    let remote = client
        .user_settings(&token)
        .await
        .map_err(|e| e.to_string())?;

    if let Some(ref remote_settings) = remote.settings {
        // Сервер имеет настройки: применяем только если сессия аккаунта не сменилась
        let mut core = lock(&core);
        if vessel_core::vault_sync::current_account_generation() != start_gen {
            return Ok(vessel_core::protocol::UserSettingsResponse {
                settings: None,
                version: 0,
                updated_at_ms: 0,
            });
        }
        if let Some(ref lang) = remote_settings.language {
            core.config.language = lang.clone();
        }
        if let Some(ref theme) = remote_settings.theme {
            core.config.theme = theme.clone();
        }
        if let Some(ref rec) = remote_settings.recommendation_providers {
            core.config.recommendation_providers = Some(rec.clone());
        }
        if let Some(incl) = remote_settings.include_playlists_in_recommendations {
            core.config.include_playlists_in_recommendations = incl;
        }
        if let Some(ref excl) = remote_settings.excluded_recommendation_playlist_ids {
            core.config.excluded_recommendation_playlist_ids = excl.clone();
        }
        if let Some(hist) = remote_settings.history_limit {
            core.config.history_limit = hist.clamp(500, 10_000);
        }
        core.app.config_dirty = true;
        Ok(remote)
    } else {
        // На сервере настроек нет: первоначальная отправка локальных настроек с expected_version = 0
        let to_save = if let Some(local) = local_settings {
            local
        } else {
            let core = lock(&core);
            if vessel_core::vault_sync::current_account_generation() != start_gen {
                return Ok(vessel_core::protocol::UserSettingsResponse {
                    settings: None,
                    version: 0,
                    updated_at_ms: 0,
                });
            }
            vessel_core::protocol::SyncedUserSettings {
                schema_version: 1,
                language: Some(core.config.language.clone()),
                theme: Some(core.config.theme.clone()),
                recommendation_providers: core.config.recommendation_providers.clone(),
                include_playlists_in_recommendations: Some(
                    core.config.include_playlists_in_recommendations,
                ),
                excluded_recommendation_playlist_ids: Some(
                    core.config.excluded_recommendation_playlist_ids.clone(),
                ),
                history_limit: Some(core.config.history_limit),
                ..Default::default()
            }
        };

        let req = vessel_core::protocol::SaveUserSettingsRequest {
            settings: to_save.clone(),
            expected_version: 0,
        };

        let saved = client
            .user_settings_save(&token, &req)
            .await
            .map_err(|e| e.to_string())?;
        Ok(vessel_core::protocol::UserSettingsResponse {
            settings: Some(to_save),
            version: saved.version,
            updated_at_ms: saved.updated_at_ms,
        })
    }
}
