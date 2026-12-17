use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use vessel_core::credentials::CredentialKind;

use super::common::{
    credential_kind_from_str, lock, provider_kind_from_str, CoreState, POPUP_HOOK_JS,
    SOUNDCLOUD_HOOK_JS,
};
use crate::GuiCore;

async fn vault_client(
    secrets_file: &std::path::Path,
) -> Option<vessel_core::provider::remote::ServerClient> {
    let secrets = vessel_core::secrets::SecretStore::new(secrets_file.to_path_buf());
    super::auth::official_client_with_secrets(secrets).await.ok()
}

/// Текущий источник аудио для Spotify-треков ("youtube_music" | "deezer" | "").
#[tauri::command]
pub async fn get_spotify_playback_source(core: CoreState<'_>) -> Result<String, String> {
    let core = lock(&core);
    let source = core.runtime.spotify_playback_source();
    Ok(source.as_str().to_string())
}

/// Сменить источник аудио для Spotify-треков (без перезапуска).
/// Auto проверяется по цепочке: нужен хотя бы один источник из неё.
#[tauri::command]
pub async fn set_spotify_playback_source(
    core: CoreState<'_>,
    source: String,
) -> Result<(), String> {
    use vessel_core::runtime::playback_resolver::PlaybackSourceKind;
    let Some(kind) = PlaybackSourceKind::from_str(&source) else {
        return Err(format!("неизвестный источник: {source}"));
    };
    let mut core = lock(&core);
    // Источник должен быть настроен — иначе треки просто не заиграют
    let available = match kind {
        PlaybackSourceKind::Auto => kind.chain().iter().any(|s| {
            core.runtime
                .provider_registry()
                .get(s.provider_kind())
                .is_some()
        }),
        other => core
            .runtime
            .provider_registry()
            .get(other.provider_kind())
            .is_some(),
    };
    if !available {
        return Err(format!(
            "источник {} недоступен — подключи хотя бы один из: Deezer, YouTube Music",
            kind.label()
        ));
    }
    core.runtime.set_spotify_playback_source(kind);
    // Синхронизируем core.config — persist сохраняет именно его
    core.config.spotify_playback_source = Some(kind.as_str().to_string());
    core.app.config_dirty = true;
    Ok(())
}

// Spotify proxy настройки управляются только на стороне официального сервера.

const SPOTIFY_LOGIN_DOMAINS: &[&str] = &[
    "spotify.com",
    "scdn.co",
    "spotifycdn.com",
    "accounts.google.com",
    "gstatic.com",
    "appleid.apple.com",
    "idmsa.apple.com",
    "facebook.com",
    "fbcdn.net",
];

const SOUNDCLOUD_LOGIN_DOMAINS: &[&str] = &[
    "soundcloud.com",
    "sndcdn.com",
    "accounts.google.com",
    "gstatic.com",
    "appleid.apple.com",
    "idmsa.apple.com",
    "facebook.com",
    "fbcdn.net",
];

const DEEZER_LOGIN_DOMAINS: &[&str] = &[
    "deezer.com",
    "dzcdn.net",
    "accounts.google.com",
    "gstatic.com",
    "appleid.apple.com",
    "idmsa.apple.com",
    "facebook.com",
    "fbcdn.net",
];

const YANDEX_LOGIN_DOMAINS: &[&str] = &[
    "yandex.ru",
    "yandex.com",
    "yandex.by",
    "yandex.kz",
    "ya.ru",
    "yastatic.net",
];

fn is_allowed_login_navigation(url: &url::Url, provider_domains: &[&str]) -> bool {
    if url.scheme() == "about" && url.path() == "blank" {
        return true;
    }
    if url.scheme() != "https" {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let h = host.trim_end_matches('.').to_ascii_lowercase();
    if h.is_empty() || h == "localhost" || h.ends_with(".localhost") {
        return false;
    }
    let matches_suffix = |domain: &str| h == domain || h.ends_with(&format!(".{domain}"));
    provider_domains.iter().any(|d| matches_suffix(d))
}

fn login_profiles_root_path(app: &AppHandle) -> std::path::PathBuf {
    let base = app
        .path()
        .app_cache_dir()
        .ok()
        .or_else(|| vessel_core::config::AppPaths::discover().ok().map(|p| p.cache_dir))
        .unwrap_or_else(std::env::temp_dir);
    base.join("login-profiles")
}

fn ensure_login_profiles_root(app: &AppHandle) -> std::path::PathBuf {
    let root = login_profiles_root_path(app);
    let _ = std::fs::create_dir_all(&root);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700));
    }
    root
}

/// Удаляет осиротевшие каталоги `login-profiles/` при старте приложения (до открытия окон входа).
pub fn sweep_orphaned_login_profiles(cache_dir: &std::path::Path) {
    let root = cache_dir.join("login-profiles");
    if let Ok(meta) = std::fs::symlink_metadata(&root) {
        if !meta.file_type().is_symlink() && meta.is_dir() {
            if let Err(err) = std::fs::remove_dir_all(&root) {
                vessel_core::dlog!("[login-profiles] startup sweep error: {err}");
            }
        }
    }
}

