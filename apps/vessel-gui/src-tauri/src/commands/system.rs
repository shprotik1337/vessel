use serde::Serialize;
use tauri::{AppHandle, Emitter};

use super::common::{
    approve_picked_file, approve_picked_folder, detect_safe_raster_mime, file_path_to_string, lock,
    verify_approved_picked_file, CoreState,
};
use crate::GuiCore;

#[tauri::command]
pub async fn reset_settings(core: CoreState<'_>) -> Result<(), String> {
    let mut core = lock(&core);
    let defaults = vessel_core::config::AppConfig::default();
    core.config.volume_percent = defaults.volume_percent;
    core.config.global_hotkeys_enabled = false;
    core.config.auto_fallback = defaults.auto_fallback;
    core.config.auto_cache = defaults.auto_cache;
    core.config.customization = None;
    core.config.user_presets = None;
    core.runtime.set_auto_fallback(defaults.auto_fallback);
    core.runtime.set_auto_cache(defaults.auto_cache);
    core.app.player.volume_percent = defaults.volume_percent;
    core.app
        .gui_dispatch(vessel_core::effect::AppEffect::SetVolume(
            defaults.volume_percent,
        ));
    core.app.config_dirty = true;
    Ok(())
}

#[tauri::command]
pub async fn reset_data(core: CoreState<'_>) -> Result<(), String> {
    let mut core = lock(&core);
    core.storage.clear_all().map_err(|e| e.to_string())?;
    core.app.control_stop();
    core.app.gui_clear_history();
    core.app.queue.clear();
    core.app.unshuffled_queue = None;
    core.app.queue_index = None;
    core.app.now_playing = None;
    core.app.library.clear();
    core.app.playlists.clear();
    core.config.customization = None;
    core.config.user_presets = None;
    core.app.queue_dirty = true;
    core.app.playlists_dirty = true;
    core.app.config_dirty = true;
    Ok(())
}

/// Возвращает текущий язык интерфейса ("ru" | "en").
#[tauri::command]
pub async fn get_language(core: CoreState<'_>) -> Result<String, String> {
    let core = lock(&core);
    Ok(core.config.language.clone())
}

/// Сохраняет язык интерфейса ("ru" | "en").
#[tauri::command]
pub async fn set_language(core: CoreState<'_>, language: String) -> Result<(), String> {
    let mut core = lock(&core);
    core.config.language = match language.as_str() {
        "en" => "en".to_string(),
        _ => "ru".to_string(),
    };
    core.app.config_dirty = true;
    Ok(())
}

#[tauri::command]
pub async fn get_discord_rpc(core: CoreState<'_>) -> Result<bool, String> {
    let core = lock(&core);
    Ok(core.config.discord_rpc)
}

#[tauri::command]
pub async fn set_discord_rpc(core: CoreState<'_>, enabled: bool) -> Result<(), String> {
    let mut core = lock(&core);
    core.config.discord_rpc = enabled;
    core.config
        .save(&core.paths)
        .map_err(|e| format!("{e:#}"))?;
    core.app.config_dirty = true;
    Ok(())
}

#[tauri::command]
pub async fn get_discord_rpc_settings(
    core: CoreState<'_>,
) -> Result<vessel_core::config::DiscordRpcSettings, String> {
    let core = lock(&core);
    Ok(core.config.discord_rpc_settings.clone())
}

#[tauri::command]
pub async fn set_discord_rpc_settings(
    core: CoreState<'_>,
    mut settings: vessel_core::config::DiscordRpcSettings,
) -> Result<vessel_core::config::DiscordRpcSettings, String> {
    let trimmed_art = settings.custom_artwork_url.trim().to_string();
    if !trimmed_art.is_empty() {
        if trimmed_art.len() > 256 {
            return Err("URL обложки Discord не должен превышать 256 символов.".to_string());
        }
        if trimmed_art.chars().any(|c| c.is_control()) {
            return Err("URL обложки Discord содержит недопустимые управляющие символы.".to_string());
        }
        let parsed = url::Url::parse(&trimmed_art).map_err(|_| {
            "URL обложки Discord должен быть корректным https:// адресом.".to_string()
        })?;
        let host_ok = parsed
            .host_str()
            .is_some_and(|h| !h.is_empty() && h.contains('.'));
        if parsed.scheme() != "https"
            || !host_ok
            || !parsed.username().is_empty()
            || parsed.password().is_some()
        {
            return Err(
                "URL обложки Discord должен начинаться с https://, содержать корректный хост и не включать учётные данные."
                    .to_string(),
            );
        }
        settings.custom_artwork_url = parsed.to_string();
    } else {
        settings.custom_artwork_url = String::new();
    }

    let mut core = lock(&core);
    core.config.discord_rpc_settings = settings.clone();
    core.config
        .save(&core.paths)
        .map_err(|e| format!("{e:#}"))?;
    core.app.config_dirty = true;
    Ok(settings)
}

