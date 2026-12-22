use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use vessel_core::credentials::CredentialKind;

use super::common::{
    credential_kind_from_str, lock, provider_kind_from_str, CoreState, POPUP_HOOK_JS,
    SOUNDCLOUD_HOOK_JS,
};
use crate::GuiCore;

async fn vault_client(
    secrets_file: &std::path::Path,
) -> Option<vessel_core::remote::ServerClient> {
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

fn login_window_service_key(label: &str) -> Option<&'static str> {
    match label {
        "spotify_login" => Some("spotify"),
        "soundcloud_login" => Some("soundcloud"),
        "deezer_login" => Some("deezer"),
        "yandex_login" => Some("yandex"),
        _ => None,
    }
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
        // Сначала отменяем фоновый watcher, чтобы он не успел записать захваченный токен
        // в SecretStore/Vault следующего аккаунта после смены/выхода.
        cancel_auth_watcher(label);
        close_and_scrub_login_window(app, label);
    }
    // Не сносим общий `login-profiles` целиком с задержкой: каждое закрытое окно само
    // удаляет свой изолированный per-window каталог в WindowEvent::Destroyed, а глобальный
    // remove_dir_all мог бы гоняться с новым окном входа, открытым в течение 500мс.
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

    let app_for_event = app.clone();
    let label_for_event = label.to_string();
    win.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            spawn_retry_remove_dir(profile_for_cleanup.clone());
            if let Some(service_key) = login_window_service_key(&label_for_event) {
                let _ = app_for_event.emit_to("main", "vessel:auth-window-closed", service_key);
            }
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

/// Общий хелпер для открытия/фокусировки окна входа провайдера.
/// Если окно уже открыто, но вотчер истёк (после 15-мин таймаута), перезапускает вотчер
/// без закрытия окна и без `tokio::time::sleep(200ms)`.
fn open_or_focus_login_window<F>(
    app: &AppHandle,
    label: &'static str,
    title: &str,
    target_url: &str,
    size: (f64, f64),
    min_size: (f64, f64),
    allowed_domains: &'static [&'static str],
    extra_init_script: Option<&str>,
    spawn_watcher: F,
) -> Result<(), String>
where
    F: FnOnce(),
{
    if let Some(window) = app.get_webview_window(label) {
        window.set_focus().map_err(|e| e.to_string())?;
        if !is_auth_watcher_running(label) {
            spawn_watcher();
        }
        return Ok(());
    }
    build_isolated_login_window(
        app,
        label,
        title,
        target_url,
        size,
        min_size,
        allowed_domains,
        extra_init_script,
    )?;
    spawn_watcher();
    Ok(())
}

/// Открывает окно WebView с Spotify для входа и запускает фоновый
/// мониторинг cookies: как только sp_dc появляется (юзер залогинился),
/// credential сохраняется и окно закрывается само.
#[tauri::command]
pub async fn spotify_browser_login(app: AppHandle, core: CoreState<'_>) -> Result<(), String> {
    let app_for_watcher = app.clone();
    let core_arc = core.inner().clone();
    open_or_focus_login_window(
        &app,
        "spotify_login",
        "Spotify — вход",
        "https://accounts.spotify.com/en/login?continue=https://open.spotify.com/",
        (900.0, 700.0),
        (600.0, 500.0),
        SPOTIFY_LOGIN_DOMAINS,
        None,
        move || spawn_spotify_cookie_watcher(app_for_watcher, core_arc),
    )
}

struct AuthWatcherSlot {
    tx: tokio::sync::watch::Sender<u64>,
    running: std::sync::atomic::AtomicBool,
}

impl AuthWatcherSlot {
    fn new() -> Self {
        Self {
            tx: tokio::sync::watch::channel(0u64).0,
            running: std::sync::atomic::AtomicBool::new(false),
        }
    }
}

struct AuthWatcherRunningGuard {
    label: &'static str,
    watcher_gen: u64,
}

impl Drop for AuthWatcherRunningGuard {
    fn drop(&mut self) {
        let slot = auth_watcher_slot(self.label);
        if *slot.tx.borrow() == self.watcher_gen {
            slot.running
                .store(false, std::sync::atomic::Ordering::Release);
        }
    }
}

