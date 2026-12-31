use std::sync::{Arc, Mutex};

use tauri::{Emitter, Manager, State};
use vessel_core::config::AppPaths;

mod commands;
mod community;
mod discord_rpc;
mod driver;
mod global_hotkeys;
mod image_proxy;
mod session_sync;
mod tray;
mod webview_cookies;

pub use driver::{
    build_full_state, provider_statuses, DriverSignal, FullState, GuiCore, ImageProxyConfig,
    ProgressPayload, ProviderStatus, SearchOutcome, StateHistorySlice, StateLibrarySlice,
    StatePlaybackSlice, StatePlaylistsSlice, StateQueueSlice, StateSessionSlice,
};
pub use image_proxy::{
    detect_image_provider_segment, fetch_image_bytes, get_image_cache, ImageCache, IMAGE_CACHE,
};

#[tauri::command]
async fn get_state(state: State<'_, Arc<Mutex<GuiCore>>>) -> Result<FullState, String> {
    let core = state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    Ok(build_full_state(&core))
}

pub(crate) fn is_allowed_ipc_window(label: &str) -> bool {
    label == "main"
}

fn guard_ipc<R: tauri::Runtime, F>(
    handler: F,
) -> impl Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static
where
    F: Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static,
{
    move |invoke| {
        if !is_allowed_ipc_window(invoke.message.webview_ref().label()) {
            invoke
                .resolver
                .reject("Доступ к командам приложения разрешён только главному окну");
            return true;
        }
        handler(invoke)
    }
}

