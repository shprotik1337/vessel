use serde::Serialize;
use vessel_core::{
    protocol::{
        CaptchaChallenge, LoginRequest, MigrateDataRequest, RegisterRequest, UpdateProfileRequest,
        UserInfo,
    },
    provider::remote::ServerClient,
    secrets::SecretStore,
    user::AccountState,
};

use super::common::{lock, now_ms, CoreState};
use crate::GuiCore;

/// Синхронизирует состояние гостевых провайдеров сервера и включает их в конфиге ядра.
fn apply_guest_providers(core: &mut GuiCore, guest_provs: Vec<String>, preserve_personal_creds: bool) {
    let has_guest_dz = guest_provs.iter().any(|g| g == "deezer");
    let has_guest_sc = guest_provs.iter().any(|g| g == "soundcloud");
    let has_guest_ym = guest_provs.iter().any(|g| g == "yandex_music");
    if preserve_personal_creds {
        let creds = core.runtime.credential_state().unwrap_or_default();
        core.app.spotify_enabled = creds.spotify;
        core.app.yandex_enabled = creds.yandex || has_guest_ym;
        core.app.deezer_enabled = creds.deezer || has_guest_dz;
        core.app.soundcloud_enabled = creds.soundcloud || has_guest_sc;
    } else {
        core.app.yandex_enabled = has_guest_ym;
        core.app.deezer_enabled = has_guest_dz;
        core.app.soundcloud_enabled = has_guest_sc;
    }
    core.config.yandex_enabled = core.app.yandex_enabled;
    core.config.deezer_enabled = core.app.deezer_enabled;
    core.config.soundcloud_enabled = core.app.soundcloud_enabled;
    let cfg = core.config.clone();
    core.runtime.sync_config(&cfg);
    core.runtime.set_guest_providers(guest_provs);
    core.app.config_dirty = true;
}

/// Полностью очищает локальные пользовательские данные в памяти и SQLite
/// при выходе из аккаунта или переключении на другой аккаунт.
fn clear_session_data(core: &mut GuiCore) {
    core.app.gui_reset_session();
    let _ = core.storage.clear_user_session_data();
}

#[derive(Serialize, Clone, Debug)]
pub struct AuthResult {
    pub user: UserInfo,
    pub has_local_data: bool,
}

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