// ---------- Нативные диалоги и проводник ----------

#[tauri::command]
pub async fn pick_folder(app: AppHandle) -> Result<Option<String>, String> {
    let picked = tauri::async_runtime::spawn_blocking(move || {
        use tauri_plugin_dialog::DialogExt;
        app.dialog()
            .file()
            .blocking_pick_folder()
            .map(file_path_to_string)
    })
    .await
    .map_err(|e| e.to_string())?;
    if let Some(ref p) = picked {
        approve_picked_folder(p);
    }
    Ok(picked)
}

#[tauri::command]
pub async fn pick_file(
    app: AppHandle,
    extensions: Option<Vec<String>>,
) -> Result<Option<String>, String> {
    let picked = tauri::async_runtime::spawn_blocking(move || {
        use tauri_plugin_dialog::DialogExt;
        let mut dialog = app.dialog().file();
        if let Some(exts) = extensions {
            if !exts.is_empty() {
                dialog = dialog.add_filter(
                    "Файлы",
                    &exts.iter().map(String::as_str).collect::<Vec<_>>(),
                );
            }
        }
        dialog.blocking_pick_file().map(file_path_to_string)
    })
    .await
    .map_err(|e| e.to_string())?;
    if let Some(ref p) = picked {
        approve_picked_file(p);
    }
    Ok(picked)
}