pub fn run() -> anyhow::Result<()> {
    let paths = AppPaths::discover().expect("не удалось найти пути приложения");
    paths
        .ensure()
        .expect("не удалось создать каталоги приложения");

    // Стартовая очистка кэшей: временный playback-кэш удаляется целиком,
    // а валидные offline-загрузки не трогаются.
    let (removed, errors) = vessel_core::media::cache::cleanup_playback_caches();
    if removed > 0 || errors > 0 {
        vessel_core::dlog!("[cache] startup cleanup: removed={removed} errors={errors}");
    }
    commands::providers::sweep_orphaned_login_profiles(&paths.cache_dir);
    commands::system::sweep_stale_update_staging_dirs(&paths.cache_dir);

    let core = driver::load_core(&paths).expect("не удалось загрузить ядро");
    let driver_signal = Arc::clone(&core.signal);
    let core = Arc::new(Mutex::new(core));
    let community_mgr = Arc::new(community::CommunityManager::new());
    let core_for_img = Arc::clone(&core);

    let builder = tauri::Builder::default();
    // Windows обходится именованным мьютексом в main.rs; на Linux второй запуск
    // поднимает уже открытое окно через D-Bus. Плагин обязан регистрироваться первым.
    #[cfg(target_os = "linux")]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
        tray::show_main_window(app);
    }));
    let builder = builder
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .register_asynchronous_uri_scheme_protocol("vessel-img", move |ctx, request, responder| {
            image_proxy::handle_vessel_img_protocol(&core_for_img, ctx, request, responder);
        })
        .manage(core)
        .manage(community_mgr)
        .invoke_handler(guard_ipc(tauri::generate_handler![
            get_state,
            commands::search,
            commands::search_collections,
            commands::resolve_artist_profile,
            commands::artist_profile,
            commands::artist_all_tracks,
            commands::play,
            commands::set_playback_context,
            commands::download_track,
            commands::get_download_dir,
            commands::set_download_dir,
            commands::get_cache_dir,
            commands::set_cache_dir,
            commands::play_tracks,
            commands::play_queue_index,
            commands::toggle_playback,
            commands::next,
            commands::previous,
            commands::seek,
            commands::set_volume,
            commands::stop,
            commands::set_shuffle,
            commands::set_repeat,
            commands::add_to_queue,
            commands::add_to_queue_batch,
            commands::play_next,
            commands::remove_from_queue,
            commands::move_queue_item,
            commands::clear_queue,
            commands::set_crossfade,
            commands::set_audio_agc,
            commands::set_equalizer,
            commands::set_audio_preamp,
            commands::set_playback_speed,
            commands::toggle_favorite,
            commands::get_playlists,
            commands::import_playlist_url,
            commands::preview_playlist_url,
            commands::save_imported_playlist,
            commands::create_playlist,
            commands::rename_playlist,
            commands::set_playlist_description,
            commands::delete_playlist,
            commands::add_to_playlist,
            commands::remove_from_playlist,
            commands::reorder_playlists,
            commands::get_library_times,
            commands::get_playlist_track_times,
            commands::reorder_playlist,
            commands::set_playlist_cover,
            commands::set_playlist_is_album,
            commands::set_playlist_public,
            commands::play_playlist,
            commands::get_followed_artists,
            commands::follow_artist,
            commands::unfollow_artist,
            commands::is_artist_followed,
            commands::auth_sync_followed_artists,
            commands::get_history,
            commands::clear_history,
            commands::get_provider_status,
            commands::save_credential,
            commands::probe_credential,
            commands::probe_saved_credential,
            commands::remove_credential,
            commands::set_provider_enabled,
            commands::get_related,
            commands::get_wave_recommendations,
            commands::start_server_wave,
            commands::next_server_wave,
            commands::start_track_station,
            commands::get_user_taste,
            commands::set_taste_preference,
            commands::set_genre_preference,
            commands::exclude_track_from_taste,
            commands::unexclude_track_from_taste,
            commands::exclude_artist_from_taste,
            commands::get_user_stats,
            commands::get_user_wrapped,
            commands::resolve_track_url,
            commands::resolve_track_by_id,
            commands::submit_bug_report,
            commands::take_pending_deep_link,
            commands::get_wave_source,
            commands::set_wave_source,
            commands::get_wave_providers,
            commands::set_wave_providers,
            commands::get_recommendation_providers,
            commands::set_recommendation_providers,
            commands::get_include_playlists_in_recommendations,
            commands::set_include_playlists_in_recommendations,
            commands::get_excluded_recommendation_playlists,
            commands::toggle_playlist_taste_exclusion,
            commands::get_personal_mixes,
            commands::get_explore_content,
            commands::get_home_recommendations,
            commands::get_next_autoplay_chunk,
            commands::apply_smart_shuffle,
            commands::report_now_playing,
            commands::get_platform_now_playing,
            commands::get_platform_charts,
            commands::get_public_playlist,
            commands::import_likes,
            commands::reset_settings,
            commands::set_global_hotkeys,
            commands::reset_data,
            commands::reorder_library,
            commands::reorder_queue,
            commands::download_track_to_cache,
            commands::download_all_to_cache,
            commands::get_auto_cache,
            commands::set_auto_cache,
            commands::get_auto_fallback,
            commands::set_auto_fallback,
            commands::get_storage_stats,
            commands::clear_storage_cache,
            commands::get_downloaded_tracks,
            commands::remove_downloaded_track,
            commands::get_local_tracks,
            commands::add_local_track_paths,
            commands::pick_and_add_local_tracks,
            commands::remove_local_track,
            commands::get_spotify_playback_source,
            commands::set_spotify_playback_source,
            commands::spotify_browser_login,
            commands::spotify_capture_cookies,
            commands::spotify_login_window_open,
            commands::spotify_auth_cancel,
            commands::soundcloud_browser_login,
            commands::soundcloud_login_window_open,
            commands::soundcloud_auth_cancel,
            commands::deezer_browser_login,
            commands::deezer_login_window_open,
            commands::deezer_auth_cancel,
            commands::yandex_browser_login,
            commands::yandex_login_window_open,
            commands::yandex_auth_cancel,
            commands::get_user_profile,
            commands::get_known_users,
            commands::switch_user,
            commands::create_user,
            commands::backup_user,
            commands::select_user,
            commands::clear_auto_login,
            commands::get_auto_login,
            commands::delete_user,
            commands::get_language,
            commands::set_language,
            commands::get_discord_rpc,
            commands::set_discord_rpc,
            commands::get_discord_rpc_settings,
            commands::set_discord_rpc_settings,
            commands::pick_folder,
            commands::pick_file,
            commands::save_file_as,
            commands::open_app_folder,
            commands::open_url,
            commands::get_data_dir,
            commands::get_database_path,
            commands::check_app_update,
            commands::install_verified_update,
            commands::get_users_dir,
            commands::auth_get_captcha,
            commands::auth_register,
            commands::auth_login,
            commands::auth_logout,
            commands::auth_logout_all,
            commands::auth_list_sessions,
            commands::auth_revoke_session,
            commands::verify_release_signature,
            commands::auth_migrate_data,
            commands::auth_skip_migration,
            commands::auth_download_cloud_data,
            commands::import_tracks_batch,
            commands::auth_get_account_state,
            commands::auth_get_profile,
            commands::get_account_entitlements,
            commands::get_account_plans,
            commands::billing_get_status,
            commands::billing_create_checkout,
            commands::billing_get_order_status,
            commands::auth_update_profile,
            commands::auth_get_privacy,
            commands::auth_update_privacy,
            commands::auth_upload_profile_media,
            commands::auth_get_user_settings,
            commands::auth_save_user_settings,
            commands::auth_sync_settings,
            commands::window_minimize,
            commands::window_toggle_maximize,
            commands::window_is_maximized,
            commands::window_close,
            commands::window_start_dragging,
            commands::window_set_zoom,
            commands::workshop_list,
            commands::workshop_publish,
            commands::workshop_install,
            commands::workshop_uninstall,
            commands::workshop_delete,
            commands::workshop_report,
            commands::workshop_download_wallpaper,
            commands::workshop_remove_local_wallpaper,
            commands::workshop_read_wallpaper_data_url,
            commands::save_custom_wallpaper_from_url,
            commands::load_image_as_data_url,
            commands::save_custom_wallpaper,
            commands::get_customization,
            commands::get_user_presets,
            commands::save_customization,
            commands::get_artist_extras,
            commands::fetch_wikipedia_artist_bio,
            commands::fetch_server_lyrics,
            commands::community_overview,
            commands::community_friends_search,
            commands::community_friends_request,
            commands::community_friends_accept,
            commands::community_friends_remove,
            commands::community_room_current,
            commands::community_room_create,
            commands::community_room_join,
            commands::community_room_leave,
            commands::community_room_close,
            commands::community_room_chat,
            commands::community_room_suggest,
            commands::community_room_decide_suggestion,
            commands::community_room_kick,
            commands::community_room_transfer,
            commands::community_room_set_role,
            commands::community_room_update_settings,
            commands::community_user_profile,
        ]))
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .on_webview_event(|webview, event| {
            if let tauri::WebviewEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) = event
            {
                if webview.label() == "main" {
                    for path in paths {
                        commands::common::approve_local_track_path(path);
                    }
                }
            }
        })
        .setup(|app| {
            vessel_core::dlog!("[setup] start");
            if let Ok(app_cache) = app.path().app_cache_dir() {
                commands::providers::sweep_orphaned_login_profiles(&app_cache);
            }
            let app_handle = app.handle().clone();
            let core_state = app.state::<Arc<Mutex<GuiCore>>>().inner();
            let core = Arc::clone(core_state);
            let community_state = app.state::<Arc<community::CommunityManager>>().inner();
            let community_mgr_bg = Arc::clone(community_state);

            session_sync::spawn_background_workers(app_handle.clone(), Arc::clone(&core), community_mgr_bg);
            tray::setup_tray(app)?;

            // Перехват входящих deep links (vessel://track/... и vessel://room/...) из pending-deep-link.txt
            {
                let data_dir = {
                    let guard = core.lock().unwrap_or_else(|p| p.into_inner());
                    guard.paths.data_dir.clone()
                };
                let dl_app = app_handle;
                tauri::async_runtime::spawn(async move {
                    let path = data_dir.join("pending-deep-link.txt");
                    let mut interval = tokio::time::interval(std::time::Duration::from_millis(450));
                    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                    // Даём окну 1.2с на первичную инициализацию React-слушателей
                    tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
                    loop {
                        interval.tick().await;
                        if let Ok(raw) = std::fs::read_to_string(&path) {
                            let _ = std::fs::remove_file(&path);
                            let trimmed = raw.trim();
                            if trimmed.starts_with("vessel://") && trimmed.len() <= 512 {
                                if let Some(win) = dl_app.get_webview_window("main") {
                                    let _ = win.show();
                                    let _ = win.unminimize();
                                    let _ = win.set_focus();
                                }
                                let _ = dl_app.emit_to("main", "vessel:deep-link", trimmed.to_string());
                            }
                        }
                    }
                });
            }

            vessel_core::dlog!("[setup] done");
            Ok(())
        });

    #[cfg(feature = "dev-mcp")]
    let mut context = tauri::generate_context!();
    #[cfg(not(feature = "dev-mcp"))]
    let context = tauri::generate_context!();

    #[cfg(feature = "dev-mcp")]
    if let Ok(raw_port) = std::env::var("VESSEL_DEV_CDP_PORT") {
        if let Ok(port) = raw_port.trim().parse::<u16>() {
            if port >= 1024 {
                if let Some(win) = context.config_mut().app.windows.first_mut() {
                    let mut args = win.additional_browser_args.clone().unwrap_or_default();
                    if !args.is_empty() {
                        args.push(' ');
                    }
                    // WebView2 слушает --remote-debugging-port только на loopback (127.0.0.1).
                    args.push_str(&format!("--remote-debugging-port={port}"));
                    win.additional_browser_args = Some(args);
                }
            }
        }
    }

    let app = builder.build(context)?;
    app.run(move |_app_handle, event| {
        if matches!(event, tauri::RunEvent::Exit) {
            driver_signal.request_shutdown();
            session_sync::request_background_shutdown();
            session_sync::join_driver_thread();
            vessel_core::storage::flush_persist_worker(std::time::Duration::from_secs(2));
        }
    });

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_ipc_allows_only_main_window() {
        assert!(is_allowed_ipc_window("main"));
        assert!(!is_allowed_ipc_window("spotify_login"));
        assert!(!is_allowed_ipc_window("yandex_login"));
        assert!(!is_allowed_ipc_window(""));
    }
}
