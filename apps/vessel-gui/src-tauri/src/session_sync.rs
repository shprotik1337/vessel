use std::sync::{Arc, Mutex};

use tauri::{AppHandle, Emitter};
use vessel_core::secrets::SecretStore;

use crate::{
    commands, community,
    driver::{driver_loop, is_probable_network_error},
    GuiCore,
};

enum SessionRestoreOutcome {
    Authenticated,
    Unauthorized,
    Offline,
}

fn is_unauthorized_error_text(err_str: &str) -> bool {
    err_str.contains("401")
        || err_str.contains("неавторизован")
        || err_str.contains("Unauthorized")
        || err_str.contains("Требуется вход в аккаунт")
        || err_str.contains("Сессия недействительна")
}

async fn apply_unauthorized_cleanup(core_session: &Arc<Mutex<GuiCore>>) {
    let (uid, secrets_file) = {
        let mut core = core_session.lock().unwrap_or_else(|p| p.into_inner());
        let secrets = SecretStore::new(core.paths.secrets_file.clone());
        let uid = match &core.account_state {
            vessel_core::user::AccountState::Authenticated { user_id, .. } => {
                Some(user_id.clone())
            }
            vessel_core::user::AccountState::Restoring => {
                secrets.get_named("vessel-user-id").ok().flatten()
            }
            vessel_core::user::AccountState::SignedOut => None,
        };
        core.account_state = vessel_core::user::AccountState::SignedOut;
        core.server_offline = false;
        core.app.gui_reset_session();
        let _ = core.storage.clear_user_session_data();
        core.runtime.reload_providers();
        core.last_state_hash = 0;
        (uid, core.paths.secrets_file.clone())
    };
    let secrets = SecretStore::new(secrets_file);
    secrets.clear_user_auth_tokens();
    if let Some(uid) = uid {
        vessel_core::vault_sync::clear_account_local_secrets(&uid, &secrets);
    }
}