fn auth_watcher_slot(label: &'static str) -> &'static AuthWatcherSlot {
    use std::sync::OnceLock;
    static SPOTIFY: OnceLock<AuthWatcherSlot> = OnceLock::new();
    static SOUNDCLOUD: OnceLock<AuthWatcherSlot> = OnceLock::new();
    static DEEZER: OnceLock<AuthWatcherSlot> = OnceLock::new();
    static YANDEX: OnceLock<AuthWatcherSlot> = OnceLock::new();
    let slot = match label {
        "spotify_login" => &SPOTIFY,
        "soundcloud_login" => &SOUNDCLOUD,
        "deezer_login" => &DEEZER,
        _ => &YANDEX,
    };
    slot.get_or_init(AuthWatcherSlot::new)
}

fn begin_auth_watcher(
    label: &'static str,
) -> (
    u64,
    tokio::sync::watch::Receiver<u64>,
    AuthWatcherRunningGuard,
) {
    let slot = auth_watcher_slot(label);
    let next_gen = slot.tx.borrow().wrapping_add(1);
    let _ = slot.tx.send(next_gen);
    slot.running
        .store(true, std::sync::atomic::Ordering::Release);
    (
        next_gen,
        slot.tx.subscribe(),
        AuthWatcherRunningGuard {
            label,
            watcher_gen: next_gen,
        },
    )
}

fn cancel_auth_watcher(label: &'static str) {
    let slot = auth_watcher_slot(label);
    let next_gen = slot.tx.borrow().wrapping_add(1);
    let _ = slot.tx.send(next_gen);
    slot.running
        .store(false, std::sync::atomic::Ordering::Release);
}

fn is_auth_watcher_active(label: &'static str, watcher_gen: u64) -> bool {
    *auth_watcher_slot(label).tx.borrow() == watcher_gen
}

fn is_auth_watcher_running(label: &'static str) -> bool {
    auth_watcher_slot(label)
        .running
        .load(std::sync::atomic::Ordering::Acquire)
}

struct CapturedProviderAuth {
    primary_kind: CredentialKind,
    primary_value: String,
    extra_creds: Vec<(CredentialKind, String)>,
    status_message: &'static str,
}

fn apply_credential_enabled_flag(core: &mut GuiCore, kind: CredentialKind) {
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
        CredentialKind::SpotifySpDc | CredentialKind::SpotifyOAuthRefreshToken => {
            core.app.spotify_enabled = true;
        }
        CredentialKind::YouTubeCookie | CredentialKind::YouTubeOAuthRefresh => {
            core.app.youtube_music_enabled = true;
        }
    }
}

/// Сохраняет учётные данные провайдера в `SecretStore` строго вне `Mutex<GuiCore>` (`spawn_blocking`),
/// обновляет in-memory флаги в `GuiCore` и возвращает контекст для `vault_sync`.
async fn persist_credentials_off_lock(
    core: &Arc<Mutex<GuiCore>>,
    creds: &[(CredentialKind, String)],
    status_message: Option<&str>,
    expected_acct_gen: Option<u64>,
) -> Result<
    (
        vessel_core::user::AccountState,
        std::path::PathBuf,
        Option<String>,
    ),
    String,
> {
    if let Some(exp) = expected_acct_gen {
        if vessel_core::vault_sync::current_account_generation() != exp {
            return Err("сессия аккаунта изменилась".to_string());
        }
    }
    let (secrets_file, auth_user_id) = {
        let core_g = super::common::lock_arc(core);
        let uid = match &core_g.account_state {
            vessel_core::user::AccountState::Authenticated { user_id, .. } => Some(user_id.clone()),
            _ => None,
        };
        (core_g.paths.secrets_file.clone(), uid)
    };
    let creds_owned: Vec<(CredentialKind, String)> = creds.to_vec();
    let secrets_file_io = secrets_file.clone();
    let session_token = vessel_core::session_guard::with_vault_sync_blocking(move |guard| {
        if let Some(exp) = expected_acct_gen {
            if guard.current_generation() != exp {
                return Err("сессия аккаунта изменилась".to_string());
            }
        }
        let secrets = vessel_core::secrets::SecretStore::new(secrets_file_io);
        for (kind, value) in &creds_owned {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                return Err("ключ пустой".to_string());
            }
            secrets
                .set(kind.secret_key(), trimmed)
                .map_err(|e| e.to_string())?;
            if let Some(ref uid) = auth_user_id {
                let ns_key =
                    vessel_core::vault_sync::account_secret_key(uid, kind.secret_key().name());
                let _ = secrets.set_named(&ns_key, trimmed);
            }
        }
        Ok(secrets.get_named("vessel-user-session").ok().flatten())
    })
    .await?;

    let account_state = {
        let mut core_g = super::common::lock_arc(core);
        if let Some(exp) = expected_acct_gen {
            if vessel_core::vault_sync::current_account_generation() != exp {
                return Err("сессия аккаунта изменилась".to_string());
            }
        }
        for (kind, _) in creds {
            core_g.runtime.apply_saved_credential_config(*kind);
            apply_credential_enabled_flag(&mut core_g, *kind);
        }
        core_g.app.config_dirty = true;
        if let Some(msg) = status_message {
            core_g.app.status_message = msg.to_string();
        }
        core_g.account_state.clone()
    };

    Ok((account_state, secrets_file, session_token))
}