#[tauri::command]
pub async fn save_file_as(
    app: AppHandle,
    default_name: Option<String>,
    extensions: Option<Vec<String>>,
) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        use tauri_plugin_dialog::DialogExt;
        let mut dialog = app.dialog().file();
        if let Some(name) = default_name {
            dialog = dialog.set_file_name(name);
        }
        if let Some(exts) = extensions {
            if !exts.is_empty() {
                dialog = dialog.add_filter(
                    "Файлы",
                    &exts.iter().map(String::as_str).collect::<Vec<_>>(),
                );
            }
        }
        dialog.blocking_save_file().map(file_path_to_string)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn open_app_folder(
    app: AppHandle,
    core: CoreState<'_>,
    folder: String,
) -> Result<(), String> {
    use std::path::PathBuf;
    use tauri_plugin_opener::OpenerExt;

    let target_dir: PathBuf = {
        let core_guard = lock(&core);
        match folder.trim() {
            "downloads" => PathBuf::from(super::downloads::resolve_download_dir(&core_guard)),
            "cache" => PathBuf::from(super::downloads::resolve_track_cache_dir(&core_guard)),
            "data" => core_guard.paths.data_dir.clone(),
            _ => return Err("Недопустимая категория папки приложения".to_string()),
        }
    };

    let raw = target_dir.to_string_lossy();
    if raw.starts_with(r"\\") || raw.starts_with("//") {
        return Err("Сетевые UNC-пути запрещены".to_string());
    }
    if !target_dir.exists() {
        std::fs::create_dir_all(&target_dir)
            .map_err(|e| format!("Не удалось создать папку: {e}"))?;
    }
    let meta = std::fs::symlink_metadata(&target_dir)
        .map_err(|e| format!("Не удалось проверить папку: {e}"))?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err("Целевой путь не является безопасной директорией".to_string());
    }
    let canon = std::fs::canonicalize(&target_dir).unwrap_or(target_dir);
    app.opener()
        .open_path(canon.display().to_string(), None::<String>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn open_url(app: AppHandle, url: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let parsed = url::Url::parse(url.trim()).map_err(|_| "Некорректный URL".to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Разрешены только http/https ссылки".to_string());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("URL не должен содержать учётные данные".to_string());
    }
    app.opener()
        .open_url(parsed.as_str().to_string(), None::<String>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_data_dir(core: CoreState<'_>) -> Result<String, String> {
    let core = lock(&core);
    Ok(core.paths.data_dir.display().to_string())
}

#[tauri::command]
pub async fn get_database_path(core: CoreState<'_>) -> Result<String, String> {
    let core = lock(&core);
    Ok(core.paths.database_file.display().to_string())
}

// ---------- Безопасное автообновление (Ed25519 + SHA-256, fail-closed) ----------

const MAX_UPDATE_INSTALLER_BYTES: u64 = 250 * 1024 * 1024;
const MAX_UPDATE_REDIRECTS: usize = 5;

/// Приватный каталог приложения для staging-файлов автообновления (вместо общего `%TEMP%`).
pub fn update_staging_root(cache_dir: &std::path::Path) -> std::path::PathBuf {
    cache_dir.join("updates")
}

/// Удаляет устаревшие папки staging-установщиков из приватного каталога обновлений при запуске.
pub fn sweep_stale_update_staging_dirs(cache_dir: &std::path::Path) {
    let root = update_staging_root(cache_dir);
    let Ok(meta) = std::fs::symlink_metadata(&root) else {
        return;
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return;
    }
    if let Ok(entries) = std::fs::read_dir(&root) {
        for entry in entries.flatten() {
            let p = entry.path();
            if let Ok(m) = std::fs::symlink_metadata(&p) {
                if m.file_type().is_symlink() {
                    continue;
                }
                if m.is_dir() {
                    let _ = std::fs::remove_dir_all(&p);
                } else if m.is_file() {
                    let _ = std::fs::remove_file(&p);
                }
            }
        }
    }
}

fn is_allowed_github_redirect_url(url: &url::Url) -> bool {
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let h = host.trim_end_matches('.').to_ascii_lowercase();
    h == "github.com"
        || h == "objects.githubusercontent.com"
        || h == "release-assets.githubusercontent.com"
        || h.ends_with(".githubusercontent.com")
}

async fn download_verified_installer_to_private_dir<F>(
    updates_root: &std::path::Path,
    download_url: &str,
    installer_name: &str,
    expected_sha256: &str,
    mut on_progress: F,
) -> Result<std::path::PathBuf, String>
where
    F: FnMut(u64, Option<u64>),
{
    use sha2::{Digest, Sha256};

    if !vessel_core::updater::is_allowed_release_asset_url(download_url) {
        return Err("недоверенный URL установщика".to_string());
    }
    if !vessel_core::updater::is_safe_installer_filename(installer_name) {
        return Err("недопустимое имя файла установщика".to_string());
    }
    let expected = expected_sha256.trim().to_ascii_lowercase();
    if expected.len() != 64 || !expected.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("некорректный ожидаемый SHA-256 установщика".to_string());
    }

    if updates_root.exists() {
        let meta = std::fs::symlink_metadata(updates_root)
            .map_err(|e| format!("Не удалось проверить каталог обновлений: {e}"))?;
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return Err("Каталог обновлений не является безопасной директорией".to_string());
        }
    }
    tokio::fs::create_dir_all(updates_root)
        .await
        .map_err(|e| format!("Не удалось создать приватный каталог обновлений: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(updates_root, std::fs::Permissions::from_mode(0o700));
    }

    // shared_download_client() использует Policy::none() (каждый редирект проверяем вручную).
    let client = vessel_core::provider::download::shared_download_client();
    let user_agent = format!("Vessel-Desktop-Updater/{}", vessel_core::APP_VERSION);
    let mut current = url::Url::parse(download_url)
        .map_err(|_| "некорректный URL релиза".to_string())?;
    if !is_allowed_github_redirect_url(&current) {
        return Err("недопустимый домен загрузки обновления".to_string());
    }

    let mut resp_opt = None;
    for _ in 0..=MAX_UPDATE_REDIRECTS {
        let resp = client
            .get(current.clone())
            .header("User-Agent", &user_agent)
            .send()
            .await
            .map_err(|e| format!("ошибка соединения с GitHub Releases: {e}"))?;
        if resp.status().is_redirection() {
            let loc = resp
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| "пустой заголовок редиректа GitHub".to_string())?;
            let next = current
                .join(loc)
                .map_err(|_| "некорректный адрес редиректа GitHub".to_string())?;
            if !is_allowed_github_redirect_url(&next) {
                return Err("редирект обновления уводит на недоверенный хост".to_string());
            }
            current = next;
            continue;
        }
        resp_opt = Some(resp);
        break;
    }
    let mut resp = resp_opt
        .ok_or_else(|| "превышено число редиректов при обращении к GitHub Releases".to_string())?;
    if !resp.status().is_success() {
        return Err(format!("сервер загрузки вернул HTTP {}", resp.status()));
    }

    let total_opt = resp.content_length();
    if let Some(total) = total_opt {
        if total <= 1024 || total > MAX_UPDATE_INSTALLER_BYTES {
            return Err(format!(
                "недопустимый размер загружаемого файла ({total} байт)"
            ));
        }
    }

    let staging_dir = updates_root.join(format!(
        "vessel-update-{}",
        uuid::Uuid::new_v4().simple()
    ));
    tokio::fs::create_dir_all(&staging_dir)
        .await
        .map_err(|e| format!("не удалось создать временную папку обновления: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&staging_dir, std::fs::Permissions::from_mode(0o700));
    }

    let part_path = staging_dir.join(format!("{installer_name}.part"));
    let final_path = staging_dir.join(installer_name);

    let download_res: Result<(), String> = async {
        use tokio::io::AsyncWriteExt;
        let mut file = tokio::fs::File::create(&part_path)
            .await
            .map_err(|e| format!("не удалось создать временный файл установщика: {e}"))?;
        let mut hasher = Sha256::new();
        let mut downloaded: u64 = 0;
        let mut head_magic = [0u8; 2];
        let mut head_filled = 0usize;

        on_progress(0, total_opt);

        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|e| format!("обрыв соединения при скачивании обновления: {e}"))?
        {
            if chunk.is_empty() {
                continue;
            }
            downloaded = downloaded
                .checked_add(chunk.len() as u64)
                .ok_or_else(|| "переполнение счётчика загрузки".to_string())?;
            if downloaded > MAX_UPDATE_INSTALLER_BYTES {
                return Err("превышен максимальный размер установщика".to_string());
            }
            while head_filled < 2 && head_filled < chunk.len() {
                head_magic[head_filled] = chunk[head_filled];
                head_filled += 1;
            }
            hasher.update(&chunk);
            file.write_all(&chunk)
                .await
                .map_err(|e| format!("ошибка записи файла обновления на диск: {e}"))?;
            on_progress(downloaded, total_opt);
        }

        file.flush()
            .await
            .map_err(|e| format!("ошибка сброса буфера файла: {e}"))?;
        file.sync_all()
            .await
            .map_err(|e| format!("ошибка синхронизации файла на диске: {e}"))?;
        drop(file);

        if downloaded <= 1024 || head_filled != 2 || &head_magic != b"MZ" {
            return Err(
                "скачанный файл не является корректным исполняемым файлом Windows (PE)".to_string(),
            );
        }

        let actual_hex = hex::encode(hasher.finalize());
        if !actual_hex.eq_ignore_ascii_case(&expected) {
            return Err(format!(
                "контрольная сумма SHA-256 скачанного файла ({actual_hex}) НЕ совпадает с подписанным манифестом ({expected})!"
            ));
        }

        tokio::fs::rename(&part_path, &final_path)
            .await
            .map_err(|e| format!("не удалось финализировать проверенный файл установщика: {e}"))?;
        Ok(())
    }
    .await;

    if let Err(err) = download_res {
        let _ = tokio::fs::remove_dir_all(&staging_dir).await;
        return Err(err);
    }

    Ok(final_path)
}

static VERIFIED_UPDATE_CACHE: std::sync::OnceLock<
    std::sync::Mutex<Option<vessel_core::updater::VerifiedUpdateInfo>>,
> = std::sync::OnceLock::new();

fn verified_update_cache(
) -> &'static std::sync::Mutex<Option<vessel_core::updater::VerifiedUpdateInfo>> {
    VERIFIED_UPDATE_CACHE.get_or_init(|| std::sync::Mutex::new(None))
}