fn spawn_retry_remove_dir(path: std::path::PathBuf) {
    tauri::async_runtime::spawn(async move {
        for _ in 0..3 {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            if !path.exists() {
                break;
            }
            if tokio::fs::remove_dir_all(&path).await.is_ok() {
                break;
            }
        }
    });
}

fn close_and_scrub_login_window(app: &AppHandle, label: &str) {
    if let Some(window) = app.get_webview_window(label) {
        let _ = window.clear_all_browsing_data();
        let _ = window.close();
    }
}

pub fn cleanup_all_login_webviews(app: &AppHandle) {
    for label in [
        "spotify_login",
        "soundcloud_login",
        "deezer_login",
        "yandex_login",
    ] {
        close_and_scrub_login_window(app, label);
    }
    let root = login_profiles_root_path(app);
    if root.exists() && std::fs::remove_dir_all(&root).is_err() {
        // WebView2 на Windows может держать файловые дескрипторы несколько сотен миллисекунд после close()
        spawn_retry_remove_dir(root);
    }
}

fn build_isolated_login_window(
    app: &AppHandle,
    label: &str,
    title: &str,
    target_url: &str,
    size: (f64, f64),
    min_size: (f64, f64),
    allowed_domains: &'static [&'static str],
    extra_init_script: Option<&str>,
) -> Result<(), String> {
    let parsed = url::Url::parse(target_url).map_err(|e| e.to_string())?;
    let profile_dir = ensure_login_profiles_root(app).join(format!(
        "{label}-{}",
        uuid::Uuid::new_v4().simple()
    ));
    let _ = std::fs::create_dir_all(&profile_dir);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&profile_dir, std::fs::Permissions::from_mode(0o700));
    }
    let profile_for_cleanup = profile_dir.clone();

    let mut builder = WebviewWindowBuilder::new(app, label, WebviewUrl::External(parsed))
        .title(title)
        .inner_size(size.0, size.1)
        .min_inner_size(min_size.0, min_size.1)
        .data_directory(profile_dir)
        .initialization_script(POPUP_HOOK_JS)
        .on_navigation(move |nav_url| is_allowed_login_navigation(nav_url, allowed_domains))
        .on_new_window(|_url, _features| tauri::webview::NewWindowResponse::Deny);
    if let Some(script) = extra_init_script {
        builder = builder.initialization_script(script);
    }
    let win = builder.build().map_err(|e| e.to_string())?;

    win.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            spawn_retry_remove_dir(profile_for_cleanup.clone());
        }
    });

    Ok(())
}

#[tauri::command]
pub async fn get_provider_status(
    core: CoreState<'_>,
) -> Result<Vec<crate::ProviderStatus>, String> {
    let core = lock(&core);
    Ok(crate::provider_statuses(&core))
}

/// Открывает окно WebView с Spotify для входа и запускает фоновый
/// мониторинг cookies: как только sp_dc появляется (юзер залогинился),
/// credential сохраняется и окно закрывается само. Отдельная кнопка
/// «Забрать cookie» больше не нужна.
#[tauri::command]
pub async fn spotify_browser_login(app: AppHandle, core: CoreState<'_>) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("spotify_login") {
        window.set_focus().map_err(|e| e.to_string())?;
        return Ok(());
    }
    build_isolated_login_window(
        &app,
        "spotify_login",
        "Spotify — вход",
        "https://accounts.spotify.com/en/login?continue=https://open.spotify.com/",
        (900.0, 700.0),
        (600.0, 500.0),
        SPOTIFY_LOGIN_DOMAINS,
        None,
    )?;
    spawn_spotify_cookie_watcher(app, core);
    Ok(())
}

