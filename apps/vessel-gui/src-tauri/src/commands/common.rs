use std::{
    collections::{HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
};
use tauri::State;
use vessel_core::{
    credentials::CredentialKind,
    model::{ProviderKind, RepeatMode},
};

use crate::GuiCore;

pub type CoreState<'a> = State<'a, Arc<Mutex<GuiCore>>>;

/// RAII-гарда для `Mutex<GuiCore>`: если команда использовала `DerefMut` (мутировала состояние),
/// после освобождения мьютекса автоматически будит event-driven `driver_loop` (`DriverSignal::notify`).
pub struct CoreGuard<'a> {
    guard: Option<std::sync::MutexGuard<'a, GuiCore>>,
    mutated: bool,
}

impl<'a> std::ops::Deref for CoreGuard<'a> {
    type Target = GuiCore;
    fn deref(&self) -> &Self::Target {
        self.guard.as_ref().expect("CoreGuard alive")
    }
}

impl<'a> std::ops::DerefMut for CoreGuard<'a> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.mutated = true;
        self.guard.as_mut().expect("CoreGuard alive")
    }
}

impl Drop for CoreGuard<'_> {
    fn drop(&mut self) {
        let signal = if self.mutated {
            self.guard.as_ref().map(|g| Arc::clone(&g.signal))
        } else {
            None
        };
        // Освобождаем Mutex<GuiCore> ДО пробуждения `driver_loop`, чтобы исключить lock-contention.
        drop(self.guard.take());
        if let Some(signal) = signal {
            signal.notify();
        }
    }
}

pub fn lock_arc<'a>(core: &'a Arc<Mutex<GuiCore>>) -> CoreGuard<'a> {
    let guard = core.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    CoreGuard {
        guard: Some(guard),
        mutated: false,
    }
}

pub fn lock<'a>(core: &'a CoreState<'a>) -> CoreGuard<'a> {
    lock_arc(core.inner())
}

/// Единая строгая проверка магических байтов растровых изображений из `vessel-core`.
pub use vessel_core::config::detect_safe_raster_mime;

// ---------- Реестр путей, явно выбранных пользователем в нативных диалогах ----------

#[derive(Default)]
struct BoundedPathSet {
    set: HashSet<PathBuf>,
    order: VecDeque<PathBuf>,
}

impl BoundedPathSet {
    fn insert(&mut self, path: PathBuf, cap: usize) {
        if self.set.contains(&path) {
            return;
        }
        while self.set.len() >= cap {
            if let Some(oldest) = self.order.pop_front() {
                self.set.remove(&oldest);
            } else {
                break;
            }
        }
        self.order.push_back(path.clone());
        self.set.insert(path);
    }

    fn contains(&self, path: &Path) -> bool {
        self.set.contains(path)
    }

    fn iter(&self) -> impl Iterator<Item = &PathBuf> {
        self.set.iter()
    }
}

#[derive(Default)]
struct ApprovedPickerRegistry {
    files: BoundedPathSet,
    folders: BoundedPathSet,
    local_tracks: BoundedPathSet,
    local_track_dirs: BoundedPathSet,
}

static APPROVED_PICKER_PATHS: OnceLock<Mutex<ApprovedPickerRegistry>> = OnceLock::new();

fn picker_registry() -> &'static Mutex<ApprovedPickerRegistry> {
    APPROVED_PICKER_PATHS.get_or_init(|| Mutex::new(ApprovedPickerRegistry::default()))
}

/// Снимает Windows verbatim-префикс `\\?\` с обычного дискового пути (`\\?\C:\...` -> `C:\...`),
/// НЕ трогая `\\?\UNC\...`, чтобы сетевые пути не могли маскироваться под локальные.
pub fn strip_verbatim_prefix(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if let Some(rest) = raw.strip_prefix(r"\\?\") {
        if !rest.to_ascii_uppercase().starts_with("UNC\\") {
            return PathBuf::from(rest);
        }
    }
    path.to_path_buf()
}

/// Проверяет, что путь является безопасным локальным путём (отклоняет UNC/SMB `\\server\share`,
/// `//server/share`, DeviceNS `\\.\`, Verbatim-префиксы, NTFS ADS `file:stream` и нулевые байты)
/// ДО любых обращений к ФС.
pub fn is_safe_local_path(path: &Path) -> bool {
    let raw = path.to_string_lossy();
    if raw.is_empty() || raw.contains('\0') || raw.starts_with(r"\\") || raw.starts_with("//") {
        return false;
    }
    for comp in path.components() {
        match comp {
            std::path::Component::Prefix(p) => match p.kind() {
                std::path::Prefix::Disk(_) => {}
                std::path::Prefix::UNC(_, _)
                | std::path::Prefix::VerbatimUNC(_, _)
                | std::path::Prefix::DeviceNS(_)
                | std::path::Prefix::Verbatim(_)
                | std::path::Prefix::VerbatimDisk(_) => return false,
            },
            std::path::Component::Normal(part) => {
                // Отклоняем NTFS Alternate Data Streams (`foo.mp3:hidden`, `dir::$INDEX_ALLOCATION`).
                // Вне Windows двоеточие — обычный символ имени файла.
                if cfg!(windows) && part.to_string_lossy().contains(':') {
                    return false;
                }
            }
            _ => {}
        }
    }
    true
}

/// Лексическая нормализация пути без обращения к диску: сворачивает `.` и `..`
/// так, чтобы `..` не могли обойти проверку границ для несуществующих путей.
pub fn normalize_lexical(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Prefix(p) => out.push(p.as_os_str()),
            Component::RootDir => out.push(comp.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(out.components().next_back(), Some(Component::Normal(_))) {
                    out.pop();
                }
            }
            Component::Normal(part) => out.push(part),
        }
    }
    out
}

/// Возвращает `true`, если трек является локальным файлом или ссылается на `file://` (вкл. `artwork_url`).
pub use vessel_core::community_domain::is_local_or_file_track;

fn is_approved_local_track_canon_precomputed(
    canon: &Path,
    local_canon_set: &HashSet<PathBuf>,
    dl_root: Option<&Path>,
    cache_root: Option<&Path>,
) -> bool {
    if cache_root.is_some_and(|root| canon.starts_with(root)) {
        return true;
    }
    if dl_root.is_some_and(|root| canon.starts_with(root)) {
        return true;
    }
    if local_canon_set.contains(canon) {
        return true;
    }
    if let Ok(reg) = picker_registry().lock() {
        // Строгое разделение областей ApprovedPickerRegistry:
        // для локальных треков проверяем ТОЛЬКО `local_tracks`/`local_track_dirs`
        // (выбор папки загрузок/обоев через `pick_folder`/`pick_file` не открывает доступ к воспроизведению).
        if reg.local_tracks.contains(canon)
            || reg.local_track_dirs.iter().any(|dir| canon.starts_with(dir))
        {
            return true;
        }
    }
    false
}

pub fn validate_playable_tracks_with_context(
    tracks: &[vessel_core::model::TrackRef],
    local_tracks: &[vessel_core::model::TrackRef],
    download_dir: Option<&Path>,
    cache_dir: &Path,
) -> Result<(), String> {
    let has_any_file = tracks.iter().any(|t| {
        t.provider == ProviderKind::Local || t.web_url.scheme().eq_ignore_ascii_case("file")
    });
    if !has_any_file {
        return Ok(());
    }
    // Предвычисляем канонизированные корни и HashSet локальных треков ОДИН раз (O(N+M) вместо O(N*M) canonicalize).
    let cache_root = std::fs::canonicalize(cache_dir).ok();
    let dl_root = download_dir.and_then(|dl| std::fs::canonicalize(dl).ok());
    let has_local_provider = tracks.iter().any(|t| t.provider == ProviderKind::Local);
    let local_canon_set: HashSet<PathBuf> = if has_local_provider {
        local_tracks
            .iter()
            .filter(|item| item.web_url.scheme().eq_ignore_ascii_case("file"))
            .filter_map(|item| item.web_url.to_file_path().ok())
            .filter_map(|p| normalize_for_registry(&p))
            .collect()
    } else {
        HashSet::new()
    };

    for track in tracks {
        let is_file_scheme = track.web_url.scheme().eq_ignore_ascii_case("file");
        if track.provider == ProviderKind::Local && !is_file_scheme {
            return Err("Локальный трек обязан использовать локальный file:// URL".to_string());
        }
        if !is_file_scheme {
            continue;
        }
        let has_remote_host = track
            .web_url
            .host_str()
            .is_some_and(|h| !h.is_empty() && !h.eq_ignore_ascii_case("localhost"));
        if has_remote_host {
            return Err("Сетевые UNC-пути file:// запрещены".to_string());
        }
        let path = track
            .web_url
            .to_file_path()
            .map_err(|_| "Некорректный локальный путь трека".to_string())?;
        if !is_safe_local_path(&path) || !path.is_absolute() {
            return Err("Недопустимый локальный путь трека".to_string());
        }
        if let Ok(meta) = std::fs::symlink_metadata(&path) {
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err("Симлинки и нестандартные файлы запрещены для треков".to_string());
            }
        }
        let canon = if path.exists() {
            std::fs::canonicalize(&path)
                .map_err(|_| "Не удалось разрешить локальный путь трека".to_string())?
        } else {
            canonicalize_nearest_existing_ancestor(&path)?
        };
        if track.provider != ProviderKind::Local {
            let in_cache = cache_root
                .as_ref()
                .is_some_and(|root| canon.starts_with(root));
            if !in_cache {
                return Err("Недопустимый URL file:// для сетевого трека".to_string());
            }
        } else if !is_approved_local_track_canon_precomputed(
            &canon,
            &local_canon_set,
            dl_root.as_deref(),
            cache_root.as_deref(),
        ) {
            return Err("Доступ запрещён: локальный файл не подтверждён пользователем".to_string());
        }
    }
    Ok(())
}