/// Единый фоновый вотчер OAuth/cookie-входа для всех провайдеров.
/// - отслеживает активность (`is_auth_watcher_running`) для перезапуска после 15-мин таймаута;
/// - немедленно закрывает и очищает окно при захвате токена (до сетевого `vault_sync`),
///   поэтому отмена во время `vault_sync` никогда не оставляет окно висеть;
/// - пишет `SecretStore` строго в `spawn_blocking` вне `Mutex<GuiCore>`.
fn spawn_provider_auth_watcher<F, Fut>(
    app: AppHandle,
    core: Arc<Mutex<GuiCore>>,
    label: &'static str,
    log_tag: &'static str,
    poll_interval: std::time::Duration,
    max_attempts: u32,
    probe: F,
) where
    F: Fn(AppHandle, tauri::WebviewWindow) -> Fut + Send + Sync + 'static,
    Fut: std::future::Future<Output = Option<CapturedProviderAuth>> + Send + 'static,
{
    let (watcher_gen, mut cancel_rx, _running_guard) = begin_auth_watcher(label);
    let start_acct_gen = vessel_core::vault_sync::current_account_generation();
    tokio::spawn(async move {
        let _guard = _running_guard;
        for _attempt in 0..max_attempts {
            tokio::select! {
                _ = tokio::time::sleep(poll_interval) => {}
                _ = cancel_rx.changed() => {
                    vessel_core::dlog!("[{log_tag}] auth watcher superseded/cancelled");
                    return;
                }
            }
            if !is_auth_watcher_active(label, watcher_gen)
                || vessel_core::vault_sync::current_account_generation() != start_acct_gen
            {
                close_and_scrub_login_window(&app, label);
                return;
            }
            let Some(window) = app.get_webview_window(label) else {
                vessel_core::dlog!("[{log_tag}] auth window closed without login — cancelled");
                return;
            };
            if !window.is_visible().unwrap_or(false) {
                continue;
            }
            let Some(captured) = probe(app.clone(), window).await else {
                continue;
            };
            if !is_auth_watcher_active(label, watcher_gen)
                || vessel_core::vault_sync::current_account_generation() != start_acct_gen
            {
                close_and_scrub_login_window(&app, label);
                return;
            }

            // Закрываем и очищаем окно входа сразу после захвата учётных данных
            // до сетевого `vault_sync`, чтобы отмена на `vault_sync` не оставляла окно открытым.
            close_and_scrub_login_window(&app, label);

            let mut all_creds = Vec::with_capacity(1 + captured.extra_creds.len());
            all_creds.push((captured.primary_kind, captured.primary_value.clone()));
            all_creds.extend(captured.extra_creds);

            let Ok((account_state, secrets_file, session_token)) = persist_credentials_off_lock(
                &core,
                &all_creds,
                Some(captured.status_message),
                Some(start_acct_gen),
            )
            .await
            else {
                vessel_core::dlog!("[{log_tag}] failed to persist captured credentials (or account changed)");
                return;
            };

            if !is_auth_watcher_active(label, watcher_gen)
                || vessel_core::vault_sync::current_account_generation() != start_acct_gen
            {
                return;
            }
            let client = vault_client(&secrets_file)
                .await
                .map(|c| c.with_account_generation(start_acct_gen));
            if !is_auth_watcher_active(label, watcher_gen)
                || vessel_core::vault_sync::current_account_generation() != start_acct_gen
            {
                return;
            }
            let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
            let _ = vessel_core::vault_sync::sync_save_credential_for_gen(
                client.as_ref(),
                session_token.as_deref(),
                &account_state,
                captured.primary_kind,
                &captured.primary_value,
                &secrets,
                Some(start_acct_gen),
            )
            .await;

            vessel_core::dlog!("[{log_tag}] authenticated: credential saved, window closed");
            return;
        }
        vessel_core::dlog!("[{log_tag}] auth watcher timed out (15 min) — cancelled");
    });
}