async fn restore_and_hydrate_session(
    core_session: &Arc<Mutex<GuiCore>>,
    token: &str,
) -> SessionRestoreOutcome {
    let secrets_file_init = {
        let core = core_session.lock().unwrap_or_else(|p| p.into_inner());
        core.paths.secrets_file.clone()
    };
    let client =
        match commands::official_client_with_secrets(SecretStore::new(secrets_file_init)).await {
            Ok(c) => c,
            Err(e) => {
                vessel_core::dlog!("[vessel] official_client_with_secrets failed: {e}");
                return SessionRestoreOutcome::Offline;
            }
        };
    match client.auth_session(token).await {
        Ok(session_resp) => {
            let lib = client.user_library(token).await.ok();
            let pl = client.user_playlists(token).await.ok();
            let cloud_settings = client.user_settings(token).await.ok();
            let cloud_artists = client.user_followed_artists(token).await.ok();
            let secrets_file = {
                let mut core = core_session.lock().unwrap_or_else(|p| p.into_inner());
                let secrets = SecretStore::new(core.paths.secrets_file.clone());
                let _ = secrets.set_named("vessel-user-username", &session_resp.user.username);
                let _ = secrets.set_named("vessel-user-id", &session_resp.user.id);
                core.account_state = vessel_core::user::AccountState::Authenticated {
                    username: session_resp.user.username,
                    user_id: session_resp.user.id.clone(),
                };
                core.server_offline = false;
                if let Some(cs) = cloud_settings {
                    if let Some(s) = cs.settings {
                        if let Some(lang) = s.language {
                            core.config.language = lang;
                        }
                        if let Some(theme) = s.theme {
                            core.config.theme = theme;
                        }
                        if let Some(rec) = s.recommendation_providers {
                            core.config.recommendation_providers = Some(rec);
                        }
                        if let Some(incl) = s.include_playlists_in_recommendations {
                            core.config.include_playlists_in_recommendations = incl;
                        }
                        if let Some(excl) = s.excluded_recommendation_playlist_ids {
                            core.config.excluded_recommendation_playlist_ids = excl;
                        }
                        if let Some(hist) = s.history_limit {
                            core.config.history_limit = hist.clamp(500, 10_000);
                        }
                        core.app.config_dirty = true;
                    }
                }
                if let Some(lib) = lib {
                    core.app.library = lib.tracks;
                }
                if let Some(mut pl) = pl {
                    let local_db = core.storage.list_playlists().unwrap_or_default();
                    for p in &mut pl.playlists {
                        let is_album_from_url = p
                            .source_url
                            .as_ref()
                            .map(|u| {
                                let s = u.as_str().to_lowercase();
                                s.contains("/album/")
                                    || s.contains("spotify:album:")
                                    || s.contains("browse/mpre")
                            })
                            .unwrap_or(false);
                        let is_album_from_local = core
                            .app
                            .playlists
                            .iter()
                            .find(|local| local.id == p.id)
                            .map(|local| local.is_album)
                            .unwrap_or(false);
                        let is_album_from_db = local_db
                            .iter()
                            .find(|stored| stored.id == p.id)
                            .map(|stored| stored.is_album)
                            .unwrap_or(false);
                        if is_album_from_url || is_album_from_local || is_album_from_db {
                            p.is_album = true;
                        }
                        if p.artist_name.is_none() {
                            if let Some(local) = core.app.playlists.iter().find(|l| l.id == p.id) {
                                p.artist_name = local.artist_name.clone();
                            } else if let Some(stored) = local_db.iter().find(|s| s.id == p.id) {
                                p.artist_name = stored.artist_name.clone();
                            }
                        }
                        let _ = core.storage.save_playlist(p);
                    }
                    core.app.playlists = pl.playlists;
                }
                if let Some(artists) = cloud_artists {
                    let pending_del = core
                        .storage
                        .list_pending_artist_deletions(&session_resp.user.id)
                        .unwrap_or_default();
                    for a in artists.artists {
                        let prov_str = a.provider.as_str();
                        let is_deleted = pending_del.iter().any(|(p, id)| {
                            (p == prov_str || p == &format!("{:?}", a.provider).to_lowercase())
                                && id == &a.id
                        });
                        if !is_deleted {
                            let _ = core.storage.follow_artist(&a);
                        }
                    }
                }
                core.runtime.reload_providers();
                core.last_state_hash = 0;
                core.paths.secrets_file.clone()
            };

            let secrets = SecretStore::new(secrets_file);
            let gen = vessel_core::vault_sync::next_account_generation();
            let _ = vessel_core::vault_sync::sync_credentials_on_login(
                &client,
                token,
                &session_resp.user.id,
                gen,
                &secrets,
            )
            .await;
            SessionRestoreOutcome::Authenticated
        }
        Err(err) => {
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
    let (storage, secrets_file, identity_scope, excluded_ids, is_authenticated) = {
        let core = core.lock().unwrap_or_else(|p| p.into_inner());
        if core.migration_pending || core.server_offline || !core.account_state.is_authenticated() {
            return Ok(());
        }
        let is_auth = core.account_state.is_authenticated();
        let scope = match &core.account_state {
            vessel_core::user::AccountState::Authenticated { user_id, .. } => {
                format!("user:{user_id}")
            }
            _ => "signed_out".to_string(),
        };
        (
            core.storage.clone(),
            core.paths.secrets_file.clone(),
            scope,
            core.config.excluded_recommendation_playlist_ids.clone(),
            is_auth,
        )
    };

    let seed_key = format!("seed_sent:{identity_scope}");
    let need_seed = is_authenticated
        && storage
            .get_telemetry_meta(&seed_key)
            .ok()
            .flatten()
            .is_none();

    let mut pending_seed = if need_seed {
        let liked = storage.library_tracks().unwrap_or_default();
        let playlists = storage.list_playlists().unwrap_or_default();
        let followed = storage.list_followed_artists().unwrap_or_default();
        let mut seen_keys = std::collections::HashSet::new();
        let mut pl_tracks = Vec::new();
        for pl in playlists {
            if excluded_ids.iter().any(|id| id == &pl.id.to_string()) {
                continue;
            }
            for tr in pl.tracks {
                if commands::common::is_local_or_file_track(&tr) {
                    continue;
                }
                if seen_keys.insert(tr.canonical_key()) {
                    pl_tracks.push(tr);
                    if pl_tracks.len() >= 150 {
                        break;
                    }
                }
            }
            if pl_tracks.len() >= 150 {
                break;
            }
        }
        let liked_slice: Vec<_> = liked
            .into_iter()
            .filter(|t| !commands::common::is_local_or_file_track(t))
            .take(200)
            .collect();
        let followed_names: Vec<String> = followed.into_iter().take(100).map(|a| a.name).collect();
        if liked_slice.is_empty() && pl_tracks.is_empty() && followed_names.is_empty() {
            None
        } else {
            Some(vessel_core::protocol::TelemetrySeedPayload {
                liked_tracks: liked_slice,
                playlist_tracks: pl_tracks,
                followed_artists: followed_names,
            })
        }
    } else {
        None
    };

    let secrets = SecretStore::new(secrets_file);
    let client = commands::official_client_with_secrets(secrets).await?;

    for _ in 0..5 {
        let batch = storage
            .peek_telemetry_batch(50)
            .map_err(|e| e.to_string())?;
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
            if !ids.is_empty() {
                let _ = storage.ack_telemetry_ids(&ids);
            }
            if storage.pending_telemetry_count().unwrap_or(0) == 0 {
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
                if !ids.is_empty() {
                    let _ = storage.ack_telemetry_ids(&ids);
                }
                if sending_seed.is_some() {
                    let _ = storage.set_telemetry_meta(&seed_key, "1");
                }
                if storage.pending_telemetry_count().unwrap_or(0) == 0 {
                    break;
                }
            }
            Err(err) => {
                if !ids.is_empty() {
                    let now_ms = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_millis().min(i64::MAX as u128) as i64)
                        .unwrap_or_default();
                    let _ = storage.fail_telemetry_ids(&ids, now_ms);
                }
                let err_str = err.to_string();
                if is_probable_network_error(&err_str) && !client.health_check().await {
                    let mut core_g = core.lock().unwrap_or_else(|p| p.into_inner());
                    if core_g.account_state.is_authenticated() && !core_g.server_offline {
                        core_g.server_offline = true;
                        core_g.last_state_hash = 0;
                    }
                }
                return Err(err_str);
            }
        }
    }

    Ok(())
}