#[derive(Serialize, Clone)]
pub struct UpdateProgressPayload {
    pub downloaded: u64,
    pub total: Option<u64>,
    pub percent: Option<f32>,
    pub stage: String,
}

#[tauri::command]
pub async fn check_app_update() -> Result<Option<vessel_core::updater::VerifiedUpdateInfo>, String> {
    let info = vessel_core::updater::check_for_verified_update(env!("CARGO_PKG_VERSION"))
        .await
        .map_err(|e| format!("{e:#}"))?;
    if let Ok(mut guard) = verified_update_cache().lock() {
        *guard = info
            .as_ref()
            .filter(|u| u.has_update && u.signature_verified)
            .cloned();
    }
    Ok(info)
}

#[tauri::command]
pub async fn install_verified_update(
    app: AppHandle,
    core: CoreState<'_>,
    download_url: String,
    installer_name: String,
    expected_sha256: String,
) -> Result<(), String> {
    // Доверяем ТОЛЬКО релизу, подтверждённому Ed25519-подписью на стороне Rust в `check_app_update`.
    let verified = {
        let guard = verified_update_cache()
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        guard
            .clone()
            .filter(|u| u.has_update && u.signature_verified)
            .ok_or_else(|| {
                "Обновление заблокировано: сначала выполните проверку обновлений с подтверждением подписи Ed25519"
                    .to_string()
            })?
    };

    if download_url.trim() != verified.download_url
        || installer_name.trim() != verified.installer_name
        || !expected_sha256
            .trim()
            .eq_ignore_ascii_case(&verified.installer_sha256)
    {
        return Err(
            "Обновление заблокировано: параметры IPC не совпадают с проверенным Ed25519-манифестом"
                .to_string(),
        );
    }

    let updates_root = {
        let core = lock(&core);
        update_staging_root(&core.paths.cache_dir)
    };

    let app_for_progress = app.clone();
    let mut last_emit = std::time::Instant::now()
        .checked_sub(std::time::Duration::from_secs(1))
        .unwrap_or_else(std::time::Instant::now);

    let verified_path = download_verified_installer_to_private_dir(
        &updates_root,
        &verified.download_url,
        &verified.installer_name,
        &verified.installer_sha256,
        move |downloaded, total| {
            let is_done = total.is_some_and(|t| downloaded >= t);
            if !is_done && last_emit.elapsed() < std::time::Duration::from_millis(120) {
                return;
            }
            last_emit = std::time::Instant::now();
            let percent = total.and_then(|t| {
                if t > 0 {
                    Some(((downloaded as f64 / t as f64) * 100.0).clamp(0.0, 100.0) as f32)
                } else {
                    None
                }
            });
            let _ = app_for_progress.emit(
                "vessel://update-progress",
                UpdateProgressPayload {
                    downloaded,
                    total,
                    percent,
                    stage: if is_done {
                        "verifying".to_string()
                    } else {
                        "downloading".to_string()
                    },
                },
            );
        },
    )
    .await?;

    let _ = app.emit(
        "vessel://update-progress",
        UpdateProgressPayload {
            downloaded: 0,
            total: None,
            percent: Some(100.0),
            stage: "launching".to_string(),
        },
    );

    std::process::Command::new(&verified_path)
        .spawn()
        .map_err(|e| format!("Не удалось запустить проверенный установщик: {e}"))?;

    tokio::time::sleep(std::time::Duration::from_millis(350)).await;
    app.exit(0);
    Ok(())
}