#[tauri::command]
pub async fn auth_get_captcha() -> Result<CaptchaChallenge, String> {
    let client = official_client_async().await?;
    client.auth_captcha().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn auth_register(
    app: tauri::AppHandle,
    core: CoreState<'_>,
    mut req: RegisterRequest,
) -> Result<AuthResult, String> {
    super::providers::cleanup_all_login_webviews(&app);
    let secrets_file_init = {
        let core = lock(&core);
        core.paths.secrets_file.clone()
    };
    let secrets_init = SecretStore::new(secrets_file_init);
    if req.installation_id.as_deref().map_or(true, |s| s.trim().is_empty()) {
        req.installation_id = Some(secrets_init.ensure_installation_id());
    }
    if req.device_label.as_deref().map_or(true, |s| s.trim().is_empty()) {
        req.device_label = Some(vessel_core::provider::remote::default_device_label());
    }
    req.token_mode = Some(vessel_core::protocol::TOKEN_MODE_V2.to_string());
    let client = official_client_with_secrets(secrets_init).await?;
    let resp = client
        .auth_register(&req)
        .await
        .map_err(|e| e.to_string())?;

    let (has_local_data, secrets_file) = {
        let mut core = lock(&core);
        let was_guest = matches!(core.account_state, AccountState::Guest);
        if !was_guest {
            let secrets = SecretStore::new(core.paths.secrets_file.clone());
            let prev_user_id = match &core.account_state {
                AccountState::Authenticated { user_id, .. } => Some(user_id.clone()),
                AccountState::Restoring => secrets.get_named("vessel-user-id").ok().flatten(),
                AccountState::Guest => None,
            };
            if let Some(old_uid) = prev_user_id {
                if old_uid != resp.user.id {
                    vessel_core::vault_sync::clear_account_local_secrets(&old_uid, &secrets);
                    core.config.customization = None;
                    core.config.user_presets = None;
                    core.app.config_dirty = true;
                }
            }
            clear_session_data(&mut core);
        }

        let has_local_data = was_guest
            && (!core.storage.library_tracks().unwrap_or_default().is_empty()
                || !core.storage.list_playlists().unwrap_or_default().is_empty()
                || !core
                    .storage
                    .list_followed_artists()
                    .unwrap_or_default()
                    .is_empty());
        if !has_local_data {
            clear_session_data(&mut core);
        }

        core.migration_pending = has_local_data;
        core.account_state = AccountState::Authenticated {
            username: resp.user.username.clone(),
            user_id: resp.user.id.clone(),
        };

        (has_local_data, core.paths.secrets_file.clone())
    };

    let secrets = SecretStore::new(secrets_file);
    secrets.save_auth_response(&resp);

    // Новый онлайн-пользователь сразу получает доступ к проверенным гостевым провайдерам сервера
    let guest_provs = client
        .info()
        .await
        .map(|info| info.guest_providers)
        .unwrap_or_default();
    if !guest_provs.is_empty() {
        let mut core = lock(&core);
        apply_guest_providers(&mut core, guest_provs, true);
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
    mut req: LoginRequest,
) -> Result<AuthResult, String> {
    super::providers::cleanup_all_login_webviews(&app);
    let secrets_file_init = {
        let core = lock(&core);
        core.paths.secrets_file.clone()
    };
    let secrets_init = SecretStore::new(secrets_file_init);
    if req.installation_id.as_deref().map_or(true, |s| s.trim().is_empty()) {
        req.installation_id = Some(secrets_init.ensure_installation_id());
    }
    if req.device_label.as_deref().map_or(true, |s| s.trim().is_empty()) {
        req.device_label = Some(vessel_core::provider::remote::default_device_label());
    }
    req.token_mode = Some(vessel_core::protocol::TOKEN_MODE_V2.to_string());
    let client = official_client_with_secrets(secrets_init).await?;
    let resp = client.auth_login(&req).await.map_err(|e| e.to_string())?;

    let lib = client.user_library(&resp.token).await.ok();
    let pl = client.user_playlists(&resp.token).await.ok();
    let cloud_settings = client.user_settings(&resp.token).await.ok();
    let cloud_artists = client.user_followed_artists(&resp.token).await.ok();

    let (has_local_data, secrets_file) = {
        let mut core = lock(&core);
        let was_guest = matches!(core.account_state, AccountState::Guest);
        if !was_guest {
            let secrets = SecretStore::new(core.paths.secrets_file.clone());
            let prev_user_id = match &core.account_state {
                AccountState::Authenticated { user_id, .. } => Some(user_id.clone()),
                AccountState::Restoring => secrets.get_named("vessel-user-id").ok().flatten(),
                AccountState::Guest => None,
            };
            if let Some(old_uid) = prev_user_id {
                if old_uid != resp.user.id {
                    vessel_core::vault_sync::clear_account_local_secrets(&old_uid, &secrets);
                    core.config.customization = None;
                    core.config.user_presets = None;
                    core.app.config_dirty = true;
                }
            }
            clear_session_data(&mut core);
        }

        let has_local_data = was_guest
            && (!core.storage.library_tracks().unwrap_or_default().is_empty()
                || !core.storage.list_playlists().unwrap_or_default().is_empty()
                || !core
                    .storage
                    .list_followed_artists()
                    .unwrap_or_default()
                    .is_empty());

        core.migration_pending = has_local_data;
        core.account_state = AccountState::Authenticated {
            username: resp.user.username.clone(),
            user_id: resp.user.id.clone(),
        };

        // Если переходим из Guest с локальными данными — НЕ смешиваем облачные данные
        // поверх гостевой SQLite до ответа пользователя в модалке миграции.
        // Иначе чисто сбрасываем гостевую БД и загружаем облачное состояние аккаунта.
        if !has_local_data {
            clear_session_data(&mut core);
            if let Some(lib) = lib {
                let now = now_ms();
                for track in &lib.tracks {
                    let _ = core.storage.like_track(track, now);
                }
                core.app.library = lib.tracks;
            }
            if let Some(mut pl) = pl {
                let local_db = core.storage.list_playlists().unwrap_or_default();
                for p in &mut pl.playlists {
                    enrich_playlist_metadata(p, &core.app.playlists, &local_db);
                    let _ = core.storage.save_playlist(p);
                }
                core.app.playlists = pl.playlists;
            }
            if let Some(artists) = cloud_artists {
                for a in artists.artists {
                    let _ = core.storage.follow_artist(&a);
                }
            }
        }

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

        (has_local_data, core.paths.secrets_file.clone())
    };

    let secrets = SecretStore::new(secrets_file);
    secrets.save_auth_response(&resp);

    // Синхронизация учетных данных музыкальных провайдеров из серверного Vault (Этап 6.5.1.D)
    let gen = vessel_core::vault_sync::next_account_generation();
    let _ = vessel_core::vault_sync::sync_credentials_on_login(
        &client,
        &resp.token,
        &resp.user.id,
        gen,
        &secrets,
    )
    .await;

    // Подключаем проверенные гостевые провайдеры с сервера (Deezer / SoundCloud)
    let guest_provs = client
        .info()
        .await
        .map(|info| info.guest_providers)
        .unwrap_or_default();
    {
        let mut core = lock(&core);
        apply_guest_providers(&mut core, guest_provs, true);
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
    community.clear_room(Some(&app));
    let (token_opt, user_id_opt) = {
        let mut core = lock(&core);
        let secrets = SecretStore::new(core.paths.secrets_file.clone());
        let prev_was_guest = matches!(core.account_state, AccountState::Guest);
        let user_id = match &core.account_state {
            AccountState::Authenticated { user_id, .. } => Some(user_id.clone()),
            AccountState::Restoring => secrets.get_named("vessel-user-id").ok().flatten(),
            AccountState::Guest => None,
        };
        core.account_state = AccountState::Guest;
        core.migration_pending = false;
        core.config.customization = None;
        core.config.user_presets = None;
        let _ = core.config.save(&core.paths);
        core.app.config_dirty = true;
        if !prev_was_guest {
            clear_session_data(&mut core);
        } else {
            core.app.library = core.storage.library_tracks().unwrap_or_default();
            core.app.playlists = core.storage.list_playlists().unwrap_or_default();
        }
        let token = secrets.get_named("vessel-user-session").ok().flatten();
        secrets.clear_user_auth_tokens();
        (token, user_id)
    };

    // Защита от гонок и инвалидация фоновых сетевых задач
    let _ = vessel_core::vault_sync::next_account_generation();

    // Безопасный logout: очищаем локальное пространство аккаунта и активные секреты,
    // не удаляя credentials на сервере и не затрагивая Guest/Offline
    if let Some(uid) = user_id_opt {
        let secrets = {
            let core = lock(&core);
            SecretStore::new(core.paths.secrets_file.clone())
        };
        vessel_core::vault_sync::clear_account_local_secrets(&uid, &secrets);
        let mut core = lock(&core);
        core.runtime.reload_providers();
        let creds = core.runtime.credential_state().unwrap_or_default();
        core.app.spotify_enabled = creds.spotify;
        core.app.yandex_enabled = creds.yandex;
        core.app.config_dirty = true;
    }

    // Сохраняем и обновляем публичные гостевые провайдеры (Deezer, SoundCloud, Yandex Music)
    if let Ok(client) = official_client_async().await {
        if let Ok(info) = client.info().await {
            let mut core = lock(&core);
            apply_guest_providers(&mut core, info.guest_providers, false);
        }
    }

    if let Some(token) = token_opt {
        tokio::spawn(async move {
            if let Ok(client) = official_client_async().await {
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
    let (secrets, token) = {
        let core = lock(&core);
        let secrets = SecretStore::new(core.paths.secrets_file.clone());
        let token = secrets
            .get_named("vessel-user-session")
            .ok()
            .flatten()
            .ok_or_else(|| "Пользователь не авторизован".to_string())?;
        (secrets, token)
    };
    let client = official_client_with_secrets(secrets).await?;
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
    let (secrets, token) = {
        let core = lock(&core);
        let secrets = SecretStore::new(core.paths.secrets_file.clone());
        let token = secrets
            .get_named("vessel-user-session")
            .ok()
            .flatten()
            .ok_or_else(|| "Пользователь не авторизован".to_string())?;
        (secrets, token)
    };
    let client = official_client_with_secrets(secrets).await?;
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
    let (secrets, token_opt) = {
        let core = lock(&core);
        let secrets = SecretStore::new(core.paths.secrets_file.clone());
        let token = secrets.get_named("vessel-user-session").ok().flatten();
        (secrets, token)
    };
    if let Some(token) = token_opt {
        if let Ok(client) = official_client_with_secrets(secrets).await {
            let _ = client.auth_logout_all(&token).await;
        }
    }
    auth_logout(app, core, community).await
}

#[tauri::command]
pub async fn auth_continue_guest(
    app: tauri::AppHandle,
    core: CoreState<'_>,
) -> Result<(), String> {
    super::providers::cleanup_all_login_webviews(&app);
    let _ = vessel_core::vault_sync::next_account_generation();
    {
        let mut core = lock(&core);
        let secrets = SecretStore::new(core.paths.secrets_file.clone());
        let prev_was_guest = matches!(core.account_state, AccountState::Guest);
        if !prev_was_guest {
            let prev_uid = match &core.account_state {
                AccountState::Authenticated { user_id, .. } => Some(user_id.clone()),
                AccountState::Restoring => secrets.get_named("vessel-user-id").ok().flatten(),
                AccountState::Guest => None,
            };
            if let Some(old_uid) = prev_uid {
                vessel_core::vault_sync::clear_account_local_secrets(&old_uid, &secrets);
            }
            clear_session_data(&mut core);
        }
        core.account_state = AccountState::Guest;
        core.migration_pending = false;
        core.app.library = core.storage.library_tracks().unwrap_or_default();
        core.app.playlists = core.storage.list_playlists().unwrap_or_default();
        secrets.clear_user_auth_tokens();
    }

    if let Ok(client) = official_client_async().await {
        if let Ok(info) = client.info().await {
            let mut core = lock(&core);
            apply_guest_providers(&mut core, info.guest_providers, false);
        }
    }

    Ok(())
}

#[tauri::command]
pub async fn auth_get_profile(core: CoreState<'_>) -> Result<UserInfo, String> {
    let (secrets, token) = {
        let core = lock(&core);
        let secrets = SecretStore::new(core.paths.secrets_file.clone());
        let token = secrets
            .get_named("vessel-user-session")
            .ok()
            .flatten()
            .ok_or_else(|| "Пользователь не авторизован".to_string())?;
        (secrets, token)
    };

    let client = official_client_with_secrets(secrets).await?;
    client.user_profile(&token).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn auth_update_profile(
    core: CoreState<'_>,
    req: UpdateProfileRequest,
) -> Result<UserInfo, String> {
    let (secrets, token) = {
        let core = lock(&core);
        let secrets = SecretStore::new(core.paths.secrets_file.clone());
        let token = secrets
            .get_named("vessel-user-session")
            .ok()
            .flatten()
            .ok_or_else(|| "Пользователь не авторизован".to_string())?;
        (secrets, token)
    };

    let client = official_client_with_secrets(secrets).await?;
    let updated = client
        .user_update_profile(&token, &req)
        .await
        .map_err(|e| e.to_string())?;

    {
        let mut core = lock(&core);
        if let AccountState::Authenticated { username, .. } = &mut core.account_state {
            *username = updated.username.clone();
        }
        let secrets = SecretStore::new(core.paths.secrets_file.clone());
        let _ = secrets.set_named("vessel-user-username", &updated.username);
    }

    Ok(updated)
}

#[tauri::command]
pub async fn auth_migrate_data(core: CoreState<'_>) -> Result<(), String> {
    let (secrets_file, local_library, local_playlists, local_history, local_artists) = {
        let core = lock(&core);
        (
            core.paths.secrets_file.clone(),
            core.storage
                .library_tracks()
                .unwrap_or_default()
                .into_iter()
                .filter(|t| !super::common::is_local_or_file_track(t))
                .collect::<Vec<_>>(),
            core.storage
                .list_playlists()
                .unwrap_or_default()
                .into_iter()
                .map(|mut p| {
                    p.tracks.retain(|t| !super::common::is_local_or_file_track(t));
                    p
                })
                .collect::<Vec<_>>(),
            core.storage
                .recent_history(100)
                .unwrap_or_default()
                .into_iter()
                .map(|h| h.track)
                .filter(|t| !super::common::is_local_or_file_track(t))
                .collect::<Vec<_>>(),
            core.storage.list_followed_artists().unwrap_or_default(),
        )
    };

    let secrets = SecretStore::new(secrets_file);
    let token = secrets
        .get_named("vessel-user-session")
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Нет активной сессии пользователя".to_string())?;

    let client = official_client_with_secrets(secrets).await?;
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

    let lib = client
        .user_library(&token)
        .await
        .map_err(|e| e.to_string())?;
    let pl = client
        .user_playlists(&token)
        .await
        .map_err(|e| e.to_string())?;
    let cloud_artists = client.user_followed_artists(&token).await.ok();

    {
        let mut core = lock(&core);
        let prev_app_playlists = core.app.playlists.clone();
        // Чисто очищаем гостевые данные перед записью объединённого облачного состояния
        clear_session_data(&mut core);
        core.migration_pending = false;
        let now = now_ms();
        for track in &lib.tracks {
            let _ = core.storage.like_track(track, now);
        }
        core.app.library = lib.tracks;
        let mut playlists = pl.playlists;
        for p in &mut playlists {
            enrich_playlist_metadata(p, &prev_app_playlists, &local_playlists);
            let _ = core.storage.save_playlist(p);
        }
        core.app.playlists = playlists;
        if let Some(artists) = cloud_artists {
            for a in artists.artists {
                let _ = core.storage.follow_artist(&a);
            }
        }
    }

    Ok(())
}

/// Пропуск миграции гостевых данных после входа/регистрации:
/// загружает облачные данные аккаунта и ТОЛЬКО после успеха очищает гостевую SQLite
/// (при обрыве сети локальные данные не теряются).
#[tauri::command]
pub async fn auth_skip_migration(core: CoreState<'_>) -> Result<(), String> {
    let (secrets, token) = {
        let mut core = lock(&core);
        if !core.account_state.is_authenticated() {
            core.migration_pending = false;
            return Ok(());
        }
        let secrets = SecretStore::new(core.paths.secrets_file.clone());
        let token = secrets
            .get_named("vessel-user-session")
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "Нет активной сессии пользователя".to_string())?;
        (secrets, token)
    };

    let client = official_client_with_secrets(secrets).await?;
    let lib = client
        .user_library(&token)
        .await
        .map_err(|e| format!("Не удалось загрузить библиотеку из облака: {e}"))?;
    let mut pl = client
        .user_playlists(&token)
        .await
        .map_err(|e| format!("Не удалось загрузить плейлисты из облака: {e}"))?;
    let cloud_artists = client
        .user_followed_artists(&token)
        .await
        .map_err(|e| format!("Не удалось загрузить подписки на артистов из облака: {e}"))?;

    {
        let mut core = lock(&core);
        clear_session_data(&mut core);
        core.migration_pending = false;
        let now = now_ms();
        for track in &lib.tracks {
            let _ = core.storage.like_track(track, now);
        }
        core.app.library = lib.tracks;
        for p in &mut pl.playlists {
            enrich_playlist_metadata(p, &[], &[]);
            let _ = core.storage.save_playlist(p);
        }
        core.app.playlists = pl.playlists;
        for a in cloud_artists.artists {
            let _ = core.storage.follow_artist(&a);
        }
    }

    Ok(())
}

#[derive(Serialize, Clone, Debug)]
pub struct CloudSyncResult {
    pub tracks_count: usize,
    pub playlists_count: usize,
}

#[tauri::command]
pub async fn auth_download_cloud_data(core: CoreState<'_>) -> Result<CloudSyncResult, String> {
    let (secrets, token) = {
        let core = lock(&core);
        let secrets = SecretStore::new(core.paths.secrets_file.clone());
        let token = secrets
            .get_named("vessel-user-session")
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "Нет активной сессии пользователя".to_string())?;
        (secrets, token)
    };

    let client = official_client_with_secrets(secrets).await?;
    let lib = client
        .user_library(&token)
        .await
        .map_err(|e| e.to_string())?;
    let pl = client
        .user_playlists(&token)
        .await
        .map_err(|e| e.to_string())?;

    let tracks_count = lib.tracks.len();
    let playlists_count = pl.playlists.len();

    {
        let mut core = lock(&core);
        let now = now_ms();
        for track in &lib.tracks {
            let _ = core.storage.like_track(track, now);
        }
        let local_db = core.storage.list_playlists().unwrap_or_default();
        let mut playlists = pl.playlists;
        for p in &mut playlists {
            enrich_playlist_metadata(p, &core.app.playlists, &local_db);
            let _ = core.storage.save_playlist(p);
        }
        core.app.library = lib.tracks;
        core.app.playlists = playlists;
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
    let (secrets, token) = {
        let core = lock(&core);
        if matches!(core.account_state, AccountState::Guest) {
            return Ok(vessel_core::protocol::UserSettingsResponse {
                settings: None,
                version: 0,
                updated_at_ms: 0,
            });
        }
        let secrets = SecretStore::new(core.paths.secrets_file.clone());
        let token = secrets
            .get_named("vessel-user-session")
            .ok()
            .flatten()
            .ok_or_else(|| "Пользователь не авторизован".to_string())?;
        (secrets, token)
    };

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
    let (secrets, token) = {
        let core = lock(&core);
        if matches!(core.account_state, AccountState::Guest) {
            return Err("Гостевой режим: сохранение в облако отключено".to_string());
        }
        let secrets = SecretStore::new(core.paths.secrets_file.clone());
        let token = secrets
            .get_named("vessel-user-session")
            .ok()
            .flatten()
            .ok_or_else(|| "Пользователь не авторизован".to_string())?;
        (secrets, token)
    };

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
    let (secrets, token_opt, is_guest) = {
        let core = lock(&core);
        let is_guest = matches!(core.account_state, AccountState::Guest);
        let secrets = SecretStore::new(core.paths.secrets_file.clone());
        let token = secrets.get_named("vessel-user-session").ok().flatten();
        (secrets, token, is_guest)
    };

    if is_guest || token_opt.is_none() {
        return Ok(vessel_core::protocol::UserSettingsResponse {
            settings: None,
            version: 0,
            updated_at_ms: 0,
        });
    }

    let token = token_opt.unwrap();
    let client = official_client_with_secrets(secrets).await?;

    let remote = client
        .user_settings(&token)
        .await
        .map_err(|e| e.to_string())?;

    if let Some(ref remote_settings) = remote.settings {
        // Сервер имеет настройки: применяем только разрешённые поля к core.config
        let mut core = lock(&core);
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
