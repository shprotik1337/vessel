use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

use anyhow::{Context, Result};
use url::Url;

use crate::model::{PlaybackCapability, PlaybackSource, ProviderKind, TrackRef};

use super::download::{download_playback_source, track_file_extension};

/// Глобальный оверрайд папки кэша треков, задаётся из GUI-настроек.
static TRACK_CACHE_OVERRIDE: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();

fn track_cache_override() -> &'static Mutex<Option<PathBuf>> {
    TRACK_CACHE_OVERRIDE.get_or_init(|| Mutex::new(None))
}

/// Задать папку кэша треков вручную (None — вернуть папку по умолчанию).
pub fn set_track_cache_dir(dir: Option<PathBuf>) {
    *track_cache_override().lock().unwrap() = dir;
}

/// Единая папка кэша треков: {cache_dir}/track-cache или заданная пользователем.
pub fn track_cache_dir() -> PathBuf {
    if let Some(dir) = track_cache_override().lock().unwrap().as_ref() {
        return dir.clone();
    }
    #[cfg(feature = "desktop-client")]
    if let Some(dirs) = directories::ProjectDirs::from("dev", "vessel", "vessel") {
        return dirs.cache_dir().to_path_buf().join("track-cache");
    }
    std::env::temp_dir()
        .join("vessel")
        .join("cache")
        .join("track-cache")
}

/// Короткий префикс провайдера для имён файлов.
pub fn provider_prefix(kind: ProviderKind) -> &'static str {
    match kind {
        ProviderKind::SoundCloud => "sc",
        ProviderKind::YandexMusic => "ya",
        ProviderKind::Deezer => "dz",
        ProviderKind::Spotify => "sp",
        ProviderKind::YouTubeMusic => "yt",
        ProviderKind::VkMusic => "vk",
        ProviderKind::Local => "loc",
    }
}

pub fn provider_from_prefix(prefix: &str) -> Option<ProviderKind> {
    match prefix {
        "sc" => Some(ProviderKind::SoundCloud),
        "ya" => Some(ProviderKind::YandexMusic),
        "dz" => Some(ProviderKind::Deezer),
        "sp" => Some(ProviderKind::Spotify),
        "yt" => Some(ProviderKind::YouTubeMusic),
        "vk" => Some(ProviderKind::VkMusic),
        "loc" => Some(ProviderKind::Local),
        _ => None,
    }
}

#[derive(Clone, Debug)]
pub struct CachedFileEntry {
    pub provider: ProviderKind,
    pub id_part: String,
    pub path: PathBuf,
    pub size_bytes: u64,
}

/// Сканирует папку офлайн-кэша и возвращает валидные аудиофайлы.
pub fn list_cached_entries() -> Vec<CachedFileEntry> {
    let dir = track_cache_dir();
    let mut entries = Vec::new();
    let Ok(read_dir) = std::fs::read_dir(&dir) else {
        return entries;
    };
    for entry in read_dir.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(ext) = path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()) else {
            continue;
        };
        if !matches!(ext.as_str(), "mp3" | "m4a" | "mp4" | "aac" | "flac" | "ogg" | "wav" | "opus") {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.len() < 32 * 1024 {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let Some((prefix, id_part)) = stem.split_once('_') else {
            continue;
        };
        let Some(provider) = provider_from_prefix(prefix) else {
            continue;
        };
        if id_part.is_empty() {
            continue;
        }
        entries.push(CachedFileEntry {
            provider,
            id_part: id_part.to_string(),
            path,
            size_bytes: meta.len(),
        });
    }
    entries
}

/// Безопасное имя файла кэша для трека: {провайдер}_{id}.{ext}
pub fn cache_stem(track: &TrackRef) -> String {
    let id: String = track
        .id
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(64)
        .collect();
    if id.is_empty() {
        use sha2::{Digest, Sha256};
        let digest = Sha256::digest(track.id.trim().as_bytes());
        let prefix = hex::encode(&digest[..12]);
        return format!("{}_h{}", provider_prefix(track.provider), prefix);
    }
    format!("{}_{}", provider_prefix(track.provider), id)
}