// ---------- Vessel Server ----------

#[derive(Serialize)]
pub struct VesselServerView {
    pub id: String,
    pub name: String,
    pub url: String,
    pub has_token: bool,
    /// Сегменты провайдеров, маршрутизированных на этот сервер.
    pub providers: Vec<String>,
}

fn vessel_secret_name(id: &str) -> String {
    format!("vessel-server:{id}")
}

fn server_view(
    core: &GuiCore,
    server: &vessel_core::config::VesselServerConfig,
) -> VesselServerView {
    let prefix = format!("server:{}", server.id);
    let routed = core
        .config
        .provider_routing
        .iter()
        .filter(|(_, target)| **target == prefix)
        .map(|(segment, _)| segment.clone())
        .collect();
    let display_url = if server.id == vessel_core::config::OFFICIAL_SERVER_ID {
        vessel_core::config::resolve_official_server_url(&server.url)
    } else {
        server.url.clone()
    };
    VesselServerView {
        id: server.id.clone(),
        name: server.name.clone(),
        url: display_url,
        has_token: server.id == vessel_core::config::OFFICIAL_SERVER_ID
            || core
                .runtime
                .get_named_secret(&vessel_secret_name(&server.id))
                .ok()
                .flatten()
                .is_some_and(|token| !token.is_empty()),
        providers: routed,
    }
}