pub(crate) fn spawn_background_workers(
    app_handle: AppHandle,
    core: Arc<Mutex<GuiCore>>,
    community_mgr_bg: Arc<community::CommunityManager>,
) {
    std::thread::spawn(move || {
        let runtime = match tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime,
            Err(error) => {
                vessel_core::dlog!("[vessel] tokio runtime: {error}");
                return;
            }
        };
        let _guard = runtime.enter();

        let core_session = Arc::clone(&core);
        tokio::spawn(async move {
            let token_opt = {
                let core = core_session.lock().unwrap_or_else(|p| p.into_inner());
                let secrets = SecretStore::new(core.paths.secrets_file.clone());
                secrets.get_named("vessel-user-session").ok().flatten()
            };

            if let Some(token) = token_opt {
                match restore_and_hydrate_session(&core_session, &token).await {
                    SessionRestoreOutcome::Authenticated => {}
                    SessionRestoreOutcome::Unauthorized => {
                        apply_unauthorized_cleanup(&core_session).await;
                    }
                    SessionRestoreOutcome::Offline => {
                        let mut core = core_session.lock().unwrap_or_else(|p| p.into_inner());
                        core.server_offline = true;
                        core.last_state_hash = 0;
                    }
                }
            }
        });

        let core_health = Arc::clone(&core);
        let app_health = app_handle.clone();
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(std::time::Duration::from_secs(15));
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            ticker.tick().await;
            loop {
                ticker.tick().await;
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
                let secrets = SecretStore::new(secrets_file);
                let Some(token) = secrets.get_named("vessel-user-session").ok().flatten() else {
                    apply_unauthorized_cleanup(&core_health).await;
                    continue;
                };
                match restore_and_hydrate_session(&core_health, &token).await {
                    SessionRestoreOutcome::Authenticated => {
                        let _ = app_health.emit("server-reconnected", ());
                        let _ = flush_telemetry_once(&core_health).await;
                    }
                    SessionRestoreOutcome::Unauthorized => {
                        apply_unauthorized_cleanup(&core_health).await;
                    }
                    SessionRestoreOutcome::Offline => {}
                }
            }
        });

        let core_telemetry = Arc::clone(&core);
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(6)).await;
            let _ = flush_telemetry_once(&core_telemetry).await;
            let mut ticker = tokio::time::interval(std::time::Duration::from_secs(20));
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                ticker.tick().await;
                let _ = flush_telemetry_once(&core_telemetry).await;
            }
        });

        let core_comm = Arc::clone(&core);
        let mgr_comm = Arc::clone(&community_mgr_bg);
        let app_comm = app_handle.clone();
        tokio::spawn(async move {
            community::run_community_background_loop(core_comm, mgr_comm, app_comm).await;
        });

        driver_loop(core, community_mgr_bg, app_handle);
    });
}