/// Фоновая задача: опрашивает cookies окна входа, ждёт sp_dc. Появился —
/// валидируем (пробуем device-flow refresh, но он не обязателен), сохраняем,
/// закрываем окно. Ошибка валидации НЕ фатальна: cookies всё равно сохраняются,
/// а статус «подключено/нет» покажет provider status.
fn spawn_spotify_cookie_watcher(app: AppHandle, core: CoreState<'_>) {
    let core: Arc<Mutex<GuiCore>> = core.inner().clone();
    tokio::spawn(async move {
        const POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(2000);
        // Максимум 15 минут: юзер может просто уйти — тогда AUTH_CANCELLED
        for _attempt in 0..450u32 {
            tokio::time::sleep(POLL_INTERVAL).await;
            let Some(window) = app.get_webview_window("spotify_login") else {
                vessel_core::dlog!("[spotify] auth window closed without login — cancelled");
                return;
            };
            if window.is_visible().unwrap_or(false) == false {
                continue;
            }
            let cookie = match tauri::async_runtime::spawn_blocking({
                let app = app.clone();
                move || crate::webview_cookies::collect_spotify_cookies(&app)
            })
            .await
            {
                Ok(Ok(cookie)) => cookie,
                Ok(Err(_)) => continue, // sp_dc ещё нет — ждем, это не ошибка
                Err(_) => continue,
            };
            let cookie_line: String = {
                let mut parts = Vec::new();
                for part in cookie.split(';') {
                    let part = part.trim();
                    if part.to_ascii_lowercase().starts_with("sp_dc=")
                        || part.to_ascii_lowercase().starts_with("sp_key=")
                    {
                        parts.push(part.to_string());
                    }
                }
                parts.join("; ")
            };
            if !cookie_line.to_ascii_lowercase().contains("sp_dc=") {
                continue;
            }
            vessel_core::dlog!(
                "[spotify] sp_dc detected ({} bytes) — saving",
                cookie_line.len()
            );
            // sp_dc сохраняем сразу: поиск/артисты/плеер оживают моментально.
            // Лайки идут через Pathfinder fetchLibraryTracks на том же sp_dc —
            // OAuth не нужен вовсе.
            let (account_state, secrets_file, session_token) = {
                let mut core = core.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                let _ = core
                    .runtime
                    .save_credential(CredentialKind::SpotifySpDc, &cookie_line);
                core.app.spotify_enabled = true;
                core.app.config_dirty = true;
                core.app.status_message = "Spotify подключён".to_string();

                let secrets = vessel_core::secrets::SecretStore::new(core.paths.secrets_file.clone());
                let token = secrets.get_named("vessel-user-session").ok().flatten();
                (core.account_state.clone(), core.paths.secrets_file.clone(), token)
            };

            let client = vault_client(&secrets_file).await;
            let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
            let _ = vessel_core::vault_sync::sync_save_credential(
                client.as_ref(),
                session_token.as_deref(),
                &account_state,
                CredentialKind::SpotifySpDc,
                &cookie_line,
                &secrets,
            )
            .await;

            close_and_scrub_login_window(&app, "spotify_login");
            vessel_core::dlog!("[spotify] authenticated: credential saved, window closed");
            return;
        }
        vessel_core::dlog!("[spotify] auth watcher timed out (15 min) — cancelled");
    });
}

/// Открыто ли окно входа Spotify (для UI-поллинга автоподключения).
#[tauri::command]
pub async fn spotify_login_window_open(app: AppHandle) -> Result<bool, String> {
    Ok(app.get_webview_window("spotify_login").is_some())
}

/// Отменяет вход в Spotify: закрывает окно, мониторинг остановится сам.
#[tauri::command]
pub async fn spotify_auth_cancel(app: AppHandle) -> Result<(), String> {
    close_and_scrub_login_window(&app, "spotify_login");
    vessel_core::dlog!("[spotify] auth cancelled by user");
    Ok(())
}

