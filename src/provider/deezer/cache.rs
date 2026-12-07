use std::{
    collections::BTreeMap,
    fs,
    path::{Component, Path, PathBuf},
};

use anyhow::{Context, Result, bail};
use url::Url;

use crate::model::{PlaybackCapability, PlaybackSource};

/// Проверяет, что `track_id` безопасен для формирования имени файла (защита от path traversal).
pub fn is_valid_track_id(track_id: &str) -> bool {
    !track_id.is_empty()
        && track_id.len() <= 64
        && track_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub fn deezer_cache_dir() -> PathBuf {
    std::env::temp_dir().join("vessel").join("deezer-cache")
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
    if cached_mp3
        .metadata()
        .is_ok_and(|metadata| metadata.is_file() && metadata.len() > 0)
    {
        return Some(cached_mp3);
    }
    if cached_flac
        .metadata()
        .is_ok_and(|metadata| metadata.is_file() && metadata.len() > 0)
    {
        return Some(cached_flac);
    }
    None
}

pub fn write_cache(path: &Path, bytes: &[u8]) -> Result<()> {
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        bail!("недопустимый путь кэша Deezer");
    }
    let parent = path.parent().context("повреждённый путь кэша Deezer")?;
    fs::create_dir_all(parent).context("не удалось создать кэш Deezer")?;
    let temporary = path.with_extension("part");
    fs::write(&temporary, bytes).context("не удалось записать кэш Deezer")?;
    if path.exists() {
        fs::remove_file(path).context("не удалось обновить кэш Deezer")?;
    }
    fs::rename(temporary, path).context("не удалось завершить кэш Deezer")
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