fn server_client(
    core: &GuiCore,
    server_id: &str,
) -> Result<vessel_core::provider::remote::ServerClient, String> {
    let config_server = core
        .config
        .vessel_servers
        .iter()
        .find(|s| s.id == server_id)
        .ok_or_else(|| "сервер не найден".to_string())?;
    let is_official = server_id == vessel_core::config::OFFICIAL_SERVER_ID;
    let token = if is_official {
        String::new()
    } else {
        core.runtime
            .get_named_secret(&vessel_secret_name(server_id))
            .map_err(|e| e.to_string())?
            .unwrap_or_default()
    };
    if is_official {
        let server_url = vessel_core::config::resolve_official_server_url(&config_server.url);
        vessel_core::provider::remote::ServerClient::official(&server_url, &token)
            .map_err(|e| format!("{e:#}"))
    } else {
        vessel_core::provider::remote::ServerClient::new(&config_server.url, &token)
            .map_err(|e| format!("{e:#}"))
    }
}

/// Проверка Ed25519-подписи манифеста релиза (`SHA256SUMS.txt` + `SHA256SUMS.txt.sig`)
/// встроенным публичным ключом Vessel.
#[tauri::command]
pub fn verify_release_signature(manifest_text: String, signature_hex: String) -> bool {
    vessel_core::config::verify_release_manifest_signature(
        manifest_text.as_bytes(),
        &signature_hex,
    )
}

/// Подключённые экземпляры Vessel Server + кто на них маршрутизирован.
#[tauri::command]
pub fn vessel_servers(core: CoreState<'_>) -> Result<Vec<VesselServerView>, String> {
    let core = lock(&core);
    Ok(core
        .config
        .vessel_servers
        .iter()
        .map(|s| server_view(&core, s))
        .collect())
}

/// Все маршруты «провайдер → локально/сервер».
#[tauri::command]
pub fn vessel_routes(
    core: CoreState<'_>,
) -> Result<std::collections::BTreeMap<String, String>, String> {
    let core = lock(&core);
    Ok(core.config.provider_routing.clone())
}

/// Проба чужого сервера по url+токену (до сохранения) — capabilities как рукопожатие.
#[tauri::command]
pub async fn vessel_server_probe(
    core: CoreState<'_>,
    id: Option<String>,
    url: Option<String>,
    token: Option<String>,
) -> Result<serde_json::Value, String> {
    if id.as_deref() == Some(vessel_core::config::OFFICIAL_SERVER_ID) {
        let _ = vessel_core::config::resolve_best_official_server_url().await;
    }
    let mut validated_url: Option<String> = None;
    if id.is_none() {
        if let Some(ref raw_url) = url {
            let allow_loopback = cfg!(debug_assertions);
            let require_https = !cfg!(debug_assertions);
            let (parsed, resolved_addrs) =
                vessel_core::config::validate_public_url_resolved(raw_url, require_https, allow_loopback)
                    .await
                    .map_err(|e| format!("Небезопасный адрес сервера: {e}"))?;
            if resolved_addrs.is_empty() {
                return Err("Небезопасный адрес сервера: DNS не вернул публичных адресов".to_string());
            }
            validated_url = Some(parsed.as_str().trim_end_matches('/').to_string());
        }
    }
    let arc = core.inner().clone();
    let client = {
        let core = arc.lock().unwrap_or_else(|p| p.into_inner());
        match (&id, &validated_url) {
            (Some(id), _) => server_client(&core, id)?,
            (None, Some(url)) => vessel_core::provider::remote::ServerClient::new(
                url,
                token.as_deref().unwrap_or_default(),
            )
            .map_err(|e| format!("{e:#}"))?,
            _ => return Err("нужен id сервера или url".to_string()),
        }
    };
    let info = client.info().await.map_err(|e| format!("{e:#}"))?;
    Ok(serde_json::json!({
        "name": info.name,
        "version": info.version,
        "api_version": info.api_version,
        "providers": info.providers,
        "capabilities": {
            "processing": info.capabilities.processing,
            "user_storage": info.capabilities.user_storage,
            "playback_relay": info.capabilities.playback_relay,
        },
    }))
}