/// Ручной забор cookies — совместимость со старым UI. Новая кнопка не
/// использует этот путь (мониторинг автоматический), но команда оставлена,
/// чтобы ничего не сломать у пользователей с открытым старым окном.
#[tauri::command]
pub async fn spotify_capture_cookies(
    app: AppHandle,
    core: CoreState<'_>,
) -> Result<String, String> {
    let app_clone = app.clone();
    let cookie = tauri::async_runtime::spawn_blocking(move || {
        crate::webview_cookies::collect_spotify_cookies(&app_clone)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;
    // Достаём только sp_dc / sp_key — их ждёт провайдер.
    let cookie_line = {
        let mut parts = Vec::new();
        for part in cookie.split(';') {
            let part = part.trim();
            if part.to_ascii_lowercase().starts_with("sp_dc=")
                || part.to_ascii_lowercase().starts_with("sp_key=")
            {
                parts.push(part.to_string());
            }
        }
        parts.join("; ")
    };
    if !cookie_line.to_ascii_lowercase().contains("sp_dc=") {
        return Err("не найдена cookie sp_dc — войди в аккаунт Spotify и повтори".to_string());
    }

    let (account_state, secrets_file, session_token) = {
        let mut core = lock(&core);
        core.runtime
            .save_credential(CredentialKind::SpotifySpDc, &cookie_line)
            .map_err(|e| e.to_string())?;
        core.app.spotify_enabled = true;
        core.app.config_dirty = true;
        let secrets = vessel_core::secrets::SecretStore::new(core.paths.secrets_file.clone());
        let token = secrets.get_named("vessel-user-session").ok().flatten();
        (core.account_state.clone(), core.paths.secrets_file.clone(), token)
    };

    let client = vault_client(&secrets_file).await;
    let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
    let _ = vessel_core::vault_sync::sync_save_credential(
        client.as_ref(),
        session_token.as_deref(),
        &account_state,
        CredentialKind::SpotifySpDc,
        &cookie_line,
        &secrets,
    )
    .await;

    close_and_scrub_login_window(&app, "spotify_login");
    Ok("sp_dc сохранён".to_string())
}

/// Открывает изолированное окно браузера на странице входа в SoundCloud (https://soundcloud.com/signin).
#[tauri::command]
pub async fn soundcloud_browser_login(app: AppHandle, core: CoreState<'_>) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("soundcloud_login") {
        window.set_focus().map_err(|e| e.to_string())?;
        return Ok(());
    }
    build_isolated_login_window(
        &app,
        "soundcloud_login",
        "SoundCloud — вход в аккаунт",
        "https://soundcloud.com/signin",
        (1000.0, 720.0),
        (600.0, 500.0),
        SOUNDCLOUD_LOGIN_DOMAINS,
        Some(SOUNDCLOUD_HOOK_JS),
    )?;
    spawn_soundcloud_auth_watcher(app, core);
    Ok(())
}

/// Фоновая задача: отслеживает авторизацию пользователя в SoundCloud.
/// Ждёт, пока в окне появится oauth_token (признак того, что пользователь вошёл
/// в личный профиль, а не просто гость), сохраняет токен и client_id,
/// после чего закрывает окно.
fn spawn_soundcloud_auth_watcher(app: AppHandle, core: CoreState<'_>) {
    let core: Arc<Mutex<GuiCore>> = core.inner().clone();
    tokio::spawn(async move {
        const POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(1500);
        for _ in 0..600u32 {
            tokio::time::sleep(POLL_INTERVAL).await;
            let Some(window) = app.get_webview_window("soundcloud_login") else {
                vessel_core::dlog!("[soundcloud] auth window closed without login — cancelled");
                return;
            };
            if window.is_visible().unwrap_or(false) == false {
                continue;
            }

            let auth_res = tauri::async_runtime::spawn_blocking({
                let app = app.clone();
                move || crate::webview_cookies::collect_soundcloud_auth(&app).ok()
            })
            .await
            .ok()
            .flatten();

            let Some((oauth_token, client_id_from_cookie)) = auth_res else {
                continue;
            };

            // Немедленно стираем эфемерные cookies токена из WebView до любых сетевых запросов
            let _ = window.eval(
                "try { \
                    document.cookie = 'vessel_sc_oauth_token=; path=/; max-age=0; expires=Thu, 01 Jan 1970 00:00:00 GMT; Secure; SameSite=Strict'; \
                    document.cookie = 'vessel_sc_client_id=; path=/; max-age=0; expires=Thu, 01 Jan 1970 00:00:00 GMT; Secure; SameSite=Strict'; \
                 } catch (e) {}",
            );
            let _ = window.clear_all_browsing_data();

            vessel_core::dlog!(
                "[soundcloud] user login detected (oauth_token {} bytes) — saving",
                oauth_token.len()
            );

            let client_id = client_id_from_cookie
                .map(|id| id.trim().to_string())
                .filter(|id| !id.is_empty());

            let (account_state, secrets_file, session_token) = {
                let mut core = core.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                let _ = core
                    .runtime
                    .save_credential(CredentialKind::SoundCloudOAuthToken, &oauth_token);
                if let Some(id) = &client_id {
                    let _ = core
                        .runtime
                        .save_credential(CredentialKind::SoundCloudClientId, id);
                }
                core.app.soundcloud_enabled = true;
                core.app.config_dirty = true;
                core.app.status_message = "SoundCloud аккаунт подключён".to_string();

                let secrets = vessel_core::secrets::SecretStore::new(core.paths.secrets_file.clone());
                let token = secrets.get_named("vessel-user-session").ok().flatten();
                (core.account_state.clone(), core.paths.secrets_file.clone(), token)
            };

            let client = vault_client(&secrets_file).await;
            let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
            let _ = vessel_core::vault_sync::sync_save_credential(
                client.as_ref(),
                session_token.as_deref(),
                &account_state,
                CredentialKind::SoundCloudOAuthToken,
                &oauth_token,
                &secrets,
            )
            .await;

            close_and_scrub_login_window(&app, "soundcloud_login");
            vessel_core::dlog!("[soundcloud] user account authenticated, window closed");
            return;
        }
        vessel_core::dlog!("[soundcloud] auth watcher timed out (15 min) — cancelled");
    });
}

/// Открыто ли окно входа SoundCloud (для UI-поллинга автоподключения).
#[tauri::command]
pub async fn soundcloud_login_window_open(app: AppHandle) -> Result<bool, String> {
    Ok(app.get_webview_window("soundcloud_login").is_some())
}

/// Отменяет вход в SoundCloud: закрывает окно, мониторинг остановится сам.
#[tauri::command]
pub async fn soundcloud_auth_cancel(app: AppHandle) -> Result<(), String> {
    close_and_scrub_login_window(&app, "soundcloud_login");
    vessel_core::dlog!("[soundcloud] auth cancelled by user");
    Ok(())
}

/// Открывает изолированное окно WebView со страницей входа Deezer.
#[tauri::command]
pub async fn deezer_browser_login(app: AppHandle, core: CoreState<'_>) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("deezer_login") {
        window.set_focus().map_err(|e| e.to_string())?;
        return Ok(());
    }
    build_isolated_login_window(
        &app,
        "deezer_login",
        "Deezer — вход",
        "https://www.deezer.com/login",
        (1000.0, 720.0),
        (600.0, 500.0),
        DEEZER_LOGIN_DOMAINS,
        None,
    )?;
    spawn_deezer_arl_watcher(app, core);
    Ok(())
}

