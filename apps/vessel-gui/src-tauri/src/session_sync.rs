use std::sync::{Arc, Mutex};

use tauri::{AppHandle, Emitter};
use vessel_core::secrets::SecretStore;

use crate::{
    commands, community,
    driver::{driver_loop, is_probable_network_error},
    GuiCore,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SessionRestoreOutcome {
    Authenticated,
    Unauthorized,
    Offline,
    /// Восстановление устарело (пользователь переключил аккаунт или вышел во время гидратации).
    /// Не должно выставлять `server_offline = true` новому аккаунту.
    Stale,
}

use vessel_core::session_hydration::{
    apply_cloud_settings, build_telemetry_seed, hydrate_followed_artists,
    is_unauthorized_error_text, merge_and_persist_cloud_playlists,
};

pub(crate) async fn apply_unauthorized_cleanup(
    core_session: &Arc<Mutex<GuiCore>>,
    community: Option<&Arc<community::CommunityManager>>,
    app: Option<&AppHandle>,
) {
    if let Some(app_handle) = app {
        commands::providers::cleanup_all_login_webviews(app_handle);
    }
    if let Some(comm) = community {
        comm.notify_logout(app);
    }
    apply_unauthorized_cleanup_with_keyring(core_session, true).await;
}

async fn apply_unauthorized_cleanup_with_keyring(
    core_session: &Arc<Mutex<GuiCore>>,
    use_system_keyring: bool,
) {
    let (cleanup_gen, uid_from_state, account_state_was_restoring, storage, secrets_file) = {
        let mut core = core_session.lock().unwrap_or_else(|p| p.into_inner());
        let cleanup_gen = vessel_core::vault_sync::next_account_generation();
        let uid = match &core.account_state {
            vessel_core::user::AccountState::Authenticated { user_id, .. } => {
                Some(user_id.clone())
            }
            _ => None,
        };
        let was_restoring = matches!(core.account_state, vessel_core::user::AccountState::Restoring);
        core.account_state = vessel_core::user::AccountState::SignedOut;
        core.server_offline = false;
        core.migration_pending = false;
        core.config.reset_account_preferences();
        core.app.config_dirty = true;
        core.app.gui_reset_session();
        core.runtime.clear_playback_context();
        crate::image_proxy::clear_image_cache();
        core.runtime.reload_providers();
        core.invalidate_state();
        (
            cleanup_gen,
            uid,
            was_restoring,
            core.storage.clone(),
            core.paths.secrets_file.clone(),
        )
    };
    // Все операции SQLite и DPAPI/SecretStore выполняются строго вне `Mutex<GuiCore>` под
    // `with_vault_sync_blocking` + проверкой `cleanup_gen` (исключает стирание нового аккаунта при гонке).
    vessel_core::session_guard::with_vault_sync_blocking(move |guard| {
        if guard.current_generation() != cleanup_gen {
            return;
        }
        let secrets = if use_system_keyring {
            SecretStore::new(secrets_file)
        } else {
            SecretStore::file_only_isolated(secrets_file)
        };
        let uid = uid_from_state.or_else(|| {
            if account_state_was_restoring {
                secrets.get_named("vessel-user-id").ok().flatten()
            } else {
                None
            }
        });
        vessel_core::storage::flush_persist_worker(std::time::Duration::from_secs(3));
        if guard.current_generation() != cleanup_gen {
            return;
        }
        if let Err(err) = storage.clear_user_session_data() {
            vessel_core::dlog!("[session] unauthorized cleanup clear_user_session_data failed: {err}");
        }
        if let Err(err) = secrets.clear_user_auth_tokens() {
            vessel_core::dlog!("[session] unauthorized cleanup clear_user_auth_tokens failed: {err}");
        }
        if let Some(uid) = uid {
            vessel_core::vault_sync::clear_account_local_secrets_locked(guard, &uid, &secrets);
        }
    })
    .await;
}

/// Чистый снимок результата параллельной гидратации сессии (вынесено для unit-тестируемости).
#[derive(Default)]
struct HydratedPayload {
    user_id: String,
    username: String,
    lib_tracks: Option<Vec<vessel_core::model::TrackRef>>,
    cloud_playlists: Option<Vec<vessel_core::model::Playlist>>,
    cloud_settings: Option<vessel_core::protocol::SyncedUserSettings>,
    cloud_artists: Option<Vec<vessel_core::model::FollowedArtist>>,
}

/// Применяет уже загруженные и сохранённые в SQLite данные под коротким `Mutex<GuiCore>`.
async fn apply_hydrated_session(
    core_session: &Arc<Mutex<GuiCore>>,
    start_gen: u64,
    payload: HydratedPayload,
) -> Option<std::path::PathBuf> {
    apply_hydrated_session_with_keyring(core_session, start_gen, payload, true).await
}

async fn apply_hydrated_session_with_keyring(
    core_session: &Arc<Mutex<GuiCore>>,
    start_gen: u64,
    payload: HydratedPayload,
    use_system_keyring: bool,
) -> Option<std::path::PathBuf> {
    if vessel_core::vault_sync::current_account_generation() != start_gen {
        return None;
    }
    let (storage, existing_playlists, secrets_file) = {
        let core = core_session.lock().unwrap_or_else(|p| p.into_inner());
        (
            core.storage.clone(),
            core.app.playlists.clone(),
            core.paths.secrets_file.clone(),
        )
    };

    // Сохраняем секреты и тяжёлые SQLite-миграции плейлистов/артистов/избранного вне `Mutex<GuiCore>`
    // в `spawn_blocking`, проверяя `account_generation` ВНУТРИ сериализованного блока до любой записи.
    let user_id_for_io = payload.user_id.clone();
    let username_for_io = payload.username.clone();
    let cloud_playlists = payload.cloud_playlists;
    let cloud_artists = payload.cloud_artists;
    let cloud_lib_tracks = payload.lib_tracks;
    let secrets_file_for_io = secrets_file.clone();
    let io_res = vessel_core::session_guard::with_vault_sync_blocking(move |guard| {
        if guard.current_generation() != start_gen {
            return None;
        }
        let secrets = if use_system_keyring {
            SecretStore::new(secrets_file_for_io)
        } else {
            SecretStore::file_only_isolated(secrets_file_for_io)
        };
        let _ = secrets.set_named("vessel-user-username", &username_for_io);
        let _ = secrets.set_named("vessel-user-id", &user_id_for_io);
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let synced_lib = cloud_lib_tracks.map(|tracks| {
            storage
                .sync_library_from_cloud_if_gen(start_gen, &tracks, now_ms)
                .ok()
                .flatten()
                .unwrap_or(tracks)
        });
        let merged = cloud_playlists.map(|pl| {
            merge_and_persist_cloud_playlists(pl, &existing_playlists, &storage)
        });
        if let Some(artists) = cloud_artists {
            hydrate_followed_artists(&user_id_for_io, artists, &storage);
        }
        Some((synced_lib, merged))
    })
    .await;
    let Some((synced_library, merged_playlists)) = io_res else {
        return None;
    };

    let mut core = core_session.lock().unwrap_or_else(|p| p.into_inner());
    if vessel_core::vault_sync::current_account_generation() != start_gen {
        return None;
    }
    core.account_state = vessel_core::user::AccountState::Authenticated {
        username: payload.username,
        user_id: payload.user_id,
    };
    core.server_offline = false;
    if let Some(s) = payload.cloud_settings {
        apply_cloud_settings(&mut core.config, s);
        core.app.config_dirty = true;
    }
    if let Some(tracks) = synced_library {
        core.app.library = tracks;
    }
    if let Some(playlists) = merged_playlists {
        core.app.playlists = playlists;
    }
    core.runtime.reload_providers();
    core.invalidate_state();
    Some(secrets_file)
}

/// Доотправляет недосинхронизированные чанки импорта избранного (`pending_library_imports`)
/// в облако ДО гидратации `GET /api/v1/user/library`, чтобы обрыв сети во время импорта
/// никогда не приводил к потере лайков после перезапуска.
pub(crate) async fn drain_pending_library_imports(
    storage: &vessel_core::storage::Storage,
    client: &vessel_core::remote::ServerClient,
    token: &str,
    user_id: &str,
    start_gen: u64,
) {
    let chunk_max = vessel_core::protocol::USER_LIBRARY_IMPORT_CHUNK_MAX;
    for _ in 0..50 {
        if vessel_core::vault_sync::current_account_generation() != start_gen {
            return;
        }
        let storage_read = storage.clone();
        let uid_read = user_id.to_string();
        let pending = match tokio::task::spawn_blocking(move || {
            storage_read.list_pending_library_imports(&uid_read, chunk_max)
        })
        .await
        {
            Ok(Ok(rows)) => rows,
            _ => return,
        };
        if pending.is_empty() {
            return;
        }
        let base_liked_at_ms = pending.first().map(|(_, _, ts)| *ts);
        let keys: Vec<String> = pending.iter().map(|(k, _, _)| k.clone()).collect();
        let tracks: Vec<vessel_core::model::TrackRef> =
            pending.into_iter().map(|(_, t, _)| t).collect();
        let req = vessel_core::protocol::ImportLibraryRequest {
            tracks,
            base_liked_at_ms,
        };
        match client.user_library_import(token, &req).await {
            Ok(_) => {
                if vessel_core::vault_sync::current_account_generation() != start_gen {
                    return;
                }
                let storage_del = storage.clone();
                let uid_del = user_id.to_string();
                let _ = vessel_core::storage::run_persist_job_async(move || {
                    storage_del.remove_pending_library_imports_if_gen(start_gen, &uid_del, &keys)
                })
                .await;
            }
            Err(err) => {
                vessel_core::dlog!("[session] drain_pending_library_imports failed: {err}");
                return;
            }
        }
    }
}

async fn restore_and_hydrate_session(
    core_session: &Arc<Mutex<GuiCore>>,
    token: &str,
    start_gen: u64,
) -> SessionRestoreOutcome {
    if vessel_core::vault_sync::current_account_generation() != start_gen {
        return SessionRestoreOutcome::Stale;
    }
    let secrets_file_init = {
        let core = core_session.lock().unwrap_or_else(|p| p.into_inner());
        core.paths.secrets_file.clone()
    };
    let client =
        match commands::official_client_with_secrets(SecretStore::new(secrets_file_init)).await {
            Ok(c) => c.with_account_generation(start_gen),
            Err(e) => {
                vessel_core::dlog!("[vessel] official_client_with_secrets failed: {e}");
                if vessel_core::vault_sync::current_account_generation() != start_gen {
                    return SessionRestoreOutcome::Stale;
                }
                return SessionRestoreOutcome::Offline;
            }
        };
    restore_and_hydrate_session_with_client(core_session, &client, token, start_gen).await
}

async fn restore_and_hydrate_session_with_client(
    core_session: &Arc<Mutex<GuiCore>>,
    client: &vessel_core::remote::ServerClient,
    token: &str,
    start_gen: u64,
) -> SessionRestoreOutcome {
    match client.auth_session(token).await {
        Ok(session_resp) => {
            // Сначала доотправляем недосинхронизированные импорты избранного, чтобы облачный снимок их уже содержал.
            let storage_for_drain = {
                let core = core_session.lock().unwrap_or_else(|p| p.into_inner());
                core.storage.clone()
            };
            drain_pending_library_imports(
                &storage_for_drain,
                client,
                token,
                &session_resp.user.id,
                start_gen,
            )
            .await;
            if vessel_core::vault_sync::current_account_generation() != start_gen {
                vessel_core::dlog!("[vessel] dropping stale session restore after pending library drain");
                return SessionRestoreOutcome::Stale;
            }
            // 4 независимых запроса гидратации выполняются параллельно через `tokio::join!`.
            let (lib_res, pl_res, settings_res, artists_res) = tokio::join!(
                client.user_library(token),
                client.user_playlists(token),
                client.user_settings(token),
                client.user_followed_artists(token),
            );
            if vessel_core::vault_sync::current_account_generation() != start_gen {
                vessel_core::dlog!("[vessel] dropping stale session restore after account switch");
                return SessionRestoreOutcome::Stale;
            }
            let payload = HydratedPayload {
                user_id: session_resp.user.id.clone(),
                username: session_resp.user.username,
                lib_tracks: lib_res.ok().map(|r| r.tracks),
                cloud_playlists: pl_res.ok().map(|r| r.playlists),
                cloud_settings: settings_res.ok().and_then(|r| r.settings),
                cloud_artists: artists_res.ok().map(|r| r.artists),
            };
            let Some(secrets_file) = apply_hydrated_session(core_session, start_gen, payload).await
            else {
                return SessionRestoreOutcome::Stale;
            };

            // Переиспользуем `start_gen`, чтобы не отменять свежие persist-задачи
            // лишним инкрементом `next_account_generation()`.
            let secrets = SecretStore::new(secrets_file);
            let _ = vessel_core::vault_sync::sync_credentials_on_login(
                &client,
                token,
                &session_resp.user.id,
                start_gen,
                &secrets,
            )
            .await;
            SessionRestoreOutcome::Authenticated
        }
        Err(err) => {
            if vessel_core::vault_sync::current_account_generation() != start_gen {
                vessel_core::dlog!(
                    "[vessel] dropping stale session restore error after account switch: {err}"
                );
                return SessionRestoreOutcome::Stale;
            }
            let err_str = err.to_string();
            vessel_core::dlog!("[vessel] session restore failed: {err}");
            if is_unauthorized_error_text(&err_str) {
                SessionRestoreOutcome::Unauthorized
            } else {
                SessionRestoreOutcome::Offline
            }
        }
    }
}

async fn flush_telemetry_once(core: &Arc<Mutex<GuiCore>>) -> Result<(), String> {
    // Предотвращаем одновременную отправку одного и того же батча двумя флашерами
    // (периодический таймер + server-reconnected health probe).
    static FLUSH_LOCK: std::sync::OnceLock<tokio::sync::Mutex<()>> = std::sync::OnceLock::new();
    let Ok(_flush_guard) = FLUSH_LOCK
        .get_or_init(|| tokio::sync::Mutex::new(()))
        .try_lock()
    else {
        return Ok(());
    };
    let (start_gen, storage, secrets_file, identity_scope, excluded_ids, is_authenticated) = {
        let core = core.lock().unwrap_or_else(|p| p.into_inner());
        if core.migration_pending || core.server_offline || !core.account_state.is_authenticated() {
            return Ok(());
        }
        let acct_gen = vessel_core::vault_sync::current_account_generation();
        let is_auth = core.account_state.is_authenticated();
        let scope = match &core.account_state {
            vessel_core::user::AccountState::Authenticated { user_id, .. } => {
                format!("user:{user_id}")
            }
            _ => "signed_out".to_string(),
        };
        (
            acct_gen,
            core.storage.clone(),
            core.paths.secrets_file.clone(),
            scope,
            core.config.excluded_recommendation_playlist_ids.clone(),
            is_auth,
        )
    };

    let seed_key = format!("seed_sent:{identity_scope}");
    let storage_for_prep = storage.clone();
    let seed_key_for_prep = seed_key.clone();
    let mut pending_seed = tokio::task::spawn_blocking(move || {
        if vessel_core::vault_sync::current_account_generation() != start_gen {
            return None;
        }
        let need_seed = is_authenticated
            && storage_for_prep
                .get_telemetry_meta(&seed_key_for_prep)
                .ok()
                .flatten()
                .is_none();
        if need_seed {
            build_telemetry_seed(&storage_for_prep, &excluded_ids)
        } else {
            None
        }
    })
    .await
    .ok()
    .flatten();

    if vessel_core::vault_sync::current_account_generation() != start_gen {
        return Ok(());
    }
    let secrets = SecretStore::new(secrets_file);
    let client = commands::official_client_with_secrets(secrets)
        .await?
        .with_account_generation(start_gen);

    for _ in 0..5 {
        if vessel_core::vault_sync::current_account_generation() != start_gen {
            break;
        }
        let storage_for_peek = storage.clone();
        let batch = tokio::task::spawn_blocking(move || storage_for_peek.peek_telemetry_batch(50))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        if vessel_core::vault_sync::current_account_generation() != start_gen {
            break;
        }
        if batch.is_empty() && pending_seed.is_none() {
            break;
        }
        let ids: Vec<i64> = batch.iter().map(|(id, _)| *id).collect();
        let events: Vec<_> = batch
            .into_iter()
            .map(|(_, ev)| ev)
            .filter(|ev| !commands::common::is_local_or_file_track(&ev.track))
            .collect();
        let sending_seed = pending_seed.take();
        if events.is_empty() && sending_seed.is_none() {
            let storage_for_ack = storage.clone();
            let remaining = tokio::task::spawn_blocking(move || {
                if vessel_core::vault_sync::current_account_generation() != start_gen {
                    return 0;
                }
                if !ids.is_empty() {
                    let _ = storage_for_ack.ack_telemetry_ids(&ids);
                }
                storage_for_ack.pending_telemetry_count().unwrap_or(0)
            })
            .await
            .unwrap_or(0);
            if remaining == 0 {
                break;
            }
            continue;
        }
        let req = vessel_core::protocol::TelemetryBatchRequest {
            events,
            seed: sending_seed.clone(),
        };

        match client.send_telemetry_batch(&req).await {
            Ok(_) => {
                let storage_for_ack = storage.clone();
                let seed_key_ack = seed_key.clone();
                let had_seed = sending_seed.is_some();
                let remaining = tokio::task::spawn_blocking(move || {
                    if vessel_core::vault_sync::current_account_generation() != start_gen {
                        return 0;
                    }
                    if !ids.is_empty() {
                        let _ = storage_for_ack.ack_telemetry_ids(&ids);
                    }
                    if had_seed {
                        let _ = storage_for_ack.set_telemetry_meta(&seed_key_ack, "1");
                    }
                    storage_for_ack.pending_telemetry_count().unwrap_or(0)
                })
                .await
                .unwrap_or(0);
                if remaining == 0 {
                    break;
                }
            }
            Err(err) => {
                if vessel_core::vault_sync::current_account_generation() != start_gen {
                    return Ok(());
                }
                if !ids.is_empty() {
                    let now_ms = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_millis().min(i64::MAX as u128) as i64)
                        .unwrap_or_default();
                    let storage_for_fail = storage.clone();
                    let _ = tokio::task::spawn_blocking(move || {
                        if vessel_core::vault_sync::current_account_generation() == start_gen {
                            let _ = storage_for_fail.fail_telemetry_ids(&ids, now_ms);
                        }
                    })
                    .await;
                }
                let err_str = err.to_string();
                if is_probable_network_error(&err_str) && !client.health_check().await {
                    let mut core_g = core.lock().unwrap_or_else(|p| p.into_inner());
                    if vessel_core::vault_sync::current_account_generation() == start_gen
                        && core_g.account_state.is_authenticated()
                        && !core_g.server_offline
                    {
                        core_g.server_offline = true;
                        core_g.invalidate_state();
                    }
                }
                return Err(err_str);
            }
        }
    }

    Ok(())
}