/// Добавить и проверить сервер (рукопожатие обязательно).
#[tauri::command]
pub async fn vessel_server_add(
    core: CoreState<'_>,
    name: String,
    url: String,
    token: String,
) -> Result<VesselServerView, String> {
    if name.trim().is_empty() {
        return Err("нужно название сервера".to_string());
    }
    let url = url.trim().trim_end_matches('/').to_string();
    let allow_loopback = cfg!(debug_assertions);
    let require_https = !cfg!(debug_assertions);
    let (parsed, resolved_addrs) =
        vessel_core::config::validate_public_url_resolved(&url, require_https, allow_loopback)
            .await
            .map_err(|e| format!("Небезопасный адрес сервера: {e}"))?;
    if resolved_addrs.is_empty() {
        return Err("Небезопасный адрес сервера: DNS не вернул публичных адресов".to_string());
    }
    let url = parsed.as_str().trim_end_matches('/').to_string();
    let client = vessel_core::provider::remote::ServerClient::new(&url, token.trim())
        .map_err(|e| format!("{e:#}"))?;
    client.info().await.map_err(|error| {
        format!("Vessel Server не ответил: {error:#} — проверь адрес, токен и что сервер запущен")
    })?;
    let arc = core.inner().clone();
    let mut core = arc.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    // Стабильный id из URL: повторное добавление того же сервера даёт тот же id,
    // токен не теряется в keyring/файле и маршруты не «протухают».
    let id = stable_server_id(&url);
    core.runtime
        .save_named_secret(&vessel_secret_name(&id), token.trim())
        .map_err(|e| e.to_string())?;
    if let Some(existing) = core.config.vessel_servers.iter_mut().find(|s| s.id == id) {
        existing.name = name.trim().to_string();
        existing.url = url.clone();
    } else {
        core.config
            .vessel_servers
            .push(vessel_core::config::VesselServerConfig {
                id: id.clone(),
                name: name.trim().to_string(),
                url,
            });
    }
    core.config
        .save(&core.paths)
        .map_err(|e| format!("{e:#}"))?;
    core.app.config_dirty = true;
    let view = core
        .config
        .vessel_servers
        .iter()
        .find(|s| s.id == id)
        .map(|s| server_view(&core, s))
        .ok_or_else(|| "не удалось сохранить сервер".to_string())?;
    let config_clone = core.config.clone();
    core.runtime.sync_config(&config_clone);
    core.last_state_hash = 0;
    Ok(view)
}

/// Детерминированный id экземпляра Vessel Server из его URL (sha256, первые 16 hex).
fn stable_server_id(url: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(url.as_bytes());
    hex::encode(hasher.finalize())[..16].to_string()
}

#[tauri::command]
pub fn vessel_server_remove(core: CoreState<'_>, id: String) -> Result<(), String> {
    let mut core = lock(&core);
    core.config.vessel_servers.retain(|s| s.id != id);
    let prefix = format!("server:{id}");
    core.config
        .provider_routing
        .retain(|_, target| target != &prefix);
    let _ = core.runtime.remove_named_secret(&vessel_secret_name(&id));
    core.config
        .save(&core.paths)
        .map_err(|e| format!("{e:#}"))?;
    core.app.config_dirty = true;
    let config_clone = core.config.clone();
    core.runtime.sync_config(&config_clone);
    core.last_state_hash = 0;
    Ok(())
}

/// Сменить место исполнения провайдера: "local" или "server:<id>".
#[tauri::command]
pub fn vessel_route_set(
    core: CoreState<'_>,
    provider: String,
    target: String,
) -> Result<(), String> {
    if vessel_core::protocol::kind_from_segment(&provider).is_none() && provider != "lyrics" {
        return Err(format!("неизвестный провайдер «{provider}»"));
    }
    let mut core = lock(&core);
    if target == "local" || target.is_empty() {
        core.config.provider_routing.remove(&provider);
    } else {
        let Some(id) = target.strip_prefix("server:") else {
            return Err("маршрут должен быть «local» или «server:<id>»".to_string());
        };
        if !core.config.vessel_servers.iter().any(|s| s.id == id) {
            return Err("такого сервера нет — сначала добавь его".to_string());
        }
        core.config
            .provider_routing
            .insert(provider.clone(), target.clone());
    }
    core.config
        .save(&core.paths)
        .map_err(|e| format!("{e:#}"))?;
    core.app.config_dirty = true;
    let config_clone = core.config.clone();
    core.runtime.sync_config(&config_clone);
    core.last_state_hash = 0;
    Ok(())
}

const MAX_LOCAL_IMAGE_BYTES: u64 = 15 * 1024 * 1024;

fn allowed_image_ext_and_mime(path: &str) -> Result<(&'static str, &'static str), String> {
    let ext = std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "png" => Ok(("png", "image/png")),
        "jpg" | "jpeg" => Ok(("jpg", "image/jpeg")),
        "webp" => Ok(("webp", "image/webp")),
        "gif" => Ok(("gif", "image/gif")),
        "bmp" => Ok(("bmp", "image/bmp")),
        _ => Err("Неподдерживаемый формат изображения (разрешены PNG, JPG, WEBP, GIF, BMP)".to_string()),
    }
}