/// Фоновая задача: опрашивает cookies окна, ждёт `arl`. Появилась — сохраняем
/// credential и закрываем окно. Ошибка сбора (пользователь ещё не вошёл) —
/// не фатальна, продолжаем ждать.
fn spawn_deezer_arl_watcher(app: AppHandle, core: CoreState<'_>) {
    let core: Arc<Mutex<GuiCore>> = core.inner().clone();
    tokio::spawn(async move {
        const POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(2000);
        for _attempt in 0..450u32 {
            tokio::time::sleep(POLL_INTERVAL).await;
            let Some(window) = app.get_webview_window("deezer_login") else {
                vessel_core::dlog!("[deezer] auth window closed without login — cancelled");
                return;
            };
            if window.is_visible().unwrap_or(false) == false {
                continue;
            }
            let arl = match tauri::async_runtime::spawn_blocking({
                let app = app.clone();
                move || crate::webview_cookies::collect_deezer_arl(&app)
            })
            .await
            {
                Ok(Ok(arl)) => arl,
                Ok(Err(_)) => continue, // arl ещё нет — ждём, это не ошибка
                Err(_) => continue,
            };
            vessel_core::dlog!("[deezer] arl detected ({} bytes) — saving", arl.len());
            let (account_state, secrets_file, session_token) = {
                let mut core = core.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                let _ = core
                    .runtime
                    .save_credential(CredentialKind::DeezerArl, &arl);
                core.app.deezer_enabled = true;
                core.app.config_dirty = true;
                core.app.status_message = "Deezer подключён".to_string();

                let secrets = vessel_core::secrets::SecretStore::new(core.paths.secrets_file.clone());
                let token = secrets.get_named("vessel-user-session").ok().flatten();
                (core.account_state.clone(), core.paths.secrets_file.clone(), token)
            };

            let client = vault_client(&secrets_file).await;
            let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
            let _ = vessel_core::vault_sync::sync_save_credential(
                client.as_ref(),
                session_token.as_deref(),
                &account_state,
                CredentialKind::DeezerArl,
                &arl,
                &secrets,
            )
            .await;

            close_and_scrub_login_window(&app, "deezer_login");
            vessel_core::dlog!("[deezer] authenticated: credential saved, window closed");
            return;
        }
        vessel_core::dlog!("[deezer] auth watcher timed out (15 min) — cancelled");
    });
}

/// Открыто ли окно входа Deezer (для UI-поллинга автоподключения).
#[tauri::command]
pub async fn deezer_login_window_open(app: AppHandle) -> Result<bool, String> {
    Ok(app.get_webview_window("deezer_login").is_some())
}

/// Отменяет вход в Deezer: закрывает окно, мониторинг остановится сам.
#[tauri::command]
pub async fn deezer_auth_cancel(app: AppHandle) -> Result<(), String> {
    close_and_scrub_login_window(&app, "deezer_login");
    vessel_core::dlog!("[deezer] auth cancelled by user");
    Ok(())
}

const YANDEX_OAUTH_URL: &str = "https://oauth.yandex.ru/authorize?response_type=token&client_id=23cabbbdc6cd418abb4b39c32c41195d";