/// Возвращает путь к закэшированному файлу трека, если он есть.
pub fn cached_track_path(track: &TrackRef) -> Option<PathBuf> {
    let dir = track_cache_dir();
    let stem = cache_stem(track);
    for ext in ["mp3", "m4a", "mp4", "aac", "flac", "ogg", "opus", "wav"] {
        let path = dir.join(format!("{stem}.{ext}"));
        if path.is_file() {
            if let Ok(meta) = std::fs::metadata(&path) {
                if meta.len() >= 32 * 1024 {
                    return Some(path);
                }
            }
        }
    }
    None
}

/// Есть ли трек в кэше.
pub fn is_cached(track: &TrackRef) -> bool {
    cached_track_path(track).is_some()
}

fn mime_by_ext(ext: &str) -> &'static str {
    match ext {
        "flac" => "audio/flac",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        "ogg" => "audio/ogg",
        "wav" => "audio/wav",
        _ => "audio/mpeg",
    }
}

/// Удаляет скачанный файл трека (битый/устаревший кэш). Возвращает true, если файл был.
pub fn delete_cached_track(track: &TrackRef) -> bool {
    let Some(path) = cached_track_path(track) else {
        return false;
    };
    std::fs::remove_file(&path).is_ok()
}

/// Источник воспроизведения из кэша (file://), если файл уже скачан и валиден.
pub fn cached_source(track: &TrackRef) -> Option<PlaybackSource> {
    let path = cached_track_path(track)?;
    if let Err(err) = validate_cached_file(track, &path) {
        crate::dlog!(
            "[cache] локальный файл «{}» не прошёл валидацию ({err}) — пропускаем кэш",
            track.title
        );
        return None;
    }
    let url = Url::from_file_path(&path).ok()?;
    let ext = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("mp3");
    Some(PlaybackSource {
        url,
        headers: BTreeMap::new(),
        mime_type: Some(mime_by_ext(ext).to_string()),
        supports_range: true,
        expires_at_ms: None,
        capability: track.capability.clone(),
        duration_ms: track.duration_ms,
        content_length: std::fs::metadata(&path).ok().map(|m| m.len()),
    })
}

/// Скачивает трек в кэш (если ещё нет) и возвращает путь к файлу.
pub async fn download_track_to_cache(track: &TrackRef, source: &PlaybackSource) -> Result<PathBuf> {
    let dir = track_cache_dir();
    std::fs::create_dir_all(&dir)
        .with_context(|| format!("не удалось создать кэш-папку {}", dir.display()))?;
    let ext = track_file_extension(source);
    let stem = cache_stem(track);
    let dest = dir.join(format!("{stem}.{ext}"));
    if dest.is_file() {
        if let Ok(meta) = std::fs::metadata(&dest) {
            if meta.len() >= 32 * 1024 {
                return Ok(dest);
            }
        }
    }
    if let Some(existing) = cached_track_path(track) {
        return Ok(existing);
    }
    let part_dest = dir.join(format!(
        "{stem}.{ext}.part-{}",
        uuid::Uuid::new_v4().simple()
    ));
    download_playback_source(source, &part_dest).await?;
    if let Err(e) = validate_cached_file(track, &part_dest) {
        let _ = std::fs::remove_file(&part_dest);
        return Err(e);
    }
    // Атомарное перемещение из .part-<uuid> в целевой файл
    if let Err(err) = crate::secrets::replace_file_atomic(&part_dest, &dest) {
        let _ = std::fs::remove_file(&part_dest);
        return Err(err)
            .with_context(|| format!("не удалось сохранить кэш-файл в {}", dest.display()));
    }
    Ok(dest)
}

