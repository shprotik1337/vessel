use tauri::{AppHandle, Emitter};

use super::common::{
    approve_picked_file, approve_picked_folder, detect_safe_raster_mime, file_path_to_string, lock,
    verify_approved_picked_file, CoreState, VESSEL_IMG_BASE,
};

#[tauri::command]
pub async fn reset_settings(app: AppHandle, core: CoreState<'_>) -> Result<(), String> {
    {
        let mut core = lock(&core);
        let defaults = vessel_core::config::AppConfig::default();
        core.config.volume_percent = defaults.volume_percent;
        core.config.global_hotkeys_enabled = false;
        core.config.hotkeys = defaults.hotkeys.clone();
        core.config.auto_fallback = defaults.auto_fallback;
        core.config.auto_cache = defaults.auto_cache;
        core.config.customization = None;
        core.config.user_presets = None;
        core.runtime.set_auto_fallback(defaults.auto_fallback);
        core.runtime.set_auto_cache(defaults.auto_cache);
        core.app.player.volume_percent = defaults.volume_percent;
        core.app.global_hotkeys_enabled = false;
        core.app.hotkeys = defaults.hotkeys;
        core.app
            .gui_dispatch(vessel_core::effect::AppEffect::SetVolume(
                defaults.volume_percent,
            ));
        core.app.config_dirty = true;
    }
    // Немедленно снимаем системные глобальные хоткеи, чтобы они не оставались активными в OS.
    let _ = tauri::async_runtime::spawn_blocking(move || {
        crate::global_hotkeys::replace(&app, Vec::new())
    })
    .await;
    Ok(())
}

#[tauri::command]
pub async fn reset_data(core: CoreState<'_>) -> Result<(), String> {
    let (reset_gen, storage) = {
        let mut core = lock(&core);
        let reset_gen = vessel_core::vault_sync::next_account_generation();
        core.app.gui_reset_session();
        let stop_effects = core.app.take_effects();
        let _ = core.runtime.dispatch(stop_effects);
        core.runtime.clear_playback_context();
        crate::image_proxy::clear_image_cache();
        core.config.reset_account_preferences();
        core.app.config_dirty = true;
        core.invalidate_state();
        (reset_gen, core.storage.clone())
    };
    // Выполняем очистку строго в FIFO-очереди `vessel-persist` и только если аккаунт не сменился.
    vessel_core::storage::run_persist_job_async(move || {
        if vessel_core::vault_sync::current_account_generation() != reset_gen {
            return Ok(());
        }
        storage.clear_all()
    })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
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

    let canon = tauri::async_runtime::spawn_blocking(move || -> Result<PathBuf, String> {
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
        Ok(std::fs::canonicalize(&target_dir).unwrap_or(target_dir))
    })
    .await
    .map_err(|e| e.to_string())??;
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
    Ok(core.storage.path().display().to_string())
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
    vessel_core::updater::is_allowed_github_redirect_url(url)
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
    let client = vessel_core::media::download::shared_download_client();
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
            vessel_core::updater::feed_head_magic(&mut head_magic, &mut head_filled, &chunk);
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

struct VerifiedUpdateCacheEntry {
    info: vessel_core::updater::VerifiedUpdateInfo,
    verified_at: std::time::Instant,
}

const VERIFIED_UPDATE_TTL: std::time::Duration = std::time::Duration::from_secs(15 * 60);
static UPDATE_INSTALL_IN_FLIGHT: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

struct InstallInFlightGuard;
impl Drop for InstallInFlightGuard {
    fn drop(&mut self) {
        UPDATE_INSTALL_IN_FLIGHT.store(false, std::sync::atomic::Ordering::Release);
    }
}

static VERIFIED_UPDATE_CACHE: std::sync::OnceLock<
    std::sync::Mutex<Option<VerifiedUpdateCacheEntry>>,
> = std::sync::OnceLock::new();

fn verified_update_cache(
) -> &'static std::sync::Mutex<Option<VerifiedUpdateCacheEntry>> {
    VERIFIED_UPDATE_CACHE.get_or_init(|| std::sync::Mutex::new(None))
}

pub use vessel_core::ipc::UpdateProgressPayload;

#[tauri::command]
pub async fn check_app_update() -> Result<Option<vessel_core::updater::VerifiedUpdateInfo>, String> {
    let result = vessel_core::updater::check_for_verified_update(env!("CARGO_PKG_VERSION")).await;
    match result {
        Ok(info) => {
            if let Ok(mut guard) = verified_update_cache().lock() {
                *guard = info
                    .as_ref()
                    .filter(|u| u.has_update && u.signature_verified)
                    .cloned()
                    .map(|info| VerifiedUpdateCacheEntry {
                        info,
                        verified_at: std::time::Instant::now(),
                    });
            }
            Ok(info)
        }
        Err(e) => {
            // При неуспешной повторной проверке очищаем устаревший кэш, чтобы не ставить отозванный релиз.
            if let Ok(mut guard) = verified_update_cache().lock() {
                *guard = None;
            }
            Err(format!("{e:#}"))
        }
    }
}