/// Открывает изолированный встроенный браузер для OAuth-входа в Яндекс Музыку.
#[tauri::command]
pub async fn yandex_browser_login(app: AppHandle, core: CoreState<'_>) -> Result<(), String> {
    if app.get_webview_window("yandex_login").is_some() {
        close_and_scrub_login_window(&app, "yandex_login");
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
    build_isolated_login_window(
        &app,
        "yandex_login",
        "Yandex Music — вход",
        YANDEX_OAUTH_URL,
        (960.0, 720.0),
        (560.0, 480.0),
        YANDEX_LOGIN_DOMAINS,
        None,
    )?;
    spawn_yandex_oauth_watcher(app, core);
    Ok(())
}

fn spawn_yandex_oauth_watcher(app: AppHandle, core: CoreState<'_>) {
    let core: Arc<Mutex<GuiCore>> = core.inner().clone();
    tokio::spawn(async move {
        const POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(800);
        for _attempt in 0..1125u32 {
            tokio::time::sleep(POLL_INTERVAL).await;
            let Some(window) = app.get_webview_window("yandex_login") else {
                vessel_core::dlog!("[yandex] auth window closed without login — cancelled");
                return;
            };
            if !window.is_visible().unwrap_or(false) {
                continue;
            }
            let Ok(current_url) = window.url() else {
                continue;
            };
            if current_url.scheme() != "https" {
                continue;
            }
            let is_yandex_host = current_url.host_str().is_some_and(|h| {
                let lower = h.to_ascii_lowercase();
                [
                    "yandex.ru",
                    "yandex.com",
                    "yandex.by",
                    "yandex.kz",
                    "ya.ru",
                ]
                .iter()
                .any(|d| lower == *d || lower.ends_with(&format!(".{d}")))
            });
            if !is_yandex_host {
                continue;
            }
            let url_str = current_url.as_str();
            if !url_str.contains("access_token=") {
                continue;
            }
            let token = vessel_core::provider::extract_yandex_oauth_token(url_str).to_string();
            if token.is_empty() {
                continue;
            }
            vessel_core::dlog!("[yandex] oauth token captured ({} bytes) — saving", token.len());
            let (account_state, secrets_file, session_token) = {
                let mut core = core.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                let _ = core
                    .runtime
                    .save_credential(CredentialKind::YandexToken, &token);
                core.app.yandex_enabled = true;
                core.app.config_dirty = true;
                core.app.status_message = "Yandex Music подключён".to_string();

                let secrets = vessel_core::secrets::SecretStore::new(core.paths.secrets_file.clone());
                let session = secrets.get_named("vessel-user-session").ok().flatten();
                (core.account_state.clone(), core.paths.secrets_file.clone(), session)
            };

            let client = vault_client(&secrets_file).await;
            let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
            let _ = vessel_core::vault_sync::sync_save_credential(
                client.as_ref(),
                session_token.as_deref(),
                &account_state,
                CredentialKind::YandexToken,
                &token,
                &secrets,
            )
            .await;

            close_and_scrub_login_window(&app, "yandex_login");
            vessel_core::dlog!("[yandex] authenticated: credential saved, window closed");
            return;
        }
        vessel_core::dlog!("[yandex] auth watcher timed out (15 min) — cancelled");
    });
}

#[tauri::command]
pub async fn yandex_login_window_open(app: AppHandle) -> Result<bool, String> {
    Ok(app.get_webview_window("yandex_login").is_some())
}

#[tauri::command]
pub async fn yandex_auth_cancel(app: AppHandle) -> Result<(), String> {
    close_and_scrub_login_window(&app, "yandex_login");
    vessel_core::dlog!("[yandex] auth cancelled by user");
    Ok(())
}

#[tauri::command]
pub async fn save_credential(
    core: CoreState<'_>,
    provider: String,
    value: String,
) -> Result<(), String> {
    let kind = credential_kind_from_str(&provider)?;
    let normalized_value;
    let value = if kind == CredentialKind::YandexToken {
        normalized_value = vessel_core::provider::extract_yandex_oauth_token(&value).to_string();
        normalized_value.as_str()
    } else {
        value.trim()
    };
    if value.is_empty() {
        return Err("ключ пустой".to_string());
    }
    let (account_state, secrets_file, session_token) = {
        let mut core = lock(&core);
        core.runtime
            .save_credential(kind, value)
            .map_err(|e| e.to_string())?;
        match kind {
            CredentialKind::SoundCloudClientId | CredentialKind::SoundCloudOAuthToken => {
                core.app.soundcloud_enabled = true;
            }
            CredentialKind::YandexToken => {
                core.app.yandex_enabled = true;
            }
            CredentialKind::DeezerArl => {
                core.app.deezer_enabled = true;
            }
            CredentialKind::SpotifySpDc => {
                core.app.spotify_enabled = true;
            }
            CredentialKind::SpotifyOAuthRefreshToken => {
                core.app.spotify_enabled = true;
            }
            CredentialKind::YouTubeCookie | CredentialKind::YouTubeOAuthRefresh => {
                core.app.youtube_music_enabled = true;
            }
        }
        core.app.config_dirty = true;

        let secrets = vessel_core::secrets::SecretStore::new(core.paths.secrets_file.clone());
        let token = secrets.get_named("vessel-user-session").ok().flatten();
        (core.account_state.clone(), core.paths.secrets_file.clone(), token)
    };

    let client = vault_client(&secrets_file).await;
    let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
    if let Err(err) = vessel_core::vault_sync::sync_save_credential(
        client.as_ref(),
        session_token.as_deref(),
        &account_state,
        kind,
        value,
        &secrets,
    )
    .await
    {
        match err {
            vessel_core::provider::remote::VaultTransportError::Conflict => {
                return Err("Конфликт версий в облачном Vault (409 Conflict). Обновите данные перед сохранением.".to_string());
            }
            _ => {
                vessel_core::dlog!("[vault_sync] save sync non-fatal error: {err}");
            }
        }
    }

    Ok(())
}

#[tauri::command]
pub async fn probe_credential(
    core: CoreState<'_>,
    provider: String,
    value: String,
) -> Result<bool, String> {
    let kind = provider_kind_from_str(&provider)?;
    let value = value.trim();
    if value.is_empty() {
        return Err("ключ пустой".to_string());
    }
    let secrets_file = {
        let core = lock(&core);
        core.paths.secrets_file.clone()
    };
    let client = super::auth::official_client_with_secrets(
        vessel_core::secrets::SecretStore::new(secrets_file),
    )
    .await?;
    let resp = client
        .probe_provider(kind, value)
        .await
        .map_err(|error| format!("{error:#}"))?;
    if resp.ok {
        Ok(true)
    } else {
        Err(resp
            .detail
            .filter(|d| !d.trim().is_empty())
            .unwrap_or_else(|| "Проверка ключа на сервере не удалась".to_string()))
    }
}

#[tauri::command]
pub async fn probe_saved_credential(
    core: CoreState<'_>,
    provider: String,
) -> Result<bool, String> {
    let kind = provider_kind_from_str(&provider)?;
    let (value_opt, secrets_file) = {
        let core = lock(&core);
        let secrets = core.runtime.secrets();
        let val = match kind {
            vessel_core::model::ProviderKind::YandexMusic => secrets
                .get(vessel_core::secrets::SecretKey::YandexToken)
                .ok()
                .flatten(),
            vessel_core::model::ProviderKind::Deezer => secrets
                .get(vessel_core::secrets::SecretKey::DeezerArl)
                .ok()
                .flatten(),
            vessel_core::model::ProviderKind::Spotify => secrets
                .get(vessel_core::secrets::SecretKey::SpotifySpDc)
                .ok()
                .flatten(),
            vessel_core::model::ProviderKind::SoundCloud => secrets
                .get(vessel_core::secrets::SecretKey::SoundCloudOAuthToken)
                .ok()
                .flatten()
                .or_else(|| {
                    secrets
                        .get(vessel_core::secrets::SecretKey::SoundCloudClientIdOverride)
                        .ok()
                        .flatten()
                }),
            vessel_core::model::ProviderKind::YouTubeMusic
            | vessel_core::model::ProviderKind::VkMusic
            | vessel_core::model::ProviderKind::Local => None,
        };
        (
            val.filter(|s| !s.trim().is_empty()),
            core.paths.secrets_file.clone(),
        )
    };
    let Some(val) = value_opt else {
        return Ok(false);
    };
    let client = super::auth::official_client_with_secrets(
        vessel_core::secrets::SecretStore::new(secrets_file),
    )
    .await?;
    let resp = client
        .probe_provider(kind, &val)
        .await
        .map_err(|error| format!("{error:#}"))?;
    if resp.ok {
        Ok(true)
    } else {
        Err(resp
            .detail
            .filter(|d| !d.trim().is_empty())
            .unwrap_or_else(|| "Проверка ключа на сервере не удалась".to_string()))
    }
}

#[tauri::command]
pub async fn set_provider_enabled(
    core: CoreState<'_>,
    provider: String,
    enabled: bool,
) -> Result<(), String> {
    let mut core = lock(&core);
    let kind = match provider.as_str() {
        // YouTube Music всегда включён — выключить нельзя
        "youtube_music" | "youtube" => {
            core.app.youtube_music_enabled = true;
            return Ok(());
        }
        "soundcloud" => vessel_core::model::ProviderKind::SoundCloud,
        "yandex" => vessel_core::model::ProviderKind::YandexMusic,
        "deezer" => vessel_core::model::ProviderKind::Deezer,
        "spotify" => vessel_core::model::ProviderKind::Spotify,
        "vk" | "vk_music" => vessel_core::model::ProviderKind::VkMusic,
        other => return Err(format!("неизвестный провайдер: {other}")),
    };
    core.runtime.set_provider_enabled(kind, enabled);
    match kind {
        vessel_core::model::ProviderKind::SoundCloud => core.app.soundcloud_enabled = enabled,
        vessel_core::model::ProviderKind::YandexMusic => core.app.yandex_enabled = enabled,
        vessel_core::model::ProviderKind::Deezer => core.app.deezer_enabled = enabled,
        vessel_core::model::ProviderKind::Spotify => core.app.spotify_enabled = enabled,
        vessel_core::model::ProviderKind::YouTubeMusic => core.app.youtube_music_enabled = enabled,
        vessel_core::model::ProviderKind::VkMusic => core.app.vk_music_enabled = enabled,
        vessel_core::model::ProviderKind::Local => {}
    }
    core.app.config_dirty = true;
    Ok(())
}

#[tauri::command]
pub async fn remove_credential(core: CoreState<'_>, provider: String) -> Result<(), String> {
    let kind = credential_kind_from_str(&provider)?;
    let (account_state, secrets_file, session_token) = {
        let mut core = lock(&core);
        // Сначала удаляем namespaced-секреты текущего онлайн-аккаунта, чтобы
        // `SecretStore::get` (который ищет по суффиксу `:key`) не видел старый
        // личный токен во время `remove_credential` / `reload_providers`.
        if let vessel_core::user::AccountState::Authenticated { user_id, .. } = &core.account_state
        {
            let secrets = core.runtime.secrets();
            let ns_key =
                vessel_core::vault_sync::account_secret_key(user_id, kind.secret_key().name());
            let _ = secrets.remove_named(&ns_key);
            if matches!(
                kind,
                CredentialKind::SoundCloudClientId | CredentialKind::SoundCloudOAuthToken
            ) {
                for sc_key in [
                    vessel_core::secrets::SecretKey::SoundCloudOAuthToken,
                    vessel_core::secrets::SecretKey::SoundCloudClientIdOverride,
                    vessel_core::secrets::SecretKey::SoundCloudClientId,
                ] {
                    let k = vessel_core::vault_sync::account_secret_key(user_id, sc_key.name());
                    let _ = secrets.remove_named(&k);
                }
            } else if matches!(
                kind,
                CredentialKind::SpotifySpDc | CredentialKind::SpotifyOAuthRefreshToken
            ) {
                for sp_key in [
                    vessel_core::secrets::SecretKey::SpotifySpDc,
                    vessel_core::secrets::SecretKey::SpotifyOAuthRefreshToken,
                ] {
                    let k = vessel_core::vault_sync::account_secret_key(user_id, sp_key.name());
                    let _ = secrets.remove_named(&k);
                }
            } else if matches!(
                kind,
                CredentialKind::YouTubeCookie | CredentialKind::YouTubeOAuthRefresh
            ) {
                for yt_key in [
                    vessel_core::secrets::SecretKey::YouTubeCookie,
                    vessel_core::secrets::SecretKey::YouTubeOAuthRefresh,
                ] {
                    let k = vessel_core::vault_sync::account_secret_key(user_id, yt_key.name());
                    let _ = secrets.remove_named(&k);
                }
            }
        }
        core.runtime
            .remove_credential(kind.secret_key())
            .map_err(|e| e.to_string())?;
        core.app.config_dirty = true;
        core.last_state_hash = 0;

        let secrets = vessel_core::secrets::SecretStore::new(core.paths.secrets_file.clone());
        let token = secrets.get_named("vessel-user-session").ok().flatten();
        (core.account_state.clone(), core.paths.secrets_file.clone(), token)
    };

    let client = vault_client(&secrets_file).await;
    let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
    if let Err(err) = vessel_core::vault_sync::sync_delete_credential(
        client.as_ref(),
        session_token.as_deref(),
        &account_state,
        kind,
        &secrets,
    )
    .await
    {
        vessel_core::dlog!(
            "[vault_sync] delete queued (pending_delete set) for {:?}: {err}",
            kind
        );
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_navigation_enforces_per_provider_domains_and_https() {
        let blank = url::Url::parse("about:blank").unwrap();
        assert!(is_allowed_login_navigation(&blank, YANDEX_LOGIN_DOMAINS));

        // Yandex must NOT allow Facebook or Google SSO domains
        assert!(is_allowed_login_navigation(
            &url::Url::parse("https://passport.yandex.ru/auth").unwrap(),
            YANDEX_LOGIN_DOMAINS
        ));
        assert!(!is_allowed_login_navigation(
            &url::Url::parse("https://www.facebook.com/login").unwrap(),
            YANDEX_LOGIN_DOMAINS
        ));
        assert!(!is_allowed_login_navigation(
            &url::Url::parse("https://accounts.google.com/o/oauth2/auth").unwrap(),
            YANDEX_LOGIN_DOMAINS
        ));

        // Spotify allows its narrow SSO domains, rejects evil hosts
        assert!(is_allowed_login_navigation(
            &url::Url::parse("https://accounts.google.com/signin").unwrap(),
            SPOTIFY_LOGIN_DOMAINS
        ));
        assert!(is_allowed_login_navigation(
            &url::Url::parse("https://appleid.apple.com/auth/authorize").unwrap(),
            SPOTIFY_LOGIN_DOMAINS
        ));
        assert!(!is_allowed_login_navigation(
            &url::Url::parse("https://evil.example/phish").unwrap(),
            SPOTIFY_LOGIN_DOMAINS
        ));

        // Reject http:// and localhost
        assert!(!is_allowed_login_navigation(
            &url::Url::parse("http://accounts.spotify.com/login").unwrap(),
            SPOTIFY_LOGIN_DOMAINS
        ));
        assert!(!is_allowed_login_navigation(
            &url::Url::parse("https://localhost/login").unwrap(),
            SPOTIFY_LOGIN_DOMAINS
        ));
    }
}