/// Привязать закэшированный файл к другому треку (алиас, например sp_{id} -> yt_{id}).
/// Использует hard link (без дублирования места на диске), а при ошибке — копирование.
pub fn link_cache_alias(alias_track: &TrackRef, target_track: &TrackRef) -> bool {
    let Some(target_path) = cached_track_path(target_track) else {
        return false;
    };
    link_path_to_track(alias_track, &target_path)
}

/// Привязать файл на диске к идентификатору трека в кэше.
pub fn link_path_to_track(alias_track: &TrackRef, target_path: &Path) -> bool {
    let Some(ext) = target_path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    let dir = track_cache_dir();
    let alias_stem = cache_stem(alias_track);
    let alias_path = dir.join(format!("{alias_stem}.{ext}"));
    if alias_path.is_file() {
        return true;
    }
    if std::fs::hard_link(target_path, &alias_path).is_ok() {
        return true;
    }
    std::fs::copy(target_path, &alias_path).is_ok()
}

/// Скачивает трек в кэш и при необходимости связывает его с исходным треком (алиас).
pub async fn download_track_to_cache_with_alias(
    key_track: &TrackRef,
    original_track: Option<&TrackRef>,
    source: &PlaybackSource,
) -> Result<PathBuf> {
    let path = download_track_to_cache(key_track, source).await?;
    if let Some(orig) = original_track {
        if orig.provider != key_track.provider || orig.id != key_track.id {
            let _ = link_path_to_track(orig, &path);
        }
    }
    Ok(path)
}

pub(crate) fn is_truncated_duration(decoded_ms: u64, expected_ms: u64) -> bool {
    decoded_ms.saturating_add(30_000) < expected_ms
        && u128::from(decoded_ms) * 10 < u128::from(expected_ms) * 7
}

/// Валидация скачанного файла: размер не нулевой, а если известна длительность
/// трека — декодер не должен показывать сильно меньшую длительность
/// (файл обрезан). Битый файл удаляется, чтобы следующий download перескачал.
pub fn validate_cached_file(track: &TrackRef, path: &Path) -> Result<()> {
    let metadata =
        std::fs::metadata(path).with_context(|| format!("кэш-файл исчез: {}", path.display()))?;
    if metadata.len() == 0 {
        let _ = std::fs::remove_file(path);
        anyhow::bail!("кэш-файл пустой, удалён: {}", path.display());
    }
    if metadata.len() < 64 * 1024 {
        let _ = std::fs::remove_file(path);
        anyhow::bail!("кэш-файл слишком мал ({} байт), удалён", metadata.len());
    }
    let Some(expected_ms) = track.duration_ms else {
        return Ok(());
    };
    if let Some(decoded) = probe_duration_ms(path) {
        if is_truncated_duration(decoded, expected_ms) {
            let _ = std::fs::remove_file(path);
            anyhow::bail!(
                "кэш-файл обрезан (декодер {decoded}ms < метаданные {expected_ms}ms), удалён"
            );
        }
    }
    Ok(())
}

#[derive(Clone, Debug, Default)]
pub struct AudioFileMetadata {
    pub duration_ms: Option<u64>,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
}