fn spawn_spotify_cookie_watcher(app: AppHandle, core: Arc<Mutex<GuiCore>>) {
    spawn_provider_auth_watcher(
        app,
        core,
        "spotify_login",
        "spotify",
        std::time::Duration::from_millis(2000),
        450,
        |app, _window| async move {
            let cookie = tauri::async_runtime::spawn_blocking(move || {
                crate::webview_cookies::try_collect_spotify_cookies_once(&app).ok()
            })
            .await
            .ok()
            .flatten()?;
            let mut parts = Vec::new();
            for part in cookie.split(';') {
                let part = part.trim();
                let lower = part.to_ascii_lowercase();
                if lower.starts_with("sp_dc=") || lower.starts_with("sp_key=") {
                    parts.push(part.to_string());
                }
            }
            let cookie_line = parts.join("; ");
            if !cookie_line.to_ascii_lowercase().contains("sp_dc=") {
                return None;
            }
            vessel_core::dlog!(
                "[spotify] sp_dc detected ({} bytes) — saving",
                cookie_line.len()
            );
            Some(CapturedProviderAuth {
                primary_kind: CredentialKind::SpotifySpDc,
                primary_value: cookie_line,
                extra_creds: Vec::new(),
                status_message: "Spotify подключён",
            })
        },
    );
}

/// Открыто ли окно входа Spotify (для UI-поллинга автоподключения).
#[tauri::command]
pub async fn spotify_login_window_open(app: AppHandle) -> Result<bool, String> {
    Ok(app.get_webview_window("spotify_login").is_some())
}

/// Отменяет вход в Spotify: закрывает окно, мониторинг остановится сам.
#[tauri::command]
pub async fn spotify_auth_cancel(app: AppHandle) -> Result<(), String> {
    cancel_auth_watcher("spotify_login");
    close_and_scrub_login_window(&app, "spotify_login");
    vessel_core::dlog!("[spotify] auth cancelled by user");
    Ok(())
}