static BACKGROUND_SHUTDOWN_TX: std::sync::OnceLock<tokio::sync::watch::Sender<bool>> =
    std::sync::OnceLock::new();

pub(crate) fn background_shutdown_tx() -> &'static tokio::sync::watch::Sender<bool> {
    BACKGROUND_SHUTDOWN_TX.get_or_init(|| tokio::sync::watch::channel(false).0)
}

static DRIVER_THREAD_HANDLE: std::sync::OnceLock<Mutex<Option<std::thread::JoinHandle<()>>>> =
    std::sync::OnceLock::new();

pub(crate) fn join_driver_thread() {
    if let Some(slot) = DRIVER_THREAD_HANDLE.get() {
        if let Some(handle) = slot.lock().unwrap_or_else(|p| p.into_inner()).take() {
            let _ = handle.join();
        }
    }
}

pub(crate) fn request_background_shutdown() {
    let _ = background_shutdown_tx().send(true);
}

pub(crate) fn spawn_background_workers(
    app_handle: AppHandle,
    core: Arc<Mutex<GuiCore>>,
    community_mgr_bg: Arc<community::CommunityManager>,
) {
    let shutdown_rx = background_shutdown_tx().subscribe();
    let core_session = Arc::clone(&core);
    let community_session = Arc::clone(&community_mgr_bg);
    let app_session = app_handle.clone();
    tauri::async_runtime::spawn(async move {
        let startup_gen = vessel_core::vault_sync::current_account_generation();
        let secrets_file = {
            let core = core_session.lock().unwrap_or_else(|p| p.into_inner());
            core.paths.secrets_file.clone()
        };
        let token_opt = tokio::task::spawn_blocking(move || {
            let secrets = SecretStore::new(secrets_file);
            secrets.get_named("vessel-user-session").ok().flatten()
        })
        .await
        .ok()
        .flatten();

        if vessel_core::vault_sync::current_account_generation() != startup_gen {
            return;
        }
        if let Some(token) = token_opt {
            match restore_and_hydrate_session(&core_session, &token, startup_gen).await {
                SessionRestoreOutcome::Authenticated | SessionRestoreOutcome::Stale => {}
                SessionRestoreOutcome::Unauthorized => {
                    if vessel_core::vault_sync::current_account_generation() == startup_gen {
                        apply_unauthorized_cleanup(
                            &core_session,
                            Some(&community_session),
                            Some(&app_session),
                        )
                        .await;
                    }
                }
                SessionRestoreOutcome::Offline => {
                    let mut core = core_session.lock().unwrap_or_else(|p| p.into_inner());
                    if vessel_core::vault_sync::current_account_generation() == startup_gen {
                        core.server_offline = true;
                        core.invalidate_state();
                    }
                }
            }
        }
    });

    let core_health = Arc::clone(&core);
    let app_health = app_handle.clone();
    let community_health = Arc::clone(&community_mgr_bg);
    let mut health_shutdown = shutdown_rx.clone();
    tauri::async_runtime::spawn(async move {
        let mut ticker = tokio::time::interval(std::time::Duration::from_secs(15));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        ticker.tick().await;
        loop {
            tokio::select! {
                _ = ticker.tick() => {}
                _ = health_shutdown.changed() => break,
            }
            let probe_gen = vessel_core::vault_sync::current_account_generation();
            let (should_probe, secrets_file) = {
                let core = core_health.lock().unwrap_or_else(|p| p.into_inner());
                let should_probe = core.server_offline
                    || matches!(
                        core.account_state,
                        vessel_core::user::AccountState::Restoring
                    );
                (should_probe, core.paths.secrets_file.clone())
            };
            if !should_probe {
                continue;
            }
            let _ = vessel_core::config::resolve_best_official_server_url().await;
            let Ok(client) = commands::official_client_async().await else {
                continue;
            };
            if !client.health_check().await {
                continue;
            }
            if vessel_core::vault_sync::current_account_generation() != probe_gen {
                continue;
            }
            let token_opt = tokio::task::spawn_blocking(move || {
                let secrets = SecretStore::new(secrets_file);
                secrets.get_named("vessel-user-session").ok().flatten()
            })
            .await
            .ok()
            .flatten();
            let Some(token) = token_opt else {
                if vessel_core::vault_sync::current_account_generation() == probe_gen {
                    apply_unauthorized_cleanup(
                        &core_health,
                        Some(&community_health),
                        Some(&app_health),
                    )
                    .await;
                }
                continue;
            };
            if vessel_core::vault_sync::current_account_generation() != probe_gen {
                continue;
            }
            match restore_and_hydrate_session(&core_health, &token, probe_gen).await {
                SessionRestoreOutcome::Authenticated => {
                    let _ = app_health.emit_to("main", "server-reconnected", ());
                    let _ = flush_telemetry_once(&core_health).await;
                }
                SessionRestoreOutcome::Unauthorized => {
                    if vessel_core::vault_sync::current_account_generation() == probe_gen {
                        apply_unauthorized_cleanup(
                            &core_health,
                            Some(&community_health),
                            Some(&app_health),
                        )
                        .await;
                    }
                }
                SessionRestoreOutcome::Offline | SessionRestoreOutcome::Stale => {}
            }
        }
    });

    let core_telemetry = Arc::clone(&core);
    let mut telemetry_shutdown = shutdown_rx.clone();
    tauri::async_runtime::spawn(async move {
        tokio::select! {
            _ = tokio::time::sleep(std::time::Duration::from_secs(6)) => {}
            _ = telemetry_shutdown.changed() => return,
        }
        let _ = flush_telemetry_once(&core_telemetry).await;
        let mut ticker = tokio::time::interval(std::time::Duration::from_secs(20));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                _ = ticker.tick() => {}
                _ = telemetry_shutdown.changed() => break,
            }
            let _ = flush_telemetry_once(&core_telemetry).await;
        }
    });

    let core_comm = Arc::clone(&core);
    let mgr_comm = Arc::clone(&community_mgr_bg);
    let app_comm = app_handle.clone();
    let comm_shutdown = shutdown_rx;
    tauri::async_runtime::spawn(async move {
        community::run_community_background_loop(core_comm, mgr_comm, app_comm, comm_shutdown)
            .await;
    });

    let handle = std::thread::Builder::new()
        .name("vessel-driver".to_string())
        .spawn(move || {
            let _guard = tauri::async_runtime::handle().inner().enter();
            driver_loop(core, community_mgr_bg, app_handle);
        })
        .expect("spawn vessel-driver thread");
    let slot = DRIVER_THREAD_HANDLE.get_or_init(|| Mutex::new(None));
    *slot.lock().unwrap_or_else(|p| p.into_inner()) = Some(handle);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;
    use vessel_core::{
        app::App,
        config::{AppConfig, AppPaths},
        model::{PlaybackCapability, ProviderKind, TrackOrigin, TrackRef},
        runtime::Runtime,
        user::{AccountState, UserManager},
    };

    struct TempTestDir(std::path::PathBuf);
    impl TempTestDir {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!("vessel-sync-test-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }
        fn path(&self) -> &std::path::Path {
            &self.0
        }
    }
    impl Drop for TempTestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn test_core_arc() -> (TempTestDir, Arc<Mutex<GuiCore>>) {
        let tmp = TempTestDir::new();
        let paths = AppPaths::from_roots(
            tmp.path().join("config"),
            tmp.path().join("data"),
            tmp.path().join("cache"),
        );
        paths.ensure().unwrap();
        let config = AppConfig::default();
        let users = UserManager::open(tmp.path().join("users"), 500, None).unwrap();
        let storage = users.storage().clone();
        let app = App::load(&storage, &config).unwrap();
        let secrets = SecretStore::file_only_isolated(paths.secrets_file.clone());
        let runtime = Runtime::new(&config, &secrets, storage.clone());
        let core = GuiCore {
            app,
            runtime,
            config,
            paths,
            storage,
            users,
            needs_user_selection: false,
            account_state: AccountState::SignedOut,
            server_offline: false,
            migration_pending: false,
            slice_hashes: crate::driver::StateSliceHashes::default(),
            session_revision: 1,
            state_seq: 1,
            signal: Arc::new(crate::driver::DriverSignal::new()),
            last_progress_at: Instant::now(),
            cached_history: Mutex::new((0, Vec::new())),
        };
        (tmp, Arc::new(Mutex::new(core)))
    }

    #[tokio::test]
    async fn b6_session_sync_hydrates_and_drops_stale_generation() {
        let (_tmp, core) = test_core_arc();
        let start_gen = vessel_core::vault_sync::next_account_generation();
        let track = TrackRef {
            provider: ProviderKind::Deezer,
            id: "dz1".into(),
            title: "Hydrated".into(),
            artists: vec!["A".into()],
            duration_ms: Some(100_000),
            artwork_url: None,
            web_url: url::Url::parse("https://www.deezer.com/track/1").unwrap(),
            capability: PlaybackCapability::Full,
            genres: Vec::new(),
            explicit: false,
            drm: false,
            isrc: None,
            origin: TrackOrigin::Original,
            album_url: None,
            album_title: None,
            artist_ids: Vec::new(),
            play_count: None,
        };

        // Устаревшее поколение отклоняется без изменения состояния (изолированно от OS keyring).
        let stale = apply_hydrated_session_with_keyring(
            &core,
            start_gen.saturating_sub(1),
            HydratedPayload {
                user_id: "u_stale".into(),
                username: "stale".into(),
                lib_tracks: Some(vec![track.clone()]),
                ..HydratedPayload::default()
            },
            false,
        )
        .await;
        assert!(stale.is_none());
        assert!(matches!(
            core.lock().unwrap().account_state,
            AccountState::SignedOut
        ));

        // Актуальное поколение применяет профиль и библиотеку и будит driver_loop.
        let ok = apply_hydrated_session_with_keyring(
            &core,
            start_gen,
            HydratedPayload {
                user_id: "u_ok".into(),
                username: "alice".into(),
                lib_tracks: Some(vec![track]),
                ..HydratedPayload::default()
            },
            false,
        )
        .await;
        assert!(ok.is_some());
        {
            let g = core.lock().unwrap();
            assert!(matches!(
                &g.account_state,
                AccountState::Authenticated { user_id, .. } if user_id == "u_ok"
            ));
            assert_eq!(g.app.library.len(), 1);
            assert!(g.signal.take_dirty());
        }

        // Unauthorized cleanup сбрасывает аккаунт и сессию вне writer-мьютекса (без касания OS keyring).
        apply_unauthorized_cleanup_with_keyring(&core, false).await;
        let g = core.lock().unwrap();
        assert!(matches!(g.account_state, AccountState::SignedOut));
        assert!(g.app.library.is_empty());
    }

    #[tokio::test]
    async fn c4_stale_hydration_does_not_write_secrets_or_flip_server_offline() {
        let (_tmp, core) = test_core_arc();
        let secrets_file = core.lock().unwrap().paths.secrets_file.clone();
        let current_gen = vessel_core::vault_sync::next_account_generation();

        // Устаревшая гидратация (start_gen != current_gen) не должна записывать
        // vessel-user-id / vessel-user-username на диск и не должна выставлять server_offline.
        let res = apply_hydrated_session_with_keyring(
            &core,
            current_gen.saturating_sub(1),
            HydratedPayload {
                user_id: "u_old_ghost".into(),
                username: "ghost".into(),
                ..HydratedPayload::default()
            },
            false,
        )
        .await;
        assert!(res.is_none());
        assert_ne!(SessionRestoreOutcome::Stale, SessionRestoreOutcome::Offline);

        let secrets = SecretStore::file_only_isolated(secrets_file);
        assert_eq!(secrets.get_named("vessel-user-id").unwrap(), None);
        assert_eq!(secrets.get_named("vessel-user-username").unwrap(), None);
        assert!(!core.lock().unwrap().server_offline);
    }

    #[tokio::test]
    async fn d1_unauthorized_cleanup_does_not_deadlock_and_bumps_generation() {
        let (_tmp, core) = test_core_arc();
        let secrets_file = core.lock().unwrap().paths.secrets_file.clone();
        let secrets = SecretStore::file_only_isolated(secrets_file);
        secrets
            .set_named("vessel-user-session", "vsl_acc_old")
            .unwrap();
        secrets.set_named("vessel-user-id", "u_deadlock").unwrap();
        {
            let mut g = core.lock().unwrap();
            g.account_state = AccountState::Authenticated {
                username: "alice".into(),
                user_id: "u_deadlock".into(),
            };
        }
        let gen_before = vessel_core::vault_sync::current_account_generation();
        tokio::time::timeout(
            std::time::Duration::from_secs(2),
            apply_unauthorized_cleanup_with_keyring(&core, false),
        )
        .await
        .expect("apply_unauthorized_cleanup_with_keyring must NOT deadlock");

        assert!(vessel_core::vault_sync::current_account_generation() > gen_before);
        assert!(matches!(
            core.lock().unwrap().account_state,
            AccountState::SignedOut
        ));
        assert_eq!(secrets.get_named("vessel-user-session").unwrap(), None);
    }

    #[tokio::test]
    async fn d1_restore_session_err_branch_returns_stale_after_account_switch() {
        let (_tmp, core) = test_core_arc();
        let start_gen = vessel_core::vault_sync::next_account_generation();

        // Переключаем поколение до завершения запроса (имитируем логин User B пока висит запрос User A).
        let _new_gen = vessel_core::vault_sync::next_account_generation();

        // Указываем закрытый локальный порт, чтобы `client.auth_session` гарантированно вернул Err.
        let secrets_file = core.lock().unwrap().paths.secrets_file.clone();
        let secrets = SecretStore::file_only_isolated(secrets_file);
        let client = vessel_core::remote::ServerClient::official_with_secrets(
            "http://127.0.0.1:1",
            "",
            Some(secrets),
        )
        .unwrap();

        let outcome =
            restore_and_hydrate_session_with_client(&core, &client, "vsl_acc_stale", start_gen)
                .await;
        assert_eq!(
            outcome,
            SessionRestoreOutcome::Stale,
            "Err-ветка restore_and_hydrate_session после смены аккаунта обязана возвращать Stale, а не Unauthorized/Offline"
        );
    }
}