/// Быстро извлекает длительность и основные теги аудиофайла (через symphonia).
#[cfg(feature = "desktop-client")]
pub fn probe_audio_metadata(path: &Path) -> AudioFileMetadata {
    use symphonia::core::{
        formats::{FormatOptions, TrackType, probe::Hint},
        io::MediaSourceStream,
        meta::{MetadataOptions, StandardTag},
    };
    let mut out = AudioFileMetadata::default();
    let Ok(file) = std::fs::File::open(path) else {
        return out;
    };
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|value| value.to_str()) {
        hint.with_extension(ext);
    }
    let Ok(mut format) = symphonia::default::get_probe().probe(
        &hint,
        stream,
        FormatOptions::default(),
        MetadataOptions::default(),
    ) else {
        return out;
    };

    if let Some(track) = format.default_track(TrackType::Audio) {
        if let (Some(duration), Some(time_base)) = (track.duration.as_ref(), track.time_base.as_ref()) {
            let numer = u128::from(time_base.numer.get());
            let denom = u128::from(time_base.denom.get());
            if denom > 0 {
                let ms = (u128::from(duration.get()) * numer * 1000) / denom;
                out.duration_ms = u64::try_from(ms).ok();
            }
        }
    }

    if let Some(rev) = format.metadata().current() {
        for tag in &rev.media.tags {
            let Some(std_tag) = &tag.std else {
                continue;
            };
            match std_tag {
                StandardTag::TrackTitle(v) if out.title.is_none() => {
                    let trimmed = v.trim();
                    if !trimmed.is_empty() {
                        out.title = Some(trimmed.to_string());
                    }
                }
                StandardTag::Artist(v) if out.artist.is_none() => {
                    let trimmed = v.trim();
                    if !trimmed.is_empty() {
                        out.artist = Some(trimmed.to_string());
                    }
                }
                StandardTag::AlbumArtist(v) if out.artist.is_none() => {
                    let trimmed = v.trim();
                    if !trimmed.is_empty() {
                        out.artist = Some(trimmed.to_string());
                    }
                }
                StandardTag::Album(v) if out.album.is_none() => {
                    let trimmed = v.trim();
                    if !trimmed.is_empty() {
                        out.album = Some(trimmed.to_string());
                    }
                }
                _ => {}
            }
        }
    }
    out
}

/// Быстро узнаёт длительность аудиофайла (проба формата, без полного декода).
fn probe_duration_ms(path: &Path) -> Option<u64> {
    probe_audio_metadata(path).duration_ms
}

/// Пустой источник для file-кэша без capability (для тестов/заглушек).
pub fn cache_file_source(path: &Path) -> Result<PlaybackSource> {
    let url = Url::from_file_path(path).map_err(|_| anyhow::anyhow!("повреждённый путь кэша"))?;
    let ext = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("mp3");
    Ok(PlaybackSource {
        url,
        headers: BTreeMap::new(),
        mime_type: Some(mime_by_ext(ext).to_string()),
        supports_range: true,
        expires_at_ms: None,
        capability: PlaybackCapability::Full,
        duration_ms: None,
        content_length: std::fs::metadata(path).ok().map(|m| m.len()),
    })
}

/// Папки временного playback-кэша (расшифрованные файлы Deezer/Spotify).
/// Это НЕ offline-кэш: файлы перескачиваются автоматически при
/// воспроизведении, живут недолго и обязаны чиститься.
const TEMP_PLAYBACK_CACHE_DIRS: &[&str] = &["deezer-cache", "spotify-cache"];

/// Очистка временных playback-кэшей при старте приложения.
///
/// Убирает:
/// * все файлы из временных каталогов Deezer/Spotify (legacy-файлы, орфаны,
///   обрезанные файлы прошлых сессий — надёжно отличить валидный offline
///   download от автоматического кэша невозможно, считаем их playback-кэшем);
/// * орфанные .part-файлы из offline-кэша;
/// * нулевые (битые) файлы offline-кэша — валидные сохранённые загрузки
///   остаются.
///
/// Возвращает количество удалённых файлов и число ошибок удаления
/// (Windows может держать файл открытым — проблема логируется).
#[cfg(not(feature = "desktop-client"))]
pub fn probe_audio_metadata(_path: &Path) -> AudioFileMetadata {
    AudioFileMetadata::default()
}

