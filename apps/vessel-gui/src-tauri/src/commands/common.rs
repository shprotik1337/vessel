use std::{
    collections::HashSet,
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

pub fn lock<'a>(core: &'a CoreState<'a>) -> std::sync::MutexGuard<'a, GuiCore> {
    core.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Строгая проверка магических байтов растровых изображений.
/// Категорически отклоняет `text/html`, `image/svg+xml`, `application/xhtml+xml` и любые не-растровые форматы.
pub fn detect_safe_raster_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() < 4 {
        return None;
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some("image/png");
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("image/gif");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    if bytes.starts_with(b"BM") && bytes.len() >= 14 {
        return Some("image/bmp");
    }
    if bytes.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
        return Some("image/x-icon");
    }
    if bytes.len() >= 12
        && &bytes[4..8] == b"ftyp"
        && (&bytes[8..12] == b"avif" || &bytes[8..12] == b"avis" || &bytes[8..12] == b"mif1")
    {
        return Some("image/avif");
    }
    None
}

// ---------- Реестр путей, явно выбранных пользователем в нативных диалогах ----------

#[derive(Default)]
struct ApprovedPickerRegistry {
    files: HashSet<PathBuf>,
    folders: HashSet<PathBuf>,
    local_tracks: HashSet<PathBuf>,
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
                // Отклоняем NTFS Alternate Data Streams (`foo.mp3:hidden`, `dir::$INDEX_ALLOCATION`)
                if part.to_string_lossy().contains(':') {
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

/// Возвращает `true`, если трек является локальным файлом или ссылается на `file://`.
pub fn is_local_or_file_track(track: &vessel_core::model::TrackRef) -> bool {
    track.provider == ProviderKind::Local || track.web_url.scheme().eq_ignore_ascii_case("file")
}

pub fn is_approved_local_track_canon(
    canon: &Path,
    local_tracks: &[vessel_core::model::TrackRef],
    download_dir: Option<&Path>,
    cache_dir: &Path,
) -> bool {
    if let Ok(cache_root) = std::fs::canonicalize(cache_dir) {
        if canon.starts_with(&cache_root) {
            return true;
        }
    }
    if let Some(dl) = download_dir {
        if let Ok(dl_root) = std::fs::canonicalize(dl) {
            if canon.starts_with(&dl_root) {
                return true;
            }
        }
    }
    if let Ok(reg) = picker_registry().lock() {
        if reg.files.contains(canon)
            || reg.folders.iter().any(|dir| canon.starts_with(dir))
            || reg
                .local_tracks
                .iter()
                .any(|p| canon == p || (p.is_dir() && canon.starts_with(p)))
        {
            return true;
        }
    }
    for item in local_tracks {
        if item.web_url.scheme().eq_ignore_ascii_case("file") {
            if let Ok(p) = item.web_url.to_file_path() {
                if let Some(item_canon) = normalize_for_registry(&p) {
                    if canon == item_canon {
                        return true;
                    }
                }
            }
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
            let allowed_cache = std::fs::canonicalize(cache_dir).ok();
            let in_cache = allowed_cache
                .as_ref()
                .is_some_and(|root| canon.starts_with(root));
            if !in_cache {
                return Err("Недопустимый URL file:// для сетевого трека".to_string());
            }
        } else if !is_approved_local_track_canon(&canon, local_tracks, download_dir, cache_dir) {
            return Err("Доступ запрещён: локальный файл не подтверждён пользователем".to_string());
        }
    }
    Ok(())
}

pub fn validate_playable_tracks(
    core: &GuiCore,
    tracks: &[vessel_core::model::TrackRef],
) -> Result<(), String> {
    let needs_local_ctx = tracks.iter().any(|t| {
        t.provider == ProviderKind::Local || t.web_url.scheme().eq_ignore_ascii_case("file")
    });
    if !needs_local_ctx {
        return Ok(());
    }
    let local_tracks = core
        .storage
        .list_local_tracks()
        .map_err(|e| e.to_string())?;
    let download_dir = super::downloads::resolve_download_dir(core);
    let download_path = (!download_dir.trim().is_empty()).then(|| PathBuf::from(download_dir));
    let cache_dir = PathBuf::from(super::downloads::resolve_track_cache_dir(core));
    validate_playable_tracks_with_context(
        tracks,
        &local_tracks,
        download_path.as_deref(),
        &cache_dir,
    )
}

pub fn validate_playable_track(
    core: &GuiCore,
    track: &vessel_core::model::TrackRef,
) -> Result<(), String> {
    validate_playable_tracks(core, std::slice::from_ref(track))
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
            if reg.files.len() > 256 {
                reg.files.clear();
            }
            reg.files.insert(canon);
        }
    }
}

pub fn approve_picked_folder(raw: &str) {
    if let Some(canon) = normalize_for_registry(Path::new(raw)) {
        if let Ok(mut reg) = picker_registry().lock() {
            if reg.folders.len() > 256 {
                reg.folders.clear();
            }
            reg.folders.insert(canon);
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
        if let Ok(mut reg) = picker_registry().lock() {
            if reg.local_tracks.len() > 2048 {
                reg.local_tracks.clear();
            }
            reg.local_tracks.insert(canon);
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
        "local" => Ok(ProviderKind::Local),
        _ => Err(format!("неизвестный провайдер: {value}")),
    }
}

pub fn credential_kind_from_str(value: &str) -> Result<CredentialKind, String> {
    match value {
        "soundcloud" => Ok(CredentialKind::SoundCloudClientId),
        "soundcloud_oauth" => Ok(CredentialKind::SoundCloudOAuthToken),
        "yandex" => Ok(CredentialKind::YandexToken),
        "deezer" => Ok(CredentialKind::DeezerArl),
        "spotify" => Ok(CredentialKind::SpotifySpDc),
        "youtube" | "youtube_music" => Ok(CredentialKind::YouTubeCookie),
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
        assert_eq!(detect_safe_raster_mime(b"\x89PNG\r\n\x1a\n\x00\x00"), Some("image/png"));
        assert_eq!(detect_safe_raster_mime(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("image/jpeg"));
        assert_eq!(detect_safe_raster_mime(b"GIF89a\x01\x00"), Some("image/gif"));
        assert_eq!(detect_safe_raster_mime(b"RIFF\x00\x00\x00\x00WEBP"), Some("image/webp"));
        assert_eq!(detect_safe_raster_mime(b"\x00\x00\x00\x1cftypavif\x00\x00\x00\x00"), Some("image/avif"));
        assert_eq!(detect_safe_raster_mime(b"<svg xmlns='http://www.w3.org/2000/svg'/>"), None);
        assert_eq!(detect_safe_raster_mime(b"<!DOCTYPE html><script>alert(1)</script>"), None);
    }

    #[test]
    fn approved_picker_registry_and_path_safety_work() {
        assert!(!is_safe_local_path(Path::new(r"\\server\share\track.mp3")));
        assert!(!is_safe_local_path(Path::new(r"C:\music\track.mp3:hidden")));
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
}