/// Прочитать изображение с диска (строго выбранное через pick_file) и вернуть data URL base64
#[tauri::command]
pub async fn load_image_as_data_url(path: String) -> Result<String, String> {
    use base64::Engine;
    let _ = allowed_image_ext_and_mime(&path)?;
    let approved_path = verify_approved_picked_file(&path)?;
    let meta = tokio::fs::symlink_metadata(&approved_path)
        .await
        .map_err(|e| format!("Не удалось прочитать файл изображения: {e}"))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err("Указанный путь не является обычным файлом".to_string());
    }
    if meta.len() > MAX_LOCAL_IMAGE_BYTES {
        return Err("Файл изображения слишком большой (максимум 15 МБ)".to_string());
    }
    let bytes = tokio::fs::read(&approved_path)
        .await
        .map_err(|e| format!("Не удалось прочитать файл изображения: {e}"))?;
    let detected_mime = detect_safe_raster_mime(&bytes)
        .ok_or_else(|| "Файл не является корректным растровым изображением".to_string())?;

    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Ok(format!("data:{detected_mime};base64,{b64}"))
}

/// Сохранить пользовательские обои (строго выбранные через pick_file) в папку данных
#[tauri::command]
pub async fn save_custom_wallpaper(
    core: CoreState<'_>,
    source_path: String,
) -> Result<String, String> {
    let (ext, _) = allowed_image_ext_and_mime(&source_path)?;
    let approved_path = verify_approved_picked_file(&source_path)?;
    let meta = tokio::fs::symlink_metadata(&approved_path)
        .await
        .map_err(|e| format!("Не удалось прочитать файл обоев: {e}"))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err("Указанный путь не является обычным файлом".to_string());
    }
    if meta.len() > MAX_LOCAL_IMAGE_BYTES {
        return Err("Файл обоев слишком большой (максимум 15 МБ)".to_string());
    }
    let bytes = tokio::fs::read(&approved_path)
        .await
        .map_err(|e| format!("Не удалось прочитать файл обоев: {e}"))?;
    if detect_safe_raster_mime(&bytes).is_none() {
        return Err("Файл обоев не является корректным растровым изображением".to_string());
    }
    let wallpapers_dir = {
        let core = lock(&core);
        core.paths.data_dir.join("wallpapers")
    };
    tokio::fs::create_dir_all(&wallpapers_dir)
        .await
        .map_err(|e| format!("Не удалось создать директорию для обоев: {e}"))?;

    let unique_suffix = uuid::Uuid::new_v4().simple().to_string();
    let file_stem = format!(
        "wallpaper_{}_{}.{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis(),
        &unique_suffix[..8],
        ext
    );
    let target_path = wallpapers_dir.join(&file_stem);

    tokio::fs::write(&target_path, &bytes)
        .await
        .map_err(|e| format!("Не удалось сохранить файл обоев: {e}"))?;

    let path_str = target_path.to_string_lossy().to_string();
    let encoded_path = url::form_urlencoded::byte_serialize(path_str.as_bytes()).collect::<String>();
    Ok(format!("http://vessel-img.localhost/?file={encoded_path}"))
}

/// Получить сохраненную конфигурацию кастомизации из config.toml
#[tauri::command]
pub async fn get_customization(
    core: CoreState<'_>,
) -> Result<Option<serde_json::Value>, String> {
    let core = lock(&core);
    Ok(core.config.customization.clone())
}

/// Получить сохраненные слоты пресетов из config.toml
#[tauri::command]
pub async fn get_user_presets(
    core: CoreState<'_>,
) -> Result<Option<serde_json::Value>, String> {
    let core = lock(&core);
    Ok(core.config.user_presets.clone())
}

/// Сохранить кастомизацию и пресеты в config.toml
#[tauri::command]
pub async fn save_customization(
    core: CoreState<'_>,
    customization: serde_json::Value,
    user_presets: Option<serde_json::Value>,
) -> Result<(), String> {
    let mut core = lock(&core);
    core.config.customization = vessel_core::config::sanitize_json_for_toml(customization);
    if let Some(presets) = user_presets {
        core.config.user_presets = vessel_core::config::sanitize_json_for_toml(presets);
    }
    core.app.config_dirty = true;
    Ok(())
}