pub fn cleanup_playback_caches() -> (usize, usize) {
    let offline = track_cache_dir();
    let legacy_temp = std::env::temp_dir().join("vessel");
    #[allow(unused_mut)]
    let (mut removed, mut errors) = cleanup_caches_in(&legacy_temp, &offline);
    #[cfg(feature = "desktop-client")]
    if let Some(dirs) = directories::ProjectDirs::from("dev", "vessel", "vessel") {
        let cache_root = dirs.cache_dir();
        if cache_root != legacy_temp.as_path() {
            let (r2, e2) = cleanup_temp_playback_dirs_only(cache_root);
            removed += r2;
            errors += e2;
        }
    }
    (removed, errors)
}

fn cleanup_temp_playback_dirs_only(temp_base: &Path) -> (usize, usize) {
    let mut removed = 0usize;
    let mut errors = 0usize;
    if std::fs::symlink_metadata(temp_base).is_ok_and(|m| m.file_type().is_symlink()) {
        return (0, 0);
    }
    for dir_name in TEMP_PLAYBACK_CACHE_DIRS {
        let dir = temp_base.join(dir_name);
        let Ok(dir_meta) = std::fs::symlink_metadata(&dir) else {
            continue;
        };
        if dir_meta.file_type().is_symlink() || !dir_meta.is_dir() {
            continue;
        }
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let Ok(meta) = std::fs::symlink_metadata(&path) else {
                    continue;
                };
                if meta.file_type().is_symlink() {
                    continue;
                }
                if meta.is_file() {
                    match std::fs::remove_file(&path) {
                        Ok(()) => removed += 1,
                        Err(error) => {
                            crate::dlog!(
                                "[cache] не удалось удалить временный файл {}: {error}",
                                path.display()
                            );
                            errors += 1;
                        }
                    }
                } else if meta.is_dir() {
                    match std::fs::remove_dir_all(&path) {
                        Ok(()) => {}
                        Err(_) => errors += 1,
                    }
                }
            }
        }
        // пустой каталог больше не нужен
        let _ = std::fs::remove_dir(&dir);
    }
    (removed, errors)
}

/// Внутренняя реализация очистки с инъекцией путей (для тестов).
fn cleanup_caches_in(temp_base: &Path, offline_dir: &Path) -> (usize, usize) {
    let (mut removed, mut errors) = cleanup_temp_playback_dirs_only(temp_base);

    // Offline-кэш: орфанные .part / .part-<uuid> и нулевые файлы — битое, остальное валидно
    if !std::fs::symlink_metadata(offline_dir).is_ok_and(|m| m.file_type().is_symlink())
        && let Ok(entries) = std::fs::read_dir(offline_dir)
    {
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() || !meta.is_file() {
                continue;
            }
            let file_name = path
                .file_name()
                .and_then(|v| v.to_str())
                .map(str::to_ascii_lowercase)
                .unwrap_or_default();
            let is_part = file_name.ends_with(".part") || file_name.contains(".part-");
            let is_empty = meta.len() == 0;
            if is_part || is_empty {
                match std::fs::remove_file(&path) {
                    Ok(()) => removed += 1,
                    Err(error) => {
                        crate::dlog!(
                            "[cache] не удалось удалить битый offline-файл {}: {error}",
                            path.display()
                        );
                        errors += 1;
                    }
                }
            }
        }
    }

    (removed, errors)
}

#[cfg(test)]
mod cleanup_tests {
    use super::*;

