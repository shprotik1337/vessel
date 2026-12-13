use std::{
    collections::BTreeMap,
    fs,
    path::{Component, Path, PathBuf},
    sync::{Mutex, OnceLock},
};

use anyhow::{Context, Result, bail};
use url::Url;

use crate::model::{PlaybackCapability, PlaybackSource};

static DEEZER_CACHE_OVERRIDE: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();

fn deezer_cache_override() -> &'static Mutex<Option<PathBuf>> {
    DEEZER_CACHE_OVERRIDE.get_or_init(|| Mutex::new(None))
}

/// Задать каталог кэша расшифрованных треков Deezer вручную (используется `vessel-server`
/// под systemd `ProtectHome=true` / `ProtectSystem=strict`).
pub fn set_deezer_cache_dir(dir: Option<PathBuf>) {
    *deezer_cache_override()
        .lock()
        .unwrap_or_else(|p| p.into_inner()) = dir;
}

/// Проверяет, что `track_id` безопасен для формирования имени файла (защита от path traversal и reserved names Windows).
pub fn is_valid_track_id(track_id: &str) -> bool {
    !track_id.is_empty()
        && track_id.len() <= 64
        && track_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        && !crate::provider::download::is_windows_reserved_device_name(track_id)
}

pub fn deezer_cache_dir() -> PathBuf {
    if let Some(dir) = deezer_cache_override()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .as_ref()
    {
        return dir.clone();
    }
    #[cfg(unix)]
    {
        for server_root in ["/opt/vessel/data/cache", "/opt/vessel/cache"] {
            let p = Path::new(server_root);
            if fs::symlink_metadata(p)
                .is_ok_and(|meta| !meta.file_type().is_symlink() && meta.is_dir())
            {
                return p.join("deezer-cache");
            }
        }
    }
    directories::ProjectDirs::from("dev", "vessel", "vessel")
        .map(|dirs| dirs.cache_dir().to_path_buf())
        .unwrap_or_else(|| std::env::temp_dir().join("vessel"))
        .join("deezer-cache")
}

pub fn cache_track_path(track_id: &str, extension: &str) -> Result<PathBuf> {
    if !is_valid_track_id(track_id) {
        bail!("некорректный идентификатор трека Deezer");
    }
    if !matches!(extension, "mp3" | "flac") {
        bail!("недопустимое расширение кэша Deezer");
    }
    let base = deezer_cache_dir();
    let candidate = base.join(format!("{track_id}.{extension}"));
    if candidate.parent() != Some(base.as_path()) {
        bail!("путь кэша Deezer выходит за пределы каталога кэша");
    }
    Ok(candidate)
}

pub fn get_cached_track(track_id: &str) -> Option<PathBuf> {
    if !is_valid_track_id(track_id) {
        return None;
    }
    let cached_mp3 = cache_track_path(track_id, "mp3").ok()?;
    let cached_flac = cache_track_path(track_id, "flac").ok()?;
    if fs::symlink_metadata(&cached_mp3)
        .is_ok_and(|metadata| !metadata.file_type().is_symlink() && metadata.is_file() && metadata.len() > 0)
    {
        return Some(cached_mp3);
    }
    if fs::symlink_metadata(&cached_flac)
        .is_ok_and(|metadata| !metadata.file_type().is_symlink() && metadata.is_file() && metadata.len() > 0)
    {
        return Some(cached_flac);
    }
    None
}

const MAX_DEEZER_CACHE_BYTES: u64 = 512 * 1024 * 1024; // 512 MiB

pub fn write_cache(path: &Path, bytes: &[u8]) -> Result<()> {
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        bail!("недопустимый путь кэша Deezer");
    }
    let parent = path.parent().context("повреждённый путь кэша Deezer")?;
    if fs::symlink_metadata(parent).is_ok_and(|m| m.file_type().is_symlink()) {
        bail!("символические ссылки в каталоге кэша Deezer запрещены");
    }
    fs::create_dir_all(parent).context("не удалось создать кэш Deezer")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
    }
    if fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        bail!("символическая ссылка в целевом файле кэша Deezer запрещена");
    }
    let mut temp_name = path
        .file_name()
        .context("пустое имя файла кэша Deezer")?
        .to_os_string();
    temp_name.push(format!(".part-{}", uuid::Uuid::new_v4().simple()));
    let temporary = parent.join(temp_name);
    let write_res: Result<()> = (|| {
        use std::io::Write;
        let mut f = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temporary)
            .context("не удалось создать временный файл кэша Deezer")?;
        f.write_all(bytes).context("не удалось записать кэш Deezer")?;
        let _ = f.sync_all();
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&temporary);
        return Err(err);
    }
    if let Err(err) = crate::secrets::replace_file_atomic(&temporary, path) {
        let _ = fs::remove_file(&temporary);
        return Err(err).context("не удалось завершить кэш Deezer");
    }
    enforce_cache_quota(parent, path, MAX_DEEZER_CACHE_BYTES);
    Ok(())
}

fn enforce_cache_quota(dir: &Path, keep_path: &Path, max_bytes: u64) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(PathBuf, u64, std::time::SystemTime)> = Vec::new();
    let mut total: u64 = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_file() {
            continue;
        }
        let len = meta.len();
        total = total.saturating_add(len);
        let mtime = meta
            .modified()
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        files.push((path, len, mtime));
    }
    if total <= max_bytes {
        return;
    }
    // LRU/oldest-mtime eviction
    files.sort_by_key(|(_, _, mtime)| *mtime);
    for (path, len, _) in files {
        if total <= max_bytes {
            break;
        }
        if path == keep_path {
            continue;
        }
        if fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(len);
        }
    }
}

pub fn full_cache_source(path: &Path) -> Result<PlaybackSource> {
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("mp3");
    Ok(PlaybackSource {
        url: Url::from_file_path(path)
            .map_err(|_| anyhow::anyhow!("повреждённый путь кэша Deezer"))?,
        headers: BTreeMap::new(),
        mime_type: Some(
            if extension.eq_ignore_ascii_case("flac") {
                "audio/flac"
            } else {
                "audio/mpeg"
            }
            .to_string(),
        ),
        supports_range: true,
        expires_at_ms: None,
        capability: PlaybackCapability::Full,
        duration_ms: None,
        content_length: std::fs::metadata(path).ok().map(|m| m.len()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_path_traversal_track_ids() {
        assert!(is_valid_track_id("123456789"));
        assert!(is_valid_track_id("track_12-ab"));
        assert!(!is_valid_track_id(""));
        assert!(!is_valid_track_id("../secret"));
        assert!(!is_valid_track_id("..\\secret"));
        assert!(!is_valid_track_id("/etc/passwd"));
        assert!(!is_valid_track_id("a/b"));
        assert!(!is_valid_track_id("a.b"));
        assert!(!is_valid_track_id(&"1".repeat(65)));
        assert!(cache_track_path("../escape", "mp3").is_err());
        assert!(cache_track_path("/tmp/escape", "mp3").is_err());
        assert!(cache_track_path("123", "sqlite3").is_err());
        assert!(get_cached_track("../escape").is_none());
    }
}