/// Асинхронная валидация списка треков вне `Mutex<GuiCore>` и вне Tokio worker-потоков
/// (SQLite `list_local_tracks` и `std::fs::canonicalize` выполняются в `spawn_blocking`).
pub async fn validate_playable_tracks_async(
    core: &CoreState<'_>,
    tracks: &[vessel_core::model::TrackRef],
) -> Result<(), String> {
    let needs_local_ctx = tracks.iter().any(|t| {
        t.provider == ProviderKind::Local || t.web_url.scheme().eq_ignore_ascii_case("file")
    });
    if !needs_local_ctx {
        return Ok(());
    }
    let (storage, download_path, cache_dir) = {
        let guard = lock(core);
        let download_dir = super::downloads::resolve_download_dir(&guard);
        let download_path = (!download_dir.trim().is_empty()).then(|| PathBuf::from(download_dir));
        let cache_dir = PathBuf::from(super::downloads::resolve_track_cache_dir(&guard));
        (guard.storage.clone(), download_path, cache_dir)
    };
    let tracks_owned = tracks.to_vec();
    tauri::async_runtime::spawn_blocking(move || {
        let local_tracks = storage.list_local_tracks().map_err(|e| e.to_string())?;
        validate_playable_tracks_with_context(
            &tracks_owned,
            &local_tracks,
            download_path.as_deref(),
            &cache_dir,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

pub async fn validate_playable_track_async(
    core: &CoreState<'_>,
    track: &vessel_core::model::TrackRef,
) -> Result<(), String> {
    validate_playable_tracks_async(core, std::slice::from_ref(track)).await
}

fn normalize_for_registry(raw: &Path) -> Option<PathBuf> {
    if !is_safe_local_path(raw) {
        return None;
    }
    let meta = std::fs::symlink_metadata(raw).ok()?;
    if meta.file_type().is_symlink() {
        return None;
    }
    std::fs::canonicalize(raw).ok()
}

pub fn approve_picked_file(raw: &str) {
    if let Some(canon) = normalize_for_registry(Path::new(raw)) {
        if let Ok(mut reg) = picker_registry().lock() {
            reg.files.insert(canon, 256);
        }
    }
}

pub fn approve_picked_folder(raw: &str) {
    if let Some(canon) = normalize_for_registry(Path::new(raw)) {
        if let Ok(mut reg) = picker_registry().lock() {
            reg.folders.insert(canon, 256);
        }
    }
}

pub fn verify_approved_picked_file(raw: &str) -> Result<PathBuf, String> {
    let canon = normalize_for_registry(Path::new(raw))
        .ok_or_else(|| "Недопустимый файл (сетевые UNC-пути и симлинки запрещены)".to_string())?;
    let approved = picker_registry()
        .lock()
        .map(|reg| reg.files.contains(&canon))
        .unwrap_or(false);
    if !approved {
        return Err("Доступ разрешён только к файлам, выбранным пользователем через диалог выбора".to_string());
    }
    Ok(canon)
}

pub fn verify_approved_picked_folder(raw: &str) -> Result<PathBuf, String> {
    let path = Path::new(raw);
    if !path.is_absolute() {
        return Err("Путь к папке должен быть абсолютным".to_string());
    }
    let canon = normalize_for_registry(path)
        .ok_or_else(|| "Недопустимая папка (сетевые UNC-пути, ADS и симлинки запрещены)".to_string())?;
    let approved = picker_registry()
        .lock()
        .map(|reg| reg.folders.contains(&canon))
        .unwrap_or(false);
    if !approved {
        return Err(
            "Выберите папку через нативный диалог выбора («Обзор»)".to_string(),
        );
    }
    Ok(strip_verbatim_prefix(&canon))
}

pub fn approve_local_track_path(raw: &Path) {
    if !raw.is_absolute() {
        return;
    }
    if let Some(canon) = normalize_for_registry(raw) {
        let is_dir = std::fs::symlink_metadata(&canon)
            .map(|m| m.is_dir())
            .unwrap_or(false);
        if let Ok(mut reg) = picker_registry().lock() {
            reg.local_tracks.insert(canon.clone(), 2048);
            if is_dir {
                reg.local_track_dirs.insert(canon, 256);
            }
        }
    }
}

pub fn verify_approved_local_track_path(raw: &str) -> Result<PathBuf, String> {
    let path = Path::new(raw);
    if !path.is_absolute() || !is_safe_local_path(path) {
        return Err("Недопустимый локальный путь".to_string());
    }
    let canon = normalize_for_registry(path)
        .ok_or_else(|| "Недопустимый локальный файл или папка".to_string())?;
    let approved = picker_registry()
        .lock()
        .map(|reg| reg.local_tracks.contains(&canon))
        .unwrap_or(false);
    if !approved {
        return Err(
            "Доступ разрешён только к аудиофайлам, выбранным через диалог или перетащенным в окно"
                .to_string(),
        );
    }
    Ok(strip_verbatim_prefix(&canon))
}

fn canonicalize_nearest_existing_ancestor(path: &Path) -> Result<PathBuf, String> {
    let lex = normalize_lexical(path);
    let mut cur = lex.as_path();
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    loop {
        if cur.exists() {
            let meta = std::fs::symlink_metadata(cur)
                .map_err(|e| format!("Не удалось проверить каталог: {e}"))?;
            if tail.is_empty() && (meta.file_type().is_symlink() || !meta.is_dir()) {
                return Err("Указанный путь не является обычной директорией".to_string());
            }
            let mut resolved = std::fs::canonicalize(cur)
                .map_err(|e| format!("Не удалось разрешить путь к папке: {e}"))?;
            for part in tail.into_iter().rev() {
                resolved.push(part);
            }
            return Ok(resolved);
        }
        let Some(name) = cur.file_name() else {
            return Err("Указанный диск или корневой каталог не существует".to_string());
        };
        tail.push(name.to_os_string());
        let Some(parent) = cur.parent() else {
            return Err("Указанный диск или корневой каталог не существует".to_string());
        };
        cur = parent;
    }
}

fn normalized_lower_path(path: &Path) -> String {
    let resolved = std::fs::canonicalize(path).unwrap_or_else(|_| normalize_lexical(path));
    resolved
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .trim_end_matches(['\\', '/'])
        .to_ascii_lowercase()
}

/// Unix-аналог запретов Windows: системные каталоги, корень домашней папки, Рабочий стол,
/// Документы и любые скрытые каталоги в HOME (`~/.config/autostart`, `~/.ssh`, `~/.local/bin`).
#[cfg(unix)]
fn validate_unix_storage_dir(path: &Path, home: Option<&Path>) -> Result<(), String> {
    const SYSTEM_DIRS: &[&str] = &[
        "/bin", "/boot", "/dev", "/etc", "/lib", "/lib32", "/lib64", "/proc", "/root", "/run",
        "/sbin", "/sys", "/usr", "/var",
    ];
    let home = home.filter(|h| h.parent().is_some());
    if let Some(rest) = home.and_then(|h| path.strip_prefix(h).ok()) {
        let mut parts = rest.components();
        let first = parts.next().map(|c| c.as_os_str().to_string_lossy().to_ascii_lowercase());
        let is_profile_root = match first.as_deref() {
            None => true,
            Some("desktop" | "documents") => parts.next().is_none(),
            Some(_) => false,
        };
        if is_profile_root {
            return Err(
                "Выберите отдельную подпапку (например, Music/Vessel), а не корень профиля, Рабочий стол или Документы"
                    .to_string(),
            );
        }
        if first.is_some_and(|name| name.starts_with('.')) {
            return Err("Скрытые служебные папки профиля запрещены для хранения кэша и загрузок".to_string());
        }
        return Ok(());
    }
    // Съёмные диски монтируются в /run/media/<user>/<метка>.
    if !path.starts_with("/run/media") && SYSTEM_DIRS.iter().any(|dir| path.starts_with(dir)) {
        return Err("Системные папки запрещены для хранения кэша и загрузок".to_string());
    }
    Ok(())
}

#[cfg(all(test, unix))]
mod unix_storage_tests {
    use super::*;

    #[test]
    fn system_and_profile_dirs_are_rejected() {
        let home = Path::new("/home/u");
        for denied in [
            "/etc/vessel", "/usr/share/vessel", "/var/tmp/x", "/run/user/1000", "/home/u",
            "/home/u/Desktop", "/home/u/Documents", "/home/u/.config/autostart", "/home/u/.ssh",
        ] {
            assert!(validate_unix_storage_dir(Path::new(denied), Some(home)).is_err(), "{denied}");
        }
    }

    #[test]
    fn ordinary_dirs_are_allowed() {
        let home = Path::new("/home/u");
        for allowed in [
            "/home/u/Music/Vessel", "/home/u/Documents/Vessel", "/mnt/disk/music",
            "/run/media/u/USB/music", "/tmp/vessel",
        ] {
            assert!(validate_unix_storage_dir(Path::new(allowed), Some(home)).is_ok(), "{allowed}");
        }
    }
}

/// Базовый URL протокола `vessel-img`: WebView2 отдаёт кастомные схемы как `http://<схема>.localhost`,
/// WebKitGTK и WKWebView — как `<схема>://localhost`.
#[cfg(windows)]
pub const VESSEL_IMG_BASE: &str = "http://vessel-img.localhost/";
#[cfg(not(windows))]
pub const VESSEL_IMG_BASE: &str = "vessel-img://localhost/";

/// Узнаёт URL прокси в обоих видах: настройки и пресеты могли прийти с другой ОС.
pub fn is_vessel_img_url(url: &url::Url) -> bool {
    matches!(
        (url.scheme(), url.host_str()),
        ("http", Some("vessel-img.localhost")) | ("vessel-img", Some("localhost"))
    )
}

/// Проверяет, что директория для кэша или загрузок безопасна:
/// запрещены относительные пути, UNC/сетевые диски, ADS, симлинки, корни дисков (`C:\`),
/// системные каталоги Windows (в т.ч. через 8.3 short paths), Startup, служебные каталоги Vessel
/// (`data_dir`, `config_dir`) и прямые корни профиля пользователя (`Desktop`, `Documents`, `%USERPROFILE%`).
pub fn validate_safe_storage_dir(raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control()) {
        return Err("Некорректный путь к папке".to_string());
    }
    if trimmed.starts_with(r"\\") || trimmed.starts_with("//") {
        return Err("Сетевые UNC-пути не допускаются".to_string());
    }
    let path = PathBuf::from(trimmed);
    if !is_safe_local_path(&path) {
        return Err("Сетевые UNC-пути, ADS и служебные префиксы не допускаются".to_string());
    }
    if !path.is_absolute() {
        return Err("Путь к папке должен быть абсолютным".to_string());
    }
    if path.exists() {
        let meta = std::fs::symlink_metadata(&path)
            .map_err(|e| format!("Не удалось проверить папку: {e}"))?;
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return Err("Указанный путь не является обычной директорией".to_string());
        }
    }

    // Канонизируем ближайшего существующего предка, чтобы заблокировать 8.3 short paths (`C:\PROGRA~1\sub`) и junctions.
    let check_path = canonicalize_nearest_existing_ancestor(&path)?;
    // Требуем минимум 2 компонента вложенности после корня диска (нельзя `C:\` и системные корни)
    let normal_count = check_path
        .components()
        .filter(|c| matches!(c, std::path::Component::Normal(_)))
        .count();
    if normal_count < 1 || check_path.parent().and_then(|p| p.parent()).is_none() {
        return Err("Нельзя использовать корень диска для кэша или загрузок — выберите отдельную подпапку".to_string());
    }

    let lower = check_path
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .trim_end_matches(['\\', '/'])
        .to_ascii_lowercase();

    let is_inside_or_eq = |denied: &str| -> bool {
        !denied.is_empty()
            && (lower == denied
                || lower.starts_with(&format!(r"{denied}\"))
                || lower.starts_with(&format!("{denied}/")))
    };

    for sys_env in ["WINDIR", "ProgramFiles", "ProgramFiles(x86)", "ProgramData", "SystemRoot"] {
        if let Ok(val) = std::env::var(sys_env) {
            let sys_lower = normalized_lower_path(Path::new(&val));
            if is_inside_or_eq(&sys_lower) {
                return Err("Системные папки Windows запрещены для хранения кэша и загрузок".to_string());
            }
        }
    }

    if let Ok(appdata) = std::env::var("APPDATA") {
        let startup_dir = PathBuf::from(&appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Startup");
        let startup_lower = normalized_lower_path(&startup_dir);
        if is_inside_or_eq(&startup_lower) {
            return Err("Папка автозагрузки Windows запрещена для хранения кэша и загрузок".to_string());
        }
    }

    if let Ok(app_paths) = vessel_core::config::AppPaths::discover() {
        let data_lower = normalized_lower_path(&app_paths.data_dir);
        let config_lower = normalized_lower_path(&app_paths.config_dir);
        if is_inside_or_eq(&data_lower) || is_inside_or_eq(&config_lower) {
            return Err(
                "Служебные каталоги данных и конфигурации Vessel запрещены для хранения кэша и загрузок"
                    .to_string(),
            );
        }
    }

    #[cfg(unix)]
    validate_unix_storage_dir(&check_path, std::env::var_os("HOME").map(PathBuf::from).as_deref())?;

    for root_env in ["USERPROFILE", "APPDATA", "LOCALAPPDATA"] {
        if let Ok(val) = std::env::var(root_env) {
            let r_lower = normalized_lower_path(Path::new(&val));
            if !r_lower.is_empty() {
                if lower == r_lower
                    || lower == format!(r"{r_lower}\desktop")
                    || lower == format!(r"{r_lower}\documents")
                {
                    return Err(
                        "Выберите отдельную подпапку (например, Music\\Vessel), а не корень профиля, Рабочий стол или Документы"
                            .to_string(),
                    );
                }
            }
        }
    }

    Ok(strip_verbatim_prefix(&check_path))
}

pub fn provider_kind_from_str(value: &str) -> Result<ProviderKind, String> {
    match value {
        "soundcloud" | "sound_cloud" => Ok(ProviderKind::SoundCloud),
        "yandex" | "yandex_music" => Ok(ProviderKind::YandexMusic),
        "deezer" => Ok(ProviderKind::Deezer),
        "spotify" => Ok(ProviderKind::Spotify),
        "youtube_music" | "you_tube_music" | "youtube" => Ok(ProviderKind::YouTubeMusic),
        "vk" | "vk_music" => Ok(ProviderKind::VkMusic),
        "local" => Ok(ProviderKind::Local),
        _ => Err(format!("неизвестный провайдер: {value}")),
    }
}

pub fn credential_kind_from_str(value: &str) -> Result<CredentialKind, String> {
    match value {
        "soundcloud" | "sound_cloud" => Ok(CredentialKind::SoundCloudClientId),
        "soundcloud_oauth" => Ok(CredentialKind::SoundCloudOAuthToken),
        "yandex" | "yandex_music" => Ok(CredentialKind::YandexToken),
        "deezer" => Ok(CredentialKind::DeezerArl),
        "spotify" => Ok(CredentialKind::SpotifySpDc),
        "youtube" | "youtube_music" | "you_tube_music" => Ok(CredentialKind::YouTubeCookie),
        _ => Err(format!("неизвестный провайдер: {value}")),
    }
}

pub fn repeat_from_str(value: &str) -> Result<RepeatMode, String> {
    match value {
        "off" => Ok(RepeatMode::Off),
        "all" => Ok(RepeatMode::All),
        "one" => Ok(RepeatMode::One),
        _ => Err(format!("неизвестный repeat: {value}")),
    }
}

pub fn file_path_to_string(path: tauri_plugin_dialog::FilePath) -> String {
    match path {
        tauri_plugin_dialog::FilePath::Url(url) => url.to_string(),
        tauri_plugin_dialog::FilePath::Path(p) => p.to_string_lossy().into_owned(),
    }
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default()
}

/// Общий JS-хук входа: разрешает переход только на HTTPS-ссылки (блокирует кастомные схемы).
pub const POPUP_HOOK_JS: &str = r#"(function(){
  if (window.__vesselPopupHook) return;
  window.__vesselPopupHook = true;
  var safeNav = function(raw){
    try {
      var u = new URL(raw, window.location.href);
      if (u.protocol === 'https:' && !u.hostname.endsWith('.localhost') && u.hostname !== 'localhost') {
        window.location.href = u.href;
      }
    } catch (e) {}
  };
  window.open = function(url){
    if (url) safeNav(url);
    return null;
  };
  document.addEventListener('click', function(e){
    try {
      var a = e.target && e.target.closest ? e.target.closest('a[target="_blank"]') : null;
      if (a && a.href) { e.preventDefault(); safeNav(a.href); }
    } catch (err) {}
  }, true);
})();"#;

/// JS-хук SoundCloud: работает СТРОГО на доменах soundcloud.com (не выполняется на Google/Apple SSO),
/// перехватывает Authorization только к api-v2.soundcloud.com / api.soundcloud.com,
/// сохраняет эфемерную Secure SameSite=Strict cookie максимум на 5 минут.
pub const SOUNDCLOUD_HOOK_JS: &str = r#"(function(){
  var host = (window.location && window.location.hostname || '').toLowerCase();
  if (host !== 'soundcloud.com' && !host.endsWith('.soundcloud.com')) return;
  if (window.__vesselScHook) return;
  window.__vesselScHook = true;

  var isScApiUrl = function(raw){
    try {
      var u = new URL(raw, window.location.href);
      var h = u.hostname.toLowerCase();
      return u.protocol === 'https:' && (h === 'api-v2.soundcloud.com' || h === 'api.soundcloud.com');
    } catch (e) { return false; }
  };

  var applyClientId = function(id){
    if (id && /^[a-zA-Z0-9_-]{24,40}$/.test(id)) {
      document.cookie = 'vessel_sc_client_id=' + id + '; path=/; max-age=60; Secure; SameSite=Strict';
    }
  };

  var applyOAuthToken = function(token){
    if (!token) return;
    var clean = token.replace(/^OAuth\s+/i, '').replace(/^Bearer\s+/i, '').trim();
    if (clean && clean.length > 10) {
      document.cookie = 'vessel_sc_oauth_token=' + encodeURIComponent(clean) + '; path=/; max-age=60; Secure; SameSite=Strict';
      document.title = 'SC_AUTH_OK';
    }
  };

  var clearEphemeralCookies = function(){
    try {
      document.cookie = 'vessel_sc_oauth_token=; path=/; max-age=0; expires=Thu, 01 Jan 1970 00:00:00 GMT; Secure; SameSite=Strict';
      document.cookie = 'vessel_sc_client_id=; path=/; max-age=0; expires=Thu, 01 Jan 1970 00:00:00 GMT; Secure; SameSite=Strict';
    } catch (e) {}
  };
  window.addEventListener('pagehide', clearEphemeralCookies);

  var extract = function(u){
    try {
      if (typeof u === 'string' && isScApiUrl(u)) {
        if (u.indexOf('client_id=') !== -1) {
          applyClientId(u.split('client_id=')[1].split('&')[0]);
        }
        if (u.indexOf('oauth_token=') !== -1) {
          applyOAuthToken(decodeURIComponent(u.split('oauth_token=')[1].split('&')[0]));
        }
      }
    } catch (e) {}
  };

  var checkHeaders = function(headers, urlStr){
    if (!isScApiUrl(urlStr)) return;
    try {
      if (!headers) return;
      if (typeof headers.get === 'function') {
        var a = headers.get('authorization') || headers.get('Authorization');
        if (a) applyOAuthToken(a);
      } else if (typeof headers === 'object') {
        var a = headers['Authorization'] || headers['authorization'];
        if (a) applyOAuthToken(a);
      }
    } catch (e) {}
  };

  var origFetch = window.fetch;
  window.fetch = function(){
    try {
      var input = arguments[0];
      var init = arguments[1];
      var urlStr = (input && input.url) ? input.url : String(input || '');
      extract(urlStr);
      if (init && init.headers) checkHeaders(init.headers, urlStr);
    } catch (e) {}
    return origFetch.apply(this, arguments);
  };

  var origOpen = XMLHttpRequest.prototype.open;
  XMLHttpRequest.prototype.open = function(m, u){
    this.__vesselTargetUrl = String(u || '');
    extract(this.__vesselTargetUrl);
    return origOpen.apply(this, arguments);
  };

  var origSetHeader = XMLHttpRequest.prototype.setRequestHeader;
  XMLHttpRequest.prototype.setRequestHeader = function(header, value) {
    if (header && header.toLowerCase() === 'authorization' && value && isScApiUrl(this.__vesselTargetUrl || '')) {
      applyOAuthToken(value);
    }
    return origSetHeader.apply(this, arguments);
  };

  var checkCookies = function() {
    try {
      var m = document.cookie.match(/(?:^|;\s*)oauth_token=([^;]+)/);
      if (m && m[1]) applyOAuthToken(decodeURIComponent(m[1]));
    } catch (e) {}
  };

  setInterval(checkCookies, 500);
})();"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_safe_raster_mime_allows_raster_and_rejects_svg_or_html() {
        // 1x1 PNG (IHDR)
        let mut png = Vec::from(&b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR"[..]);
        png.extend_from_slice(&1u32.to_be_bytes());
        png.extend_from_slice(&1u32.to_be_bytes());
        assert_eq!(detect_safe_raster_mime(&png), Some("image/png"));

        // 1x1 JPEG (SOI + SOF0)
        let jpeg: &[u8] = &[
            0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x0B, 0x08, 0x00, 0x01, 0x00, 0x01, 0x01, 0x01, 0x11,
            0x00,
        ];
        assert_eq!(detect_safe_raster_mime(jpeg), Some("image/jpeg"));

        // 1x1 GIF89a
        assert_eq!(
            detect_safe_raster_mime(b"GIF89a\x01\x00\x01\x00"),
            Some("image/gif")
        );

        // 1x1 WebP (VP8L)
        let mut webp = Vec::from(&b"RIFF\x12\x00\x00\x00WEBPVP8L\x05\x00\x00\x00\x2F"[..]);
        webp.extend_from_slice(&0u32.to_le_bytes()); // w=1, h=1
        assert_eq!(detect_safe_raster_mime(&webp), Some("image/webp"));

        // 1x1 AVIF (ftyp + meta -> iprp -> ipco -> ispe)
        let mut ispe = Vec::new();
        ispe.extend_from_slice(&20u32.to_be_bytes());
        ispe.extend_from_slice(b"ispe");
        ispe.extend_from_slice(&0u32.to_be_bytes()); // version/flags
        ispe.extend_from_slice(&1u32.to_be_bytes()); // w=1
        ispe.extend_from_slice(&1u32.to_be_bytes()); // h=1
        let mut ipco = Vec::new();
        ipco.extend_from_slice(&((8 + ispe.len()) as u32).to_be_bytes());
        ipco.extend_from_slice(b"ipco");
        ipco.extend_from_slice(&ispe);
        let mut iprp = Vec::new();
        iprp.extend_from_slice(&((8 + ipco.len()) as u32).to_be_bytes());
        iprp.extend_from_slice(b"iprp");
        iprp.extend_from_slice(&ipco);
        let mut meta = Vec::new();
        meta.extend_from_slice(&((12 + iprp.len()) as u32).to_be_bytes());
        meta.extend_from_slice(b"meta");
        meta.extend_from_slice(&0u32.to_be_bytes());
        meta.extend_from_slice(&iprp);
        let mut avif = Vec::new();
        avif.extend_from_slice(&16u32.to_be_bytes());
        avif.extend_from_slice(b"ftypavif\x00\x00\x00\x00");
        avif.extend_from_slice(&meta);
        assert_eq!(detect_safe_raster_mime(&avif), Some("image/avif"));

        // BMP/DIB-in-ICO: valid BITMAPINFOHEADER (40) & BITMAPCOREHEADER (12) allowed;
        // forged small ICONDIRENTRY wrapping oversized DIB must be rejected.
        let mut ico_ok = vec![0x00, 0x00, 0x01, 0x00, 0x01, 0x00];
        ico_ok.extend_from_slice(&[16, 16, 0, 0, 1, 0, 32, 0]);
        ico_ok.extend_from_slice(&40u32.to_le_bytes());
        ico_ok.extend_from_slice(&22u32.to_le_bytes());
        ico_ok.extend_from_slice(&40u32.to_le_bytes()); // biSize = 40
        ico_ok.extend_from_slice(&16i32.to_le_bytes()); // biWidth = 16
        ico_ok.extend_from_slice(&32i32.to_le_bytes()); // biHeight = 32 (doubled in ICO)
        ico_ok.resize(22 + 40, 0);
        assert_eq!(detect_safe_raster_mime(&ico_ok), Some("image/x-icon"));

        let mut ico_core_ok = vec![0x00, 0x00, 0x01, 0x00, 0x01, 0x00];
        ico_core_ok.extend_from_slice(&[16, 16, 0, 0, 1, 0, 24, 0]);
        ico_core_ok.extend_from_slice(&12u32.to_le_bytes());
        ico_core_ok.extend_from_slice(&22u32.to_le_bytes());
        ico_core_ok.extend_from_slice(&12u32.to_le_bytes()); // bcSize = 12
        ico_core_ok.extend_from_slice(&16u16.to_le_bytes()); // bcWidth = 16
        ico_core_ok.extend_from_slice(&32u16.to_le_bytes()); // bcHeight = 32
        ico_core_ok.extend_from_slice(&[1, 0, 24, 0]);
        assert_eq!(detect_safe_raster_mime(&ico_core_ok), Some("image/x-icon"));

        let mut ico_bomb = vec![0x00, 0x00, 0x01, 0x00, 0x01, 0x00];
        ico_bomb.extend_from_slice(&[16, 16, 0, 0, 1, 0, 32, 0]);
        ico_bomb.extend_from_slice(&40u32.to_le_bytes());
        ico_bomb.extend_from_slice(&22u32.to_le_bytes());
        ico_bomb.extend_from_slice(&40u32.to_le_bytes()); // biSize = 40
        ico_bomb.extend_from_slice(&10000i32.to_le_bytes()); // biWidth bomb
        ico_bomb.extend_from_slice(&20000i32.to_le_bytes()); // biHeight bomb
        ico_bomb.resize(22 + 40, 0);
        assert_eq!(detect_safe_raster_mime(&ico_bomb), None);

        // PNG-in-ICO: valid 16x16 allowed; dimension mismatch (64x64) and bomb (8192x4096) rejected.
        let make_png_ico = |dir_w: u8, dir_h: u8, pw: u32, ph: u32| -> Vec<u8> {
            let mut inner = Vec::from(&b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR"[..]);
            inner.extend_from_slice(&pw.to_be_bytes());
            inner.extend_from_slice(&ph.to_be_bytes());
            let mut ico = vec![0x00, 0x00, 0x01, 0x00, 0x01, 0x00];
            ico.extend_from_slice(&[dir_w, dir_h, 0, 0, 1, 0, 32, 0]);
            ico.extend_from_slice(&(inner.len() as u32).to_le_bytes());
            ico.extend_from_slice(&22u32.to_le_bytes());
            ico.extend_from_slice(&inner);
            ico
        };
        assert_eq!(detect_safe_raster_mime(&make_png_ico(16, 16, 16, 16)), Some("image/x-icon"));
        assert_eq!(detect_safe_raster_mime(&make_png_ico(16, 16, 64, 64)), None);
        assert_eq!(detect_safe_raster_mime(&make_png_ico(16, 16, 8192, 4096)), None);

        // BMP-in-ICO: mismatch / odd biHeight, unknown dib_size, dib_size > entry.len(), i32::MIN, offset overflow.
        let mut ico_odd_h = vec![0x00, 0x00, 0x01, 0x00, 0x01, 0x00];
        ico_odd_h.extend_from_slice(&[16, 16, 0, 0, 1, 0, 32, 0]);
        ico_odd_h.extend_from_slice(&40u32.to_le_bytes());
        ico_odd_h.extend_from_slice(&22u32.to_le_bytes());
        ico_odd_h.extend_from_slice(&40u32.to_le_bytes());
        ico_odd_h.extend_from_slice(&16i32.to_le_bytes());
        ico_odd_h.extend_from_slice(&17i32.to_le_bytes()); // odd / != 2*16
        ico_odd_h.resize(22 + 40, 0);
        assert_eq!(detect_safe_raster_mime(&ico_odd_h), None);

        let mut ico_unk_dib = vec![0x00, 0x00, 0x01, 0x00, 0x01, 0x00];
        ico_unk_dib.extend_from_slice(&[16, 16, 0, 0, 1, 0, 32, 0]);
        ico_unk_dib.extend_from_slice(&16u32.to_le_bytes());
        ico_unk_dib.extend_from_slice(&22u32.to_le_bytes());
        ico_unk_dib.extend_from_slice(&16u32.to_le_bytes()); // unknown dib_size = 16
        ico_unk_dib.resize(22 + 16, 0);
        assert_eq!(detect_safe_raster_mime(&ico_unk_dib), None);

        let mut ico_dib_over = vec![0x00, 0x00, 0x01, 0x00, 0x01, 0x00];
        ico_dib_over.extend_from_slice(&[16, 16, 0, 0, 1, 0, 32, 0]);
        ico_dib_over.extend_from_slice(&40u32.to_le_bytes());
        ico_dib_over.extend_from_slice(&22u32.to_le_bytes());
        ico_dib_over.extend_from_slice(&108u32.to_le_bytes()); // dib_size > entry.len()
        ico_dib_over.extend_from_slice(&16i32.to_le_bytes());
        ico_dib_over.extend_from_slice(&32i32.to_le_bytes());
        ico_dib_over.resize(22 + 40, 0);
        assert_eq!(detect_safe_raster_mime(&ico_dib_over), None);

        let mut ico_i32_min = vec![0x00, 0x00, 0x01, 0x00, 0x01, 0x00];
        ico_i32_min.extend_from_slice(&[16, 16, 0, 0, 1, 0, 32, 0]);
        ico_i32_min.extend_from_slice(&40u32.to_le_bytes());
        ico_i32_min.extend_from_slice(&22u32.to_le_bytes());
        ico_i32_min.extend_from_slice(&40u32.to_le_bytes());
        ico_i32_min.extend_from_slice(&i32::MIN.to_le_bytes());
        ico_i32_min.extend_from_slice(&i32::MIN.to_le_bytes());
        ico_i32_min.resize(22 + 40, 0);
        assert_eq!(detect_safe_raster_mime(&ico_i32_min), None);

        let mut ico_off_overflow = vec![0x00, 0x00, 0x01, 0x00, 0x01, 0x00];
        ico_off_overflow.extend_from_slice(&[16, 16, 0, 0, 1, 0, 32, 0]);
        ico_off_overflow.extend_from_slice(&40u32.to_le_bytes()); // img_size
        ico_off_overflow.extend_from_slice(&(u32::MAX - 10).to_le_bytes()); // img_off overflow
        assert_eq!(detect_safe_raster_mime(&ico_off_overflow), None);

        // Top-level BMP: valid 54-byte BITMAPINFOHEADER allowed; truncated header claiming huge dib_size rejected.
        let mut bmp_ok = vec![0u8; 54];
        bmp_ok[0..2].copy_from_slice(b"BM");
        bmp_ok[14..18].copy_from_slice(&40u32.to_le_bytes());
        bmp_ok[18..22].copy_from_slice(&16i32.to_le_bytes());
        bmp_ok[22..26].copy_from_slice(&16i32.to_le_bytes());
        assert_eq!(detect_safe_raster_mime(&bmp_ok), Some("image/bmp"));

        let mut bmp_trunc = vec![0u8; 54];
        bmp_trunc[0..2].copy_from_slice(b"BM");
        bmp_trunc[14..18].copy_from_slice(&124u32.to_le_bytes()); // claims 14 + 124 = 138 bytes
        bmp_trunc[18..22].copy_from_slice(&16i32.to_le_bytes());
        bmp_trunc[22..26].copy_from_slice(&16i32.to_le_bytes());
        assert_eq!(detect_safe_raster_mime(&bmp_trunc), None);

        // AVIF > 64 sibling boxes must fail closed even when an earlier valid ispe exists.
        let mut avif_many = Vec::new();
        avif_many.extend_from_slice(&16u32.to_be_bytes());
        avif_many.extend_from_slice(b"ftypavif\x00\x00\x00\x00");
        avif_many.extend_from_slice(&meta);
        for _ in 0..64 {
            avif_many.extend_from_slice(&8u32.to_be_bytes());
            avif_many.extend_from_slice(b"free");
        }
        assert_eq!(detect_safe_raster_mime(&avif_many), None);

        // Pixel-bomb & fail-closed checks: truncated / stuffed JPEG, headerless WebP/AVIF, SVG, HTML
        assert_eq!(detect_safe_raster_mime(&[0xFF, 0xD8, 0xFF, 0x00, 0x00, 0x00]), None);
        assert_eq!(detect_safe_raster_mime(b"RIFF\x00\x00\x00\x00WEBPJUNK\x00\x00\x00\x00"), None);
        assert_eq!(detect_safe_raster_mime(b"\x00\x00\x00\x1cftypavif\x00\x00\x00\x00"), None);
        assert_eq!(detect_safe_raster_mime(b"<svg xmlns='http://www.w3.org/2000/svg'/>"), None);
        assert_eq!(detect_safe_raster_mime(b"<!DOCTYPE html><script>alert(1)</script>"), None);
    }

    #[test]
    fn detect_safe_raster_mime_edge_cases_ico_bmp_avif() {
        let make_box = |tag: &[u8; 4], payload: &[u8]| -> Vec<u8> {
            let mut b = Vec::with_capacity(8 + payload.len());
            b.extend_from_slice(&((8 + payload.len()) as u32).to_be_bytes());
            b.extend_from_slice(tag);
            b.extend_from_slice(payload);
            b
        };
        let make_ftyp = |major: &[u8; 4], compat: &[&[u8; 4]]| -> Vec<u8> {
            let mut payload = Vec::with_capacity(8 + compat.len() * 4);
            payload.extend_from_slice(major);
            payload.extend_from_slice(&0u32.to_be_bytes());
            for brand in compat {
                payload.extend_from_slice(*brand);
            }
            make_box(b"ftyp", &payload)
        };
        let make_ispe = |w: u32, h: u32| -> Vec<u8> {
            let mut payload = Vec::with_capacity(12);
            payload.extend_from_slice(&0u32.to_be_bytes());
            payload.extend_from_slice(&w.to_be_bytes());
            payload.extend_from_slice(&h.to_be_bytes());
            make_box(b"ispe", &payload)
        };
        let make_meta = |children: &[u8]| -> Vec<u8> {
            let mut payload = Vec::with_capacity(4 + children.len());
            payload.extend_from_slice(&0u32.to_be_bytes());
            payload.extend_from_slice(children);
            make_box(b"meta", &payload)
        };
        let wrap_meta_ispe = |ispe_bytes: &[u8]| -> Vec<u8> {
            let ipco = make_box(b"ipco", ispe_bytes);
            let iprp = make_box(b"iprp", &ipco);
            make_meta(&iprp)
        };
        let make_png_ico = |dir_w: u8, dir_h: u8, inner: &[u8]| -> Vec<u8> {
            let mut ico = vec![0x00, 0x00, 0x01, 0x00, 0x01, 0x00];
            ico.extend_from_slice(&[dir_w, dir_h, 0, 0, 1, 0, 32, 0]);
            ico.extend_from_slice(&(inner.len() as u32).to_le_bytes());
            ico.extend_from_slice(&22u32.to_le_bytes());
            ico.extend_from_slice(inner);
            ico
        };

        // ICO w=0/h=0 (256x256): PNG-in-ICO 256x256 valid, mismatch rejected.
        let mut png256 = Vec::from(&b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR"[..]);
        png256.extend_from_slice(&256u32.to_be_bytes());
        png256.extend_from_slice(&256u32.to_be_bytes());
        assert_eq!(detect_safe_raster_mime(&make_png_ico(0, 0, &png256)), Some("image/x-icon"));
        let mut png16 = Vec::from(&b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR"[..]);
        png16.extend_from_slice(&16u32.to_be_bytes());
        png16.extend_from_slice(&16u32.to_be_bytes());
        assert_eq!(detect_safe_raster_mime(&make_png_ico(0, 0, &png16)), None);

        // ICO w=0/h=0 (256x256): BMP-in-ICO requires dh = 512.
        let mut ico_bmp256 = vec![0x00, 0x00, 0x01, 0x00, 0x01, 0x00];
        ico_bmp256.extend_from_slice(&[0, 0, 0, 0, 1, 0, 32, 0]);
        ico_bmp256.extend_from_slice(&40u32.to_le_bytes());
        ico_bmp256.extend_from_slice(&22u32.to_le_bytes());
        ico_bmp256.extend_from_slice(&40u32.to_le_bytes());
        ico_bmp256.extend_from_slice(&256i32.to_le_bytes());
        ico_bmp256.extend_from_slice(&512i32.to_le_bytes());
        ico_bmp256.resize(22 + 40, 0);
        assert_eq!(detect_safe_raster_mime(&ico_bmp256), Some("image/x-icon"));

        let mut ico_bmp256_bad_h = ico_bmp256.clone();
        ico_bmp256_bad_h[30..34].copy_from_slice(&256i32.to_le_bytes());
        assert_eq!(detect_safe_raster_mime(&ico_bmp256_bad_h), None);

        // Multi-entry ICO: entry 0 valid (16x16), entry 1 bomb (10000x20000) -> rejected.
        let mut ico_multi = vec![0x00, 0x00, 0x01, 0x00, 0x02, 0x00];
        ico_multi.extend_from_slice(&[16, 16, 0, 0, 1, 0, 32, 0]);
        ico_multi.extend_from_slice(&40u32.to_le_bytes());
        ico_multi.extend_from_slice(&38u32.to_le_bytes());
        ico_multi.extend_from_slice(&[16, 16, 0, 0, 1, 0, 32, 0]);
        ico_multi.extend_from_slice(&40u32.to_le_bytes());
        ico_multi.extend_from_slice(&78u32.to_le_bytes());
        let mut dib_ok = vec![0u8; 40];
        dib_ok[0..4].copy_from_slice(&40u32.to_le_bytes());
        dib_ok[4..8].copy_from_slice(&16i32.to_le_bytes());
        dib_ok[8..12].copy_from_slice(&32i32.to_le_bytes());
        let mut dib_bomb = vec![0u8; 40];
        dib_bomb[0..4].copy_from_slice(&40u32.to_le_bytes());
        dib_bomb[4..8].copy_from_slice(&10_000i32.to_le_bytes());
        dib_bomb[8..12].copy_from_slice(&20_000i32.to_le_bytes());
        ico_multi.extend_from_slice(&dib_ok);
        ico_multi.extend_from_slice(&dib_bomb);
        assert_eq!(detect_safe_raster_mime(&ico_multi), None);

        // Truncated PNG-in-ICO (< 24 bytes).
        let png_trunc = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x10";
        assert_eq!(detect_safe_raster_mime(&make_png_ico(16, 16, png_trunc)), None);

        // ICO count == 0, count > 64, img_off < dir_end.
        assert_eq!(detect_safe_raster_mime(&[0x00, 0x00, 0x01, 0x00, 0x00, 0x00]), None);
        let mut ico_too_many = vec![0x00, 0x00, 0x01, 0x00, 65, 0];
        ico_too_many.resize(6 + 65 * 16, 0);
        assert_eq!(detect_safe_raster_mime(&ico_too_many), None);
        let mut ico_bad_off = vec![0x00, 0x00, 0x01, 0x00, 0x01, 0x00];
        ico_bad_off.extend_from_slice(&[16, 16, 0, 0, 1, 0, 32, 0]);
        ico_bad_off.extend_from_slice(&40u32.to_le_bytes());
        ico_bad_off.extend_from_slice(&10u32.to_le_bytes()); // < dir_end (22)
        ico_bad_off.resize(62, 0);
        assert_eq!(detect_safe_raster_mime(&ico_bad_off), None);

        // Top-level BMP: dib_size 12, 108, 124, 16, negative biHeight, i32::MIN.
        let mut bmp12 = vec![0u8; 26];
        bmp12[0..2].copy_from_slice(b"BM");
        bmp12[14..18].copy_from_slice(&12u32.to_le_bytes());
        bmp12[18..20].copy_from_slice(&16u16.to_le_bytes());
        bmp12[20..22].copy_from_slice(&16u16.to_le_bytes());
        assert_eq!(detect_safe_raster_mime(&bmp12), Some("image/bmp"));

        for dib_size in [108u32, 124u32] {
            let mut bmp = vec![0u8; 14 + dib_size as usize];
            bmp[0..2].copy_from_slice(b"BM");
            bmp[14..18].copy_from_slice(&dib_size.to_le_bytes());
            bmp[18..22].copy_from_slice(&16i32.to_le_bytes());
            bmp[22..26].copy_from_slice(&16i32.to_le_bytes());
            assert_eq!(detect_safe_raster_mime(&bmp), Some("image/bmp"));
        }

        let mut bmp16 = vec![0u8; 30];
        bmp16[0..2].copy_from_slice(b"BM");
        bmp16[14..18].copy_from_slice(&16u32.to_le_bytes());
        assert_eq!(detect_safe_raster_mime(&bmp16), None);

        let mut bmp_neg_h = vec![0u8; 54];
        bmp_neg_h[0..2].copy_from_slice(b"BM");
        bmp_neg_h[14..18].copy_from_slice(&40u32.to_le_bytes());
        bmp_neg_h[18..22].copy_from_slice(&16i32.to_le_bytes());
        bmp_neg_h[22..26].copy_from_slice(&(-16i32).to_le_bytes());
        assert_eq!(detect_safe_raster_mime(&bmp_neg_h), Some("image/bmp"));

        let mut bmp_i32_min = vec![0u8; 54];
        bmp_i32_min[0..2].copy_from_slice(b"BM");
        bmp_i32_min[14..18].copy_from_slice(&40u32.to_le_bytes());
        bmp_i32_min[18..22].copy_from_slice(&16i32.to_le_bytes());
        bmp_i32_min[22..26].copy_from_slice(&i32::MIN.to_le_bytes());
        assert_eq!(detect_safe_raster_mime(&bmp_i32_min), None);

        // AVIF: ispe bomb and valid + bomb sibling ispe.
        let mut avif_bomb = make_ftyp(b"avif", &[]);
        avif_bomb.extend_from_slice(&wrap_meta_ispe(&make_ispe(10_000, 16)));
        assert_eq!(detect_safe_raster_mime(&avif_bomb), None);

        let mut both_ispe = make_ispe(16, 16);
        both_ispe.extend_from_slice(&make_ispe(10_000, 16));
        let mut avif_sibling_bomb = make_ftyp(b"avif", &[]);
        avif_sibling_bomb.extend_from_slice(&wrap_meta_ispe(&both_ispe));
        assert_eq!(detect_safe_raster_mime(&avif_sibling_bomb), None);

        // AVIF: raw_size == 1 (64-bit extended size box) valid and invalid/truncated.
        let mut ispe_ext = Vec::with_capacity(28);
        ispe_ext.extend_from_slice(&1u32.to_be_bytes());
        ispe_ext.extend_from_slice(b"ispe");
        ispe_ext.extend_from_slice(&28u64.to_be_bytes());
        ispe_ext.extend_from_slice(&0u32.to_be_bytes());
        ispe_ext.extend_from_slice(&16u32.to_be_bytes());
        ispe_ext.extend_from_slice(&16u32.to_be_bytes());
        let mut avif_ext_ok = make_ftyp(b"avif", &[]);
        avif_ext_ok.extend_from_slice(&wrap_meta_ispe(&ispe_ext));
        assert_eq!(detect_safe_raster_mime(&avif_ext_ok), Some("image/avif"));

        let mut ispe_ext_bad = Vec::with_capacity(16);
        ispe_ext_bad.extend_from_slice(&1u32.to_be_bytes());
        ispe_ext_bad.extend_from_slice(b"ispe");
        ispe_ext_bad.extend_from_slice(&12u64.to_be_bytes()); // ext < header_len (16)
        let mut avif_ext_bad = make_ftyp(b"avif", &[]);
        avif_ext_bad.extend_from_slice(&wrap_meta_ispe(&ispe_ext_bad));
        assert_eq!(detect_safe_raster_mime(&avif_ext_bad), None);

        // AVIF: raw_size == 0 (box extends to EOF) valid meta and truncated ispe.
        let ipco_ok = make_box(b"ipco", &make_ispe(16, 16));
        let iprp_ok = make_box(b"iprp", &ipco_ok);
        let mut avif_eof_ok = make_ftyp(b"avif", &[]);
        avif_eof_ok.extend_from_slice(&0u32.to_be_bytes());
        avif_eof_ok.extend_from_slice(b"meta");
        avif_eof_ok.extend_from_slice(&0u32.to_be_bytes());
        avif_eof_ok.extend_from_slice(&iprp_ok);
        assert_eq!(detect_safe_raster_mime(&avif_eof_ok), Some("image/avif"));

        let mut avif_eof_trunc = make_ftyp(b"avif", &[]);
        avif_eof_trunc.extend_from_slice(&0u32.to_be_bytes());
        avif_eof_trunc.extend_from_slice(b"ispe");
        avif_eof_trunc.extend_from_slice(&0u32.to_be_bytes());
        avif_eof_trunc.extend_from_slice(&16u32.to_be_bytes()); // payload = 8 < 12
        assert_eq!(detect_safe_raster_mime(&avif_eof_trunc), None);

        // AVIF: nesting depth > 6 (meta->iprp->ipco->iprp->ipco->iprp->ipco->ispe => depth 7).
        let mut nested = make_ispe(16, 16);
        for _ in 0..3 {
            nested = make_box(b"ipco", &nested);
            nested = make_box(b"iprp", &nested);
        }
        let mut avif_deep = make_ftyp(b"avif", &[]);
        avif_deep.extend_from_slice(&make_meta(&nested));
        assert_eq!(detect_safe_raster_mime(&avif_deep), None);

        // AVIF: truncated meta (< 4 byte FullBox header) fails closed even after a valid ispe.
        let mut avif_trunc_meta = make_ftyp(b"avif", &[]);
        avif_trunc_meta.extend_from_slice(&wrap_meta_ispe(&make_ispe(16, 16)));
        avif_trunc_meta.extend_from_slice(&make_box(b"meta", &[0, 0]));
        assert_eq!(detect_safe_raster_mime(&avif_trunc_meta), None);

        // AVIF: mif1 without avif/avis compat rejected; mif1 with avif compat accepted.
        let mut avif_mif1_no_compat = make_ftyp(b"mif1", &[b"heic"]);
        avif_mif1_no_compat.extend_from_slice(&wrap_meta_ispe(&make_ispe(16, 16)));
        assert_eq!(detect_safe_raster_mime(&avif_mif1_no_compat), None);

        let mut avif_mif1_ok = make_ftyp(b"mif1", &[b"miaf", b"avif"]);
        avif_mif1_ok.extend_from_slice(&wrap_meta_ispe(&make_ispe(16, 16)));
        assert_eq!(detect_safe_raster_mime(&avif_mif1_ok), Some("image/avif"));

        // AVIF: avis with moov box rejected fail-closed.
        let mut avif_avis_moov = make_ftyp(b"avis", &[]);
        avif_avis_moov.extend_from_slice(&wrap_meta_ispe(&make_ispe(16, 16)));
        avif_avis_moov.extend_from_slice(&make_box(b"moov", &[]));
        assert_eq!(detect_safe_raster_mime(&avif_avis_moov), None);
    }

    #[test]
    fn detect_safe_raster_mime_webp_vp8x_scans_bitstream_and_anmf() {
        let make_riff_chunk = |tag: &[u8; 4], payload: &[u8]| -> Vec<u8> {
            let mut out = Vec::with_capacity(8 + payload.len() + (payload.len() & 1));
            out.extend_from_slice(tag);
            out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            out.extend_from_slice(payload);
            if payload.len() & 1 == 1 {
                out.push(0);
            }
            out
        };
        let make_webp = |chunks: &[Vec<u8>]| -> Vec<u8> {
            let body_len: usize = chunks.iter().map(|c| c.len()).sum();
            let mut out = Vec::with_capacity(12 + body_len);
            out.extend_from_slice(b"RIFF");
            out.extend_from_slice(&((4 + body_len) as u32).to_le_bytes());
            out.extend_from_slice(b"WEBP");
            for chunk in chunks {
                out.extend_from_slice(chunk);
            }
            out
        };
        let make_vp8x = |flags: u8, w: u32, h: u32| -> Vec<u8> {
            let wm1 = (w - 1).to_le_bytes();
            let hm1 = (h - 1).to_le_bytes();
            let payload = [flags, 0, 0, 0, wm1[0], wm1[1], wm1[2], hm1[0], hm1[1], hm1[2]];
            make_riff_chunk(b"VP8X", &payload)
        };
        let make_vp8l = |w: u32, h: u32| -> Vec<u8> {
            let bits = ((w - 1) & 0x3FFF) | (((h - 1) & 0x3FFF) << 14);
            let mut payload = Vec::with_capacity(5);
            payload.push(0x2F);
            payload.extend_from_slice(&bits.to_le_bytes());
            make_riff_chunk(b"VP8L", &payload)
        };
        let make_vp8 = |w: u16, h: u16| -> Vec<u8> {
            let mut payload = vec![0x00, 0x00, 0x00, 0x9D, 0x01, 0x2A];
            payload.extend_from_slice(&(w & 0x3FFF).to_le_bytes());
            payload.extend_from_slice(&(h & 0x3FFF).to_le_bytes());
            make_riff_chunk(b"VP8 ", &payload)
        };
        let make_anmf = |fw: u32, fh: u32, inner: &[u8]| -> Vec<u8> {
            let fwm1 = (fw - 1).to_le_bytes();
            let fhm1 = (fh - 1).to_le_bytes();
            let mut payload = Vec::with_capacity(16 + inner.len());
            payload.extend_from_slice(&[0, 0, 0, 0, 0, 0]); // frame X, Y
            payload.extend_from_slice(&[fwm1[0], fwm1[1], fwm1[2]]);
            payload.extend_from_slice(&[fhm1[0], fhm1[1], fhm1[2]]);
            payload.extend_from_slice(&[10, 0, 0, 0]); // duration + flags
            payload.extend_from_slice(inner);
            make_riff_chunk(b"ANMF", &payload)
        };

        // 1. Valid VP8X + VP8L (single-frame extended WebP)
        let valid_vp8x_vp8l = make_webp(&[make_vp8x(0x10, 64, 64), make_vp8l(64, 64)]);
        assert_eq!(detect_safe_raster_mime(&valid_vp8x_vp8l), Some("image/webp"));

        // 2. Valid animated VP8X + ANIM + ANMF (with valid inner VP8L)
        let valid_anim = make_webp(&[
            make_vp8x(0x02, 64, 64),
            make_riff_chunk(b"ANIM", &[0, 0, 0, 0, 0, 0]),
            make_anmf(64, 64, &make_vp8l(64, 64)),
        ]);
        assert_eq!(detect_safe_raster_mime(&valid_anim), Some("image/webp"));

        // 3. Bare VP8X without any image bitstream fails closed
        let bare_vp8x = make_webp(&[make_vp8x(0x00, 1, 1)]);
        assert_eq!(detect_safe_raster_mime(&bare_vp8x), None);

        // 4. Forged 1x1 VP8X followed by oversized VP8L (10000x10000) -> rejected
        let vp8x_bomb_vp8l = make_webp(&[make_vp8x(0x00, 1, 1), make_vp8l(10_000, 10_000)]);
        assert_eq!(detect_safe_raster_mime(&vp8x_bomb_vp8l), None);

        // 5. Forged 1x1 VP8X followed by oversized VP8  (10000x10000) -> rejected
        let vp8x_bomb_vp8 = make_webp(&[make_vp8x(0x00, 1, 1), make_vp8(10_000, 10_000)]);
        assert_eq!(detect_safe_raster_mime(&vp8x_bomb_vp8), None);

        // 6. Forged 1x1 VP8X followed by oversized ANMF header (10000x10000) -> rejected
        let vp8x_bomb_anmf_hdr = make_webp(&[
            make_vp8x(0x02, 1, 1),
            make_anmf(10_000, 10_000, &make_vp8l(1, 1)),
        ]);
        assert_eq!(detect_safe_raster_mime(&vp8x_bomb_anmf_hdr), None);

        // 7. Forged 1x1 VP8X + 1x1 ANMF wrapping oversized inner VP8L (10000x10000) -> rejected
        let vp8x_bomb_anmf_inner = make_webp(&[
            make_vp8x(0x02, 1, 1),
            make_anmf(1, 1, &make_vp8l(10_000, 10_000)),
        ]);
        assert_eq!(detect_safe_raster_mime(&vp8x_bomb_anmf_inner), None);

        // 8. Truncated/header-only ANMF without inner bitstream -> rejected fail-closed
        let vp8x_empty_anmf = make_webp(&[make_vp8x(0x02, 16, 16), make_anmf(16, 16, &[])]);
        assert_eq!(detect_safe_raster_mime(&vp8x_empty_anmf), None);
    }

    #[test]
    fn approved_picker_registry_and_path_safety_work() {
        assert!(!is_safe_local_path(Path::new(r"\\server\share\track.mp3")));
        #[cfg(windows)]
        assert!(!is_safe_local_path(Path::new(r"C:\music\track.mp3:hidden")));
        #[cfg(not(windows))]
        assert!(is_safe_local_path(Path::new("/music/AC:DC - Track.mp3")));
        assert!(verify_approved_picked_file(r"C:\nonexistent\unapproved.png").is_err());

        let dir = std::env::temp_dir().join(format!("vessel-picker-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("cover.png");
        std::fs::write(&file, b"\x89PNG\r\n\x1a\n").unwrap();

        let file_str = file.to_string_lossy().to_string();
        assert!(verify_approved_picked_file(&file_str).is_err());
        approve_picked_file(&file_str);
        assert!(verify_approved_picked_file(&file_str).is_ok());

        let dir_str = dir.to_string_lossy().to_string();
        assert!(verify_approved_picked_folder(&dir_str).is_err());
        approve_picked_folder(&dir_str);
        assert!(verify_approved_picked_folder(&dir_str).is_ok());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn validate_playable_tracks_blocks_unapproved_local_files_and_allows_approved() {
        use vessel_core::model::{PlaybackCapability, TrackOrigin, TrackRef};
        let dir = std::env::temp_dir().join(format!("vessel-local-guard-{}", uuid::Uuid::new_v4()));
        let cache_dir = dir.join("cache");
        let unapproved_dir = dir.join("outside");
        let approved_dir = dir.join("picked");
        std::fs::create_dir_all(&cache_dir).unwrap();
        std::fs::create_dir_all(&unapproved_dir).unwrap();
        std::fs::create_dir_all(&approved_dir).unwrap();

        let outside_file = unapproved_dir.join("secret.mp3");
        let picked_file = approved_dir.join("song.mp3");
        let cached_file = cache_dir.join("cached.mp3");
        std::fs::write(&outside_file, b"ID3").unwrap();
        std::fs::write(&picked_file, b"ID3").unwrap();
        std::fs::write(&cached_file, b"ID3").unwrap();

        let make_local = |p: &Path| TrackRef {
            provider: ProviderKind::Local,
            id: "loc-1".to_string(),
            title: "Song".to_string(),
            artists: vec!["Artist".to_string()],
            duration_ms: Some(1000),
            artwork_url: None,
            web_url: url::Url::from_file_path(p).unwrap(),
            capability: PlaybackCapability::Full,
            genres: vec![],
            explicit: false,
            drm: false,
            isrc: None,
            origin: TrackOrigin::Original,
            album_url: None,
            album_title: None,
            artist_ids: Vec::new(),
            play_count: None,
        };

        let outside_track = make_local(&outside_file);
        assert!(
            validate_playable_tracks_with_context(&[outside_track], &[], None, &cache_dir)
                .is_err()
        );

        let picked_track = make_local(&picked_file);
        assert!(
            validate_playable_tracks_with_context(
                std::slice::from_ref(&picked_track),
                &[],
                None,
                &cache_dir
            )
            .is_err()
        );
        approve_local_track_path(&picked_file);
        assert!(
            validate_playable_tracks_with_context(&[picked_track], &[], None, &cache_dir).is_ok()
        );

        let cached_track = make_local(&cached_file);
        assert!(
            validate_playable_tracks_with_context(&[cached_track], &[], None, &cache_dir).is_ok()
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn c4_bounded_path_set_evicts_oldest_fifo_not_clear() {
        let mut set = BoundedPathSet::default();
        let p1 = PathBuf::from("a.mp3");
        let p2 = PathBuf::from("b.mp3");
        let p3 = PathBuf::from("c.mp3");
        let p4 = PathBuf::from("d.mp3");
        set.insert(p1.clone(), 3);
        set.insert(p2.clone(), 3);
        set.insert(p3.clone(), 3);
        // Дубликат не должен вытеснять старые записи.
        set.insert(p2.clone(), 3);
        assert!(set.contains(&p1));
        assert!(set.contains(&p2));
        assert!(set.contains(&p3));

        // 4-я запись вытесняет только самую старую (p1), сохраняя p2, p3, p4.
        set.insert(p4.clone(), 3);
        assert!(!set.contains(&p1));
        assert!(set.contains(&p2));
        assert!(set.contains(&p3));
        assert!(set.contains(&p4));
    }
}