    #[test]
    fn temp_playback_cache_cleared_offline_persists() {
        let temp = tempfile::tempdir().unwrap();
        let offline = tempfile::tempdir().unwrap();
        let temp = temp.path();
        let offline = offline.path();

        // Legacy/битые файлы временного playback-кэша
        let dz = temp.join("deezer-cache");
        let sp = temp.join("spotify-cache");
        std::fs::create_dir_all(&dz).unwrap();
        std::fs::create_dir_all(&sp).unwrap();
        std::fs::write(dz.join("12345.mp3"), b"legacy").unwrap();
        std::fs::write(dz.join("67890.mp3.part"), b"orphan").unwrap();
        std::fs::write(sp.join("abc.m4a"), b"legacy2").unwrap();

        // Offline-кэш: валидный файл + .part + пустой
        let valid = offline.join("dz_12345.mp3");
        std::fs::write(&valid, b"real audio bytes here").unwrap();
        std::fs::write(offline.join("dz_67890.mp3.part"), b"partial").unwrap();
        std::fs::write(offline.join("sp_1.m4a"), b"").unwrap();

        let (removed, _errors) = cleanup_caches_in(temp, offline);
        assert!(removed >= 4, "removed={removed}");

        // Временный кэш полностью очищен (каталоги удалены)
        assert!(!dz.exists());
        assert!(!sp.exists());
        // Валидный offline-файл пережил очистку
        assert!(valid.is_file());
        // Битые offline-файлы удалены
        assert!(!offline.join("dz_67890.mp3.part").exists());
        assert!(!offline.join("sp_1.m4a").exists());
    }

    #[test]
    fn missing_dirs_are_not_errors() {
        let temp = tempfile::tempdir().unwrap();
        let offline = tempfile::tempdir().unwrap();
        let (removed, errors) = cleanup_caches_in(temp.path(), offline.path());
        assert_eq!((removed, errors), (0, 0));
    }

    #[test]
    fn corrupt_small_cached_file_is_skipped_and_cleaned() {
        let temp = tempfile::tempdir().unwrap();
        set_track_cache_dir(Some(temp.path().to_path_buf()));

        let track = TrackRef {
            provider: ProviderKind::Spotify,
            id: "corrupt_test_track".to_string(),
            title: "Corrupt Test".to_string(),
            artists: vec!["Artist".to_string()],
            duration_ms: Some(180_000),
            artwork_url: None,
            web_url: url::Url::parse("https://open.spotify.com/track/corrupt").unwrap(),
            capability: PlaybackCapability::Full,
            genres: Vec::new(),
            explicit: false,
            drm: false,
            isrc: None,
            origin: crate::model::TrackOrigin::Original,
            album_url: None,
            album_title: None,
        };

        let file_path = temp.path().join("sp_corrupttesttrack.mp3");
        // Записываем битый файл размером 35 КБ (больше 32 КБ, но меньше 64 КБ)
        std::fs::write(&file_path, vec![0u8; 35 * 1024]).unwrap();
        assert!(file_path.is_file());

        // cached_source должен отклонить его и вернуть None (не пропустит битый кэш в аудиодвижок)
        let source = cached_source(&track);
        assert!(source.is_none());

        // Битый файл должен быть удалён
        assert!(!file_path.exists());

        set_track_cache_dir(None);
    }

    #[test]
    fn cache_stem_avoids_collision_for_non_ascii_ids() {
        let make = |id: &str| TrackRef {
            provider: ProviderKind::YandexMusic,
            id: id.to_string(),
            title: "T".to_string(),
            artists: vec!["A".to_string()],
            duration_ms: None,
            artwork_url: None,
            web_url: url::Url::parse("https://music.yandex.ru/track/1").unwrap(),
            capability: PlaybackCapability::Full,
            genres: Vec::new(),
            explicit: false,
            drm: false,
            isrc: None,
            origin: crate::model::TrackOrigin::Original,
            album_url: None,
            album_title: None,
        };
        let s1 = cache_stem(&make("привет"));
        let s2 = cache_stem(&make("мир"));
        assert_ne!(s1, "ya_");
        assert_ne!(s2, "ya_");
        assert_ne!(s1, s2);
        assert!(s1.starts_with("ya_h"));
        assert!(s1.is_ascii());
    }

    #[test]
    fn h11_is_truncated_duration_never_overflows() {
        assert!(!is_truncated_duration(u64::MAX, u64::MAX));
        assert!(!is_truncated_duration(u64::MAX - 1, u64::MAX));
        assert!(is_truncated_duration(10_000, 180_000));
        assert!(!is_truncated_duration(170_000, 180_000));
    }
}