/// Ручной забор cookies — совместимость со старым UI.
#[tauri::command]
pub async fn spotify_capture_cookies(
    app: AppHandle,
    core: CoreState<'_>,
) -> Result<String, String> {
    let start_acct_gen = vessel_core::vault_sync::current_account_generation();
    let app_clone = app.clone();
    let cookie = tauri::async_runtime::spawn_blocking(move || {
        crate::webview_cookies::collect_spotify_cookies(&app_clone)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;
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

    cancel_auth_watcher("spotify_login");
    close_and_scrub_login_window(&app, "spotify_login");

    let (account_state, secrets_file, session_token) = persist_credentials_off_lock(
        core.inner(),
        &[(CredentialKind::SpotifySpDc, cookie_line.clone())],
        None,
        Some(start_acct_gen),
    )
    .await?;

    if vessel_core::vault_sync::current_account_generation() != start_acct_gen {
        return Err("сессия аккаунта изменилась".to_string());
    }
    let client = vault_client(&secrets_file)
        .await
        .map(|c| c.with_account_generation(start_acct_gen));
    let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
    let _ = vessel_core::vault_sync::sync_save_credential_for_gen(
        client.as_ref(),
        session_token.as_deref(),
        &account_state,
        CredentialKind::SpotifySpDc,
        &cookie_line,
        &secrets,
        Some(start_acct_gen),
    )
    .await;

    Ok("sp_dc сохранён".to_string())
}

/// Открывает изолированное окно браузера на странице входа в SoundCloud (https://soundcloud.com/signin).
#[tauri::command]
pub async fn soundcloud_browser_login(app: AppHandle, core: CoreState<'_>) -> Result<(), String> {
    let app_for_watcher = app.clone();
    let core_arc = core.inner().clone();
    open_or_focus_login_window(
        &app,
        "soundcloud_login",
        "SoundCloud — вход в аккаунт",
        "https://soundcloud.com/signin",
        (1000.0, 720.0),
        (600.0, 500.0),
        SOUNDCLOUD_LOGIN_DOMAINS,
        Some(SOUNDCLOUD_HOOK_JS),
        move || spawn_soundcloud_auth_watcher(app_for_watcher, core_arc),
    )
}

fn spawn_soundcloud_auth_watcher(app: AppHandle, core: Arc<Mutex<GuiCore>>) {
    spawn_provider_auth_watcher(
        app,
        core,
        "soundcloud_login",
        "soundcloud",
        std::time::Duration::from_millis(1500),
        600,
        |app, window| async move {
            let (oauth_token, client_id_from_cookie) =
                tauri::async_runtime::spawn_blocking(move || {
                    crate::webview_cookies::collect_soundcloud_auth(&app).ok()
                })
                .await
                .ok()
                .flatten()?;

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

            let mut extra_creds = Vec::new();
            if let Some(id) = client_id_from_cookie
                .map(|id| id.trim().to_string())
                .filter(|id| !id.is_empty())
            {
                extra_creds.push((CredentialKind::SoundCloudClientId, id));
            }
            Some(CapturedProviderAuth {
                primary_kind: CredentialKind::SoundCloudOAuthToken,
                primary_value: oauth_token,
                extra_creds,
                status_message: "SoundCloud аккаунт подключён",
            })
        },
    );
}

/// Открыто ли окно входа SoundCloud (для UI-поллинга автоподключения).
#[tauri::command]
pub async fn soundcloud_login_window_open(app: AppHandle) -> Result<bool, String> {
    Ok(app.get_webview_window("soundcloud_login").is_some())
}

/// Отменяет вход в SoundCloud: закрывает окно, мониторинг остановится сам.
#[tauri::command]
pub async fn soundcloud_auth_cancel(app: AppHandle) -> Result<(), String> {
    cancel_auth_watcher("soundcloud_login");
    close_and_scrub_login_window(&app, "soundcloud_login");
    vessel_core::dlog!("[soundcloud] auth cancelled by user");
    Ok(())
}

/// Открывает изолированное окно WebView со страницей входа Deezer.
#[tauri::command]
pub async fn deezer_browser_login(app: AppHandle, core: CoreState<'_>) -> Result<(), String> {
    let app_for_watcher = app.clone();
    let core_arc = core.inner().clone();
    open_or_focus_login_window(
        &app,
        "deezer_login",
        "Deezer — вход",
        "https://www.deezer.com/login",
        (1000.0, 720.0),
        (600.0, 500.0),
        DEEZER_LOGIN_DOMAINS,
        None,
        move || spawn_deezer_arl_watcher(app_for_watcher, core_arc),
    )
}

fn spawn_deezer_arl_watcher(app: AppHandle, core: Arc<Mutex<GuiCore>>) {
    spawn_provider_auth_watcher(
        app,
        core,
        "deezer_login",
        "deezer",
        std::time::Duration::from_millis(2000),
        450,
        |app, _window| async move {
            let arl = tauri::async_runtime::spawn_blocking(move || {
                crate::webview_cookies::try_collect_deezer_arl_once(&app).ok()
            })
            .await
            .ok()
            .flatten()?;
            vessel_core::dlog!("[deezer] arl detected ({} bytes) — saving", arl.len());
            Some(CapturedProviderAuth {
                primary_kind: CredentialKind::DeezerArl,
                primary_value: arl,
                extra_creds: Vec::new(),
                status_message: "Deezer подключён",
            })
        },
    );
}

/// Открыто ли окно входа Deezer (для UI-поллинга автоподключения).
#[tauri::command]
pub async fn deezer_login_window_open(app: AppHandle) -> Result<bool, String> {
    Ok(app.get_webview_window("deezer_login").is_some())
}

/// Отменяет вход в Deezer: закрывает окно, мониторинг остановится сам.
#[tauri::command]
pub async fn deezer_auth_cancel(app: AppHandle) -> Result<(), String> {
    cancel_auth_watcher("deezer_login");
    close_and_scrub_login_window(&app, "deezer_login");
    vessel_core::dlog!("[deezer] auth cancelled by user");
    Ok(())
}

const YANDEX_OAUTH_URL: &str = "https://oauth.yandex.ru/authorize?response_type=token&client_id=23cabbbdc6cd418abb4b39c32c41195d";

/// Открывает изолированный встроенный браузер для OAuth-входа в Яндекс Музыку.
#[tauri::command]
pub async fn yandex_browser_login(app: AppHandle, core: CoreState<'_>) -> Result<(), String> {
    let app_for_watcher = app.clone();
    let core_arc = core.inner().clone();
    open_or_focus_login_window(
        &app,
        "yandex_login",
        "Yandex Music — вход",
        YANDEX_OAUTH_URL,
        (960.0, 720.0),
        (560.0, 480.0),
        YANDEX_LOGIN_DOMAINS,
        None,
        move || spawn_yandex_oauth_watcher(app_for_watcher, core_arc),
    )
}

fn spawn_yandex_oauth_watcher(app: AppHandle, core: Arc<Mutex<GuiCore>>) {
    spawn_provider_auth_watcher(
        app,
        core,
        "yandex_login",
        "yandex",
        std::time::Duration::from_millis(800),
        1125,
        |_app, window| async move {
            let current_url = window.url().ok()?;
            if current_url.scheme() != "https" {
                return None;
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
                return None;
            }
            let url_str = current_url.as_str();
            if !url_str.contains("access_token=") {
                return None;
            }
            let token = extract_yandex_oauth_token(url_str).to_string();
            if token.is_empty() {
                return None;
            }
            vessel_core::dlog!(
                "[yandex] oauth token captured ({} bytes) — saving",
                token.len()
            );
            Some(CapturedProviderAuth {
                primary_kind: CredentialKind::YandexToken,
                primary_value: token,
                extra_creds: Vec::new(),
                status_message: "Yandex Music подключён",
            })
        },
    );
}

#[tauri::command]
pub async fn yandex_login_window_open(app: AppHandle) -> Result<bool, String> {
    Ok(app.get_webview_window("yandex_login").is_some())
}

#[tauri::command]
pub async fn yandex_auth_cancel(app: AppHandle) -> Result<(), String> {
    cancel_auth_watcher("yandex_login");
    close_and_scrub_login_window(&app, "yandex_login");
    vessel_core::dlog!("[yandex] auth cancelled by user");
    Ok(())
}

fn extract_yandex_oauth_token(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Ok(parsed) = url::Url::parse(trimmed) {
        if let Some(frag) = parsed.fragment() {
            for (k, v) in url::form_urlencoded::parse(frag.as_bytes()) {
                if k == "access_token" && !v.trim().is_empty() {
                    return v.trim().to_string();
                }
            }
        }
        for (k, v) in parsed.query_pairs() {
            if k == "access_token" && !v.trim().is_empty() {
                return v.trim().to_string();
            }
        }
    }
    trimmed
        .strip_prefix("OAuth ")
        .or_else(|| trimmed.strip_prefix("oauth "))
        .unwrap_or(trimmed)
        .trim()
        .to_string()
}

#[tauri::command]
pub async fn save_credential(
    core: CoreState<'_>,
    provider: String,
    value: String,
) -> Result<(), String> {
    let start_acct_gen = vessel_core::vault_sync::current_account_generation();
    let kind = credential_kind_from_str(&provider)?;
    let normalized_value;
    let value = if kind == CredentialKind::YandexToken {
        normalized_value = extract_yandex_oauth_token(&value);
        normalized_value.as_str()
    } else {
        value.trim()
    };
    if value.is_empty() {
        return Err("ключ пустой".to_string());
    }
    if value.len() > 8192 || value.chars().any(|c| c.is_control()) {
        return Err("некорректный формат ключа".to_string());
    }
    let (account_state, secrets_file, session_token) = persist_credentials_off_lock(
        core.inner(),
        &[(kind, value.to_string())],
        None,
        Some(start_acct_gen),
    )
    .await?;

    if vessel_core::vault_sync::current_account_generation() != start_acct_gen {
        return Err("сессия аккаунта изменилась".to_string());
    }
    let client = vault_client(&secrets_file)
        .await
        .map(|c| c.with_account_generation(start_acct_gen));
    let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
    if let Err(err) = vessel_core::vault_sync::sync_save_credential_for_gen(
        client.as_ref(),
        session_token.as_deref(),
        &account_state,
        kind,
        value,
        &secrets,
        Some(start_acct_gen),
    )
    .await
    {
        match err {
            vessel_core::remote::VaultTransportError::Conflict => {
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
    let secrets_file = {
        let core = lock(&core);
        core.paths.secrets_file.clone()
    };
    let secrets_file_io = secrets_file.clone();
    let value_opt = tokio::task::spawn_blocking(move || {
        let secrets = vessel_core::secrets::SecretStore::new(secrets_file_io);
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
        val.filter(|s| !s.trim().is_empty())
    })
    .await
    .map_err(|e| format!("ошибка чтения ключа: {e}"))?;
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
    let (start_acct_gen, account_state, secrets_file) = {
        let core = lock(&core);
        (
            vessel_core::vault_sync::current_account_generation(),
            core.account_state.clone(),
            core.paths.secrets_file.clone(),
        )
    };
    let account_state_io = account_state.clone();
    let secrets_file_io = secrets_file.clone();
    // Все DPAPI/keyring удаления — строго под `with_vault_sync_blocking` + проверка ACCOUNT_GENERATION.
    let session_token = vessel_core::session_guard::with_vault_sync_blocking(
        move |guard| -> Result<Option<String>, String> {
            if guard.current_generation() != start_acct_gen {
                return Err("сессия аккаунта изменилась".to_string());
            }
            let secrets = vessel_core::secrets::SecretStore::new(secrets_file_io);
            let related_keys: &[vessel_core::secrets::SecretKey] = match kind {
                CredentialKind::SoundCloudClientId | CredentialKind::SoundCloudOAuthToken => &[
                    vessel_core::secrets::SecretKey::SoundCloudOAuthToken,
                    vessel_core::secrets::SecretKey::SoundCloudClientIdOverride,
                    vessel_core::secrets::SecretKey::SoundCloudClientId,
                ],
                CredentialKind::SpotifySpDc | CredentialKind::SpotifyOAuthRefreshToken => &[
                    vessel_core::secrets::SecretKey::SpotifySpDc,
                    vessel_core::secrets::SecretKey::SpotifyOAuthRefreshToken,
                ],
                CredentialKind::YouTubeCookie | CredentialKind::YouTubeOAuthRefresh => &[
                    vessel_core::secrets::SecretKey::YouTubeCookie,
                    vessel_core::secrets::SecretKey::YouTubeOAuthRefresh,
                ],
                _ => &[],
            };
            if let vessel_core::user::AccountState::Authenticated { user_id, .. } =
                &account_state_io
            {
                let ns_key =
                    vessel_core::vault_sync::account_secret_key(user_id, kind.secret_key().name());
                let _ = secrets.remove_named(&ns_key);
                for rel in related_keys {
                    let k = vessel_core::vault_sync::account_secret_key(user_id, rel.name());
                    let _ = secrets.remove_named(&k);
                }
            }
            // Чистим все связанные runtime-ключи (в т.ч. в гостевом режиме для SoundCloud OAuth/ClientId).
            vessel_core::runtime::Runtime::remove_credential_from_store(&secrets, kind.secret_key())
                .map_err(|e| e.to_string())?;
            for rel in related_keys {
                if *rel != kind.secret_key() {
                    let _ = vessel_core::runtime::Runtime::remove_credential_from_store(
                        &secrets, *rel,
                    );
                }
            }
            Ok(secrets.get_named("vessel-user-session").ok().flatten())
        },
    )
    .await?;

    {
        let mut core = lock(&core);
        if vessel_core::vault_sync::current_account_generation() != start_acct_gen {
            return Ok(());
        }
        core.runtime.reload_providers();
        core.app.config_dirty = true;
        core.invalidate_state();
    }

    if vessel_core::vault_sync::current_account_generation() != start_acct_gen {
        return Ok(());
    }
    let client = vault_client(&secrets_file)
        .await
        .map(|c| c.with_account_generation(start_acct_gen));
    let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
    if let Err(err) = vessel_core::vault_sync::sync_delete_credential_for_gen(
        client.as_ref(),
        session_token.as_deref(),
        &account_state,
        kind,
        &secrets,
        Some(start_acct_gen),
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