#[tauri::command]
pub async fn install_verified_update(
    app: AppHandle,
    core: CoreState<'_>,
    download_url: String,
    installer_name: String,
    expected_sha256: String,
) -> Result<(), String> {
    if !cfg!(windows) {
        return Err("Автоустановка обновлений доступна только в Windows".to_string());
    }
    if UPDATE_INSTALL_IN_FLIGHT
        .compare_exchange(
            false,
            true,
            std::sync::atomic::Ordering::AcqRel,
            std::sync::atomic::Ordering::Acquire,
        )
        .is_err()
    {
        return Err("Установка обновления уже выполняется".to_string());
    }
    let _install_guard = InstallInFlightGuard;

    // Доверяем ТОЛЬКО релизу, подтверждённому Ed25519-подписью на стороне Rust в `check_app_update` (TTL 15 мин).
    // Кэш очищается только ПОСЛЕ успешного запуска установщика, чтобы при сетевом сбое можно было повторить попытку.
    let verified = {
        let mut guard = verified_update_cache()
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let is_valid = guard.as_ref().is_some_and(|e| {
            e.info.has_update
                && e.info.signature_verified
                && e.verified_at.elapsed() <= VERIFIED_UPDATE_TTL
        });
        if !is_valid {
            *guard = None;
            return Err(
                "Обновление заблокировано: сначала выполните проверку обновлений с подтверждением подписи Ed25519"
                    .to_string(),
            );
        }
        guard.as_ref().unwrap().info.clone()
    };

    if vessel_core::updater::compare_semver(&verified.latest_version, env!("CARGO_PKG_VERSION")) <= 0
    {
        return Err("Обновление заблокировано: версия релиза не новее установленной".to_string());
    }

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
            let _ = app_for_progress.emit_to(
                "main",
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

    let _ = app.emit_to(
        "main",
        "vessel://update-progress",
        UpdateProgressPayload {
            downloaded: 0,
            total: None,
            percent: Some(100.0),
            stage: "launching".to_string(),
        },
    );

    // Повторная проверка целостности прямо перед запуском с удержанием read-only хэндла
    // (`FILE_SHARE_READ` без права записи/удаления на Windows) до завершения `Command::spawn()`
    // — полностью закрывает TOCTOU-окно подмены `.exe` между проверкой SHA-256 и `CreateProcessW`.
    let _locked_handle = {
        let meta = std::fs::symlink_metadata(&verified_path)
            .map_err(|e| format!("Проверенный установщик недоступен: {e}"))?;
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err("Обновление заблокировано: установщик не является обычным файлом".to_string());
        }
        let check_path = verified_path.clone();
        let expected_hex = verified.installer_sha256.clone();
        tauri::async_runtime::spawn_blocking(move || -> Result<std::fs::File, String> {
            use sha2::Digest;
            use std::io::Read;
            let mut opts = std::fs::OpenOptions::new();
            opts.read(true);
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                // FILE_SHARE_READ (0x1) разрешает чтение/выполнение CreateProcessW,
                // запрещая запись и удаление; FILE_FLAG_OPEN_REPARSE_POINT (0x00200000) не следует по симлинкам.
                opts.share_mode(0x0000_0001).custom_flags(0x0020_0000);
            }
            let mut file = opts
                .open(&check_path)
                .map_err(|e| format!("Не удалось перепроверить установщик: {e}"))?;
            let mut magic = [0u8; 2];
            file.read_exact(&mut magic)
                .map_err(|e| format!("Не удалось прочитать заголовок установщика: {e}"))?;
            if &magic != b"MZ" {
                return Err("Обновление заблокировано: некорректный заголовок установщика".to_string());
            }
            let mut hasher = sha2::Sha256::new();
            hasher.update(magic);
            let mut buf = [0u8; 64 * 1024];
            loop {
                let n = file
                    .read(&mut buf)
                    .map_err(|e| format!("Ошибка чтения установщика: {e}"))?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
            let actual = hex::encode(hasher.finalize());
            if !actual.eq_ignore_ascii_case(expected_hex.trim()) {
                return Err("Обновление заблокировано: SHA-256 файла изменился перед запуском".to_string());
            }
            Ok(file)
        })
        .await
        .map_err(|e| format!("Ошибка проверки установщика: {e}"))??
    };

    if let Err(e) = std::process::Command::new(&verified_path).spawn() {
        drop(_locked_handle);
        if let Some(staging_dir) = verified_path.parent() {
            let _ = std::fs::remove_dir_all(staging_dir);
        }
        return Err(format!("Не удалось запустить проверенный установщик: {e}"));
    }
    drop(_locked_handle);

    if let Ok(mut guard) = verified_update_cache().lock() {
        *guard = None;
    }

    tokio::time::sleep(std::time::Duration::from_millis(350)).await;
    app.exit(0);
    Ok(())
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
    let (wallpapers_dir, referenced_names) = {
        let core = lock(&core);
        let dir = core.paths.data_dir.join("wallpapers");
        let refs = collect_referenced_wallpaper_names(
            core.config.customization.as_ref(),
            core.config.user_presets.as_ref(),
        );
        (dir, refs)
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

    let tmp_path = wallpapers_dir.join(format!(".part-{}", uuid::Uuid::new_v4().simple()));
    tokio::fs::write(&tmp_path, &bytes)
        .await
        .map_err(|e| format!("Не удалось сохранить файл обоев: {e}"))?;
    if let Err(e) = tokio::fs::rename(&tmp_path, &target_path).await {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(format!("Не удалось сохранить файл обоев: {e}"));
    }

    // Фоновая уборка старых неиспользуемых пользовательских обоев (защита от утечки диска в <data_dir>/wallpapers/).
    let dir_for_gc = wallpapers_dir.clone();
    let keep_stem = file_stem.clone();
    tauri::async_runtime::spawn_blocking(move || {
        prune_unused_wallpapers(&dir_for_gc, &keep_stem, &referenced_names);
    });

    let path_str = target_path.to_string_lossy().to_string();
    let encoded_path = url::form_urlencoded::byte_serialize(path_str.as_bytes()).collect::<String>();
    Ok(format!("{VESSEL_IMG_BASE}?file={encoded_path}"))
}

pub(crate) fn collect_referenced_wallpaper_names(
    customization: Option<&serde_json::Value>,
    user_presets: Option<&serde_json::Value>,
) -> std::collections::HashSet<String> {
    fn walk_json(v: &serde_json::Value, out: &mut std::collections::HashSet<String>) {
        match v {
            serde_json::Value::String(s) => {
                if s.contains("wallpapers") {
                    if let Ok(parsed) = url::Url::parse(s) {
                        if let Some((_, f)) = parsed.query_pairs().find(|(k, _)| k == "file") {
                            if let Some(name) = std::path::Path::new(f.as_ref())
                                .file_name()
                                .and_then(|n| n.to_str())
                            {
                                out.insert(name.to_ascii_lowercase());
                            }
                        }
                    }
                    if let Some(name) = std::path::Path::new(s)
                        .file_name()
                        .and_then(|n| n.to_str())
                    {
                        out.insert(name.to_ascii_lowercase());
                    }
                }
            }
            serde_json::Value::Array(arr) => {
                for item in arr {
                    walk_json(item, out);
                }
            }
            serde_json::Value::Object(map) => {
                for item in map.values() {
                    walk_json(item, out);
                }
            }
            _ => {}
        }
    }
    let mut names = std::collections::HashSet::new();
    if let Some(c) = customization {
        walk_json(c, &mut names);
    }
    if let Some(p) = user_presets {
        walk_json(p, &mut names);
    }
    names
}

/// Удаляет устаревшие неиспользуемые файлы `wallpaper_*` / `custom_*` из `<data_dir>/wallpapers/`,
/// оставляя текущий файл, все файлы, на которые ссылается кастомизация/пресеты, и 6 последних запасных.
pub(crate) fn prune_unused_wallpapers(
    wallpapers_dir: &std::path::Path,
    keep_file_name: &str,
    referenced_names: &std::collections::HashSet<String>,
) {
    const KEEP_RECENT_UNREFERENCED: usize = 6;
    let Ok(entries) = std::fs::read_dir(wallpapers_dir) else {
        return;
    };
    let mut unreferenced: Vec<(std::time::SystemTime, std::path::PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&p) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_file() {
            continue;
        }
        let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !(name.starts_with("wallpaper_") || name.starts_with("custom_")) {
            continue;
        }
        let lower_name = name.to_ascii_lowercase();
        if lower_name == keep_file_name.to_ascii_lowercase()
            || referenced_names.contains(&lower_name)
        {
            continue;
        }
        let modified = meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        unreferenced.push((modified, p));
    }
    if unreferenced.len() <= KEEP_RECENT_UNREFERENCED {
        return;
    }
    unreferenced.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, stale) in unreferenced.into_iter().skip(KEEP_RECENT_UNREFERENCED) {
        let _ = std::fs::remove_file(stale);
    }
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
        core.config.user_presets = vessel_core::config::sanitize_user_presets_json(presets);
    }
    core.app.config_dirty = true;
    Ok(())
}

/// Заменяет глобальные горячие клавиши. Возвращает id сочетаний, занятых другой программой.
#[tauri::command]
pub async fn set_global_hotkeys(
    app: AppHandle,
    hotkeys: Vec<crate::global_hotkeys::GlobalHotkey>,
) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || crate::global_hotkeys::replace(&app, hotkeys))
        .await
        .map_err(|error| error.to_string())?
}
