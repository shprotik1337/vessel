use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::SystemTime,
};

use anyhow::{Context, Result};
use url::Url;

use crate::model::{PlaybackCapability, PlaybackSource, ProviderKind, TrackRef};

use super::download::{download_playback_source, track_file_extension};

/// Единый минимальный размер валидного закэшированного аудиофайла (64 КБ).
pub const MIN_VALID_CACHE_BYTES: u64 = 64 * 1024;
/// Потолок дисковой квоты локального offline-кэша треков (2 ГБ, LRU-вытеснение по mtime).
pub const MAX_TRACK_CACHE_BYTES: u64 = 2 * 1024 * 1024 * 1024;

type InFlightDownloadResult = Option<std::result::Result<PathBuf, String>>;

static IN_FLIGHT_CACHE_DOWNLOADS: OnceLock<
    Mutex<HashMap<String, tokio::sync::watch::Receiver<InFlightDownloadResult>>>,
> = OnceLock::new();

fn in_flight_cache_downloads()
-> &'static Mutex<HashMap<String, tokio::sync::watch::Receiver<InFlightDownloadResult>>> {
    IN_FLIGHT_CACHE_DOWNLOADS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Множество активных (читаемых плеером) путей кэша, защищённых от LRU-вытеснения.
static PINNED_CACHE_PATHS: OnceLock<Mutex<HashMap<PathBuf, usize>>> = OnceLock::new();

fn pinned_cache_paths() -> &'static Mutex<HashMap<PathBuf, usize>> {
    PINNED_CACHE_PATHS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub struct CachedPathPinGuard(PathBuf);

impl Drop for CachedPathPinGuard {
    fn drop(&mut self) {
        let mut guard = pinned_cache_paths()
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if let Some(cnt) = guard.get_mut(&self.0) {
            if *cnt <= 1 {
                guard.remove(&self.0);
            } else {
                *cnt -= 1;
            }
        }
    }
}

fn canonical_pin_key(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

pub fn pin_cached_path(path: &Path) -> CachedPathPinGuard {
    let owned = canonical_pin_key(path);
    let mut guard = pinned_cache_paths()
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    *guard.entry(owned.clone()).or_insert(0) += 1;
    CachedPathPinGuard(owned)
}

pub fn pin_if_in_track_cache(path: &Path) -> Option<CachedPathPinGuard> {
    let cache_dir = canonical_pin_key(&track_cache_dir());
    let canon_path = canonical_pin_key(path);
    if canon_path.starts_with(&cache_dir) {
        Some(pin_cached_path(&canon_path))
    } else {
        None
    }
}

fn is_cached_path_pinned(path: &Path) -> bool {
    let key = canonical_pin_key(path);
    pinned_cache_paths()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .contains_key(&key)
}

const MIN_SHORT_TRACK_CACHE_BYTES: u64 = 1024;

fn min_valid_cache_bytes_for(track: &TrackRef) -> u64 {
    match track.duration_ms {
        // Короткие скиты/интро (< 10 сек) могут весить меньше 64 КБ — не удаляем их.
        Some(ms) if ms > 0 && ms < 10_000 => MIN_SHORT_TRACK_CACHE_BYTES,
        _ => MIN_VALID_CACHE_BYTES,
    }
}

fn is_regular_non_symlink_file(path: &Path) -> Option<std::fs::Metadata> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if meta.file_type().is_file() && !meta.file_type().is_symlink() {
        Some(meta)
    } else {
        None
    }
}

/// Глобальный оверрайд папки кэша треков, задаётся из GUI-настроек.
static TRACK_CACHE_OVERRIDE: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();

fn track_cache_override() -> &'static Mutex<Option<PathBuf>> {
    TRACK_CACHE_OVERRIDE.get_or_init(|| Mutex::new(None))
}

/// Задать папку кэша треков вручную (None — вернуть папку по умолчанию).
pub fn set_track_cache_dir(dir: Option<PathBuf>) {
    *track_cache_override().lock().unwrap_or_else(|p| p.into_inner()) = dir;
}

/// Единая папка кэша треков: {cache_dir}/track-cache или заданная пользователем.
pub fn track_cache_dir() -> PathBuf {
    if let Some(dir) = track_cache_override()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .as_ref()
    {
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
    kind.descriptor().cache_prefix
}

pub fn provider_from_prefix(prefix: &str) -> Option<ProviderKind> {
    ProviderKind::from_cache_prefix(prefix)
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
        let Some(meta) = is_regular_non_symlink_file(&path) else {
            continue;
        };
        let Some(ext) = path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()) else {
            continue;
        };
        if !matches!(
            ext.as_str(),
            "mp3" | "m4a" | "mp4" | "aac" | "flac" | "ogg" | "wav" | "opus" | "webm"
        ) {
            continue;
        }
        if meta.len() < MIN_SHORT_TRACK_CACHE_BYTES {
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

/// Безопасное имя файла кэша для трека: `{провайдер}_{id}.{ext}`.
/// Сохраняет `-` и `_`, чтобы избежать коллизий у VK (`-123_456` vs `123_456`) и YouTube ID.
pub fn cache_stem(track: &TrackRef) -> String {
    let raw = track.id.trim();
    let id: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(64)
        .collect();
    if id.is_empty() {
        use sha2::{Digest, Sha256};
        let digest = Sha256::digest(raw.as_bytes());
        let prefix = hex::encode(&digest[..12]);
        return format!("{}_h{}", provider_prefix(track.provider), prefix);
    }
    if id.len() != raw.len() {
        use sha2::{Digest, Sha256};
        let digest = Sha256::digest(raw.as_bytes());
        let suffix = hex::encode(&digest[..4]);
        let head: String = id.chars().take(55).collect();
        return format!("{}_{}_{}", provider_prefix(track.provider), head, suffix);
    }
    format!("{}_{}", provider_prefix(track.provider), id)
}

fn legacy_cache_stem(track: &TrackRef) -> Option<String> {
    if matches!(
        track.provider,
        ProviderKind::VkMusic | ProviderKind::YouTubeMusic
    ) {
        return None;
    }
    let legacy_id: String = track
        .id
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(64)
        .collect();
    if legacy_id.is_empty() {
        return None;
    }
    let legacy = format!("{}_{}", provider_prefix(track.provider), legacy_id);
    if legacy == cache_stem(track) {
        None
    } else {
        Some(legacy)
    }
}

/// Возвращает путь к закэшированному файлу трека, если он есть.
/// Строго read-only: не удаляет файлы на диске и не следует по символическим ссылкам.
pub fn cached_track_path(track: &TrackRef) -> Option<PathBuf> {
    let dir = track_cache_dir();
    const EXTS: &[&str] = &["mp3", "m4a", "mp4", "aac", "flac", "ogg", "opus", "wav", "webm"];
    let min_bytes = min_valid_cache_bytes_for(track);
    let primary = cache_stem(track);
    for ext in EXTS {
        let path = dir.join(format!("{primary}.{ext}"));
        if let Some(meta) = is_regular_non_symlink_file(&path) {
            if meta.len() >= min_bytes {
                return Some(path);
            }
        }
    }
    if let Some(legacy) = legacy_cache_stem(track) {
        for ext in EXTS {
            let path = dir.join(format!("{legacy}.{ext}"));
            if let Some(meta) = is_regular_non_symlink_file(&path) {
                if meta.len() >= min_bytes {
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
        "m4a" | "mp4" => "audio/mp4",
        "aac" => "audio/aac",
        "ogg" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "webm" => "audio/webm",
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
/// Строго read-only: при сбое валидации не удаляет файл с диска.
pub fn cached_source(track: &TrackRef) -> Option<PlaybackSource> {
    let path = cached_track_path(track)?;
    if let Err(err) = validate_cached_file_opts(track, &path, false) {
        crate::dlog!(
            "[cache] локальный файл «{}» не прошёл валидацию ({err}) — пропускаем кэш",
            track.title
        );
        return None;
    }
    // Обновляем mtime при чтении из кэша, чтобы `enforce_track_cache_quota_in` работал как настоящий LRU.
    if let Ok(f) = std::fs::OpenOptions::new().write(true).open(&path) {
        let _ = f.set_modified(SystemTime::now());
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

/// Асинхронная проверка локального кэша (выносит `std::fs` и `symphonia`-пробу в `spawn_blocking`).
pub async fn cached_source_async(track: TrackRef) -> Option<PlaybackSource> {
    tokio::task::spawn_blocking(move || cached_source(&track))
        .await
        .ok()
        .flatten()
}

/// Поддерживает дисковую квоту offline-кэша треков (LRU-вытеснение самых старых файлов по mtime).
pub fn enforce_track_cache_quota(max_bytes: u64) {
    let dir = track_cache_dir();
    enforce_track_cache_quota_in(&dir, max_bytes);
}

fn hardlink_dedup_key(meta: &std::fs::Metadata) -> (u64, u64, u64) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        (meta.dev(), meta.ino(), meta.len())
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        (meta.creation_time(), meta.last_write_time(), meta.file_size())
    }
    #[cfg(not(any(unix, windows)))]
    {
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        (0, mtime, meta.len())
    }
}

pub(crate) fn enforce_track_cache_quota_in(dir: &Path, max_bytes: u64) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(SystemTime, u64, (u64, u64, u64), PathBuf)> = Vec::new();
    let mut link_counts: HashMap<(u64, u64, u64), usize> = HashMap::new();
    let mut total_bytes: u64 = 0;
    for entry in rd.flatten() {
        let path = entry.path();
        // Не трогаем свежие активные временные файлы скачивания (`.part-*`, `.download-*`),
        // но подчищаем «осиротевшие» временные файлы старше 1 часа (например, после аварийного закрытия).
        if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|name| name.contains(".part-") || name.contains(".download-"))
        {
            if let Some(meta) = is_regular_non_symlink_file(&path)
                && meta
                    .modified()
                    .ok()
                    .and_then(|m| SystemTime::now().duration_since(m).ok())
                    .is_some_and(|age| age > std::time::Duration::from_secs(3600))
            {
                let _ = std::fs::remove_file(&path);
            }
            continue;
        }
        // Не следуем по символическим ссылкам.
        let Some(meta) = is_regular_non_symlink_file(&path) else {
            continue;
        };
        let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        let len = meta.len();
        let key = hardlink_dedup_key(&meta);
        let cnt = link_counts.entry(key).or_insert(0);
        if *cnt == 0 {
            total_bytes = total_bytes.saturating_add(len);
        }
        *cnt += 1;
        files.push((mtime, len, key, path));
    }
    if total_bytes <= max_bytes {
        return;
    }
    files.sort_by_key(|(mtime, _, _, _)| *mtime);
    for (_, len, key, path) in files {
        if total_bytes <= max_bytes {
            break;
        }
        if is_cached_path_pinned(&path) {
            continue;
        }
        if std::fs::remove_file(&path).is_ok() {
            if let Some(cnt) = link_counts.get_mut(&key) {
                *cnt = cnt.saturating_sub(1);
                if *cnt == 0 {
                    total_bytes = total_bytes.saturating_sub(len);
                }
            }
        }
    }
}

/// Скачивает трек в кэш (если ещё нет) с in-flight дедупликацией и LRU-квотой 2 ГБ.
pub async fn download_track_to_cache(track: &TrackRef, source: &PlaybackSource) -> Result<PathBuf> {
    let dir = track_cache_dir();
    tokio::fs::create_dir_all(&dir)
        .await
        .with_context(|| format!("не удалось создать кэш-папку {}", dir.display()))?;
    let ext = track_file_extension(source);
    let stem = cache_stem(track);
    let dest = dir.join(format!("{stem}.{ext}"));
    let min_bytes = min_valid_cache_bytes_for(track);
    if let Some(existing) = {
        let track_c = track.clone();
        let dest_c = dest.clone();
        tokio::task::spawn_blocking(move || {
            let candidate = if is_regular_non_symlink_file(&dest_c)
                .map(|m| m.len() >= min_bytes)
                .unwrap_or(false)
            {
                Some(dest_c)
            } else {
                cached_track_path(&track_c)
            };
            if let Some(path) = candidate {
                // В точке записи кэша проверяем валидность: если файл обрезан/повреждён, удаляем и перекачиваем.
                if validate_cached_file_opts(&track_c, &path, true).is_ok() {
                    return Some(path);
                }
            }
            None
        })
        .await
        .ok()
        .flatten()
    } {
        return Ok(existing);
    }

    // In-flight single-flight дедупликация с передачей результата/ошибки от Leader к Waiter:
    // исключает livelock и лавину повторных провальных скачиваний при отказе лидера.
    let key = stem.clone();
    let waiter = {
        let mut map = in_flight_cache_downloads()
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if let Some(existing_rx) = map.get(&key) {
            Ok(existing_rx.clone())
        } else {
            let (tx, rx) = tokio::sync::watch::channel::<InFlightDownloadResult>(None);
            map.insert(key.clone(), rx);
            Err(tx)
        }
    };
    let done_tx = match waiter {
        Ok(mut rx) => {
            let wait_res = tokio::time::timeout(
                std::time::Duration::from_secs(60),
                rx.wait_for(|res| res.is_some()),
            )
            .await
            .map_err(|_| anyhow::anyhow!("таймаут ожидания параллельной загрузки кэша"))?
            .map_err(|_| anyhow::anyhow!("параллельная загрузка кэша отменена"))?;
            return match wait_res.as_ref() {
                Some(Ok(path)) => Ok(path.clone()),
                Some(Err(err)) => Err(anyhow::anyhow!("{err}")),
                None => Err(anyhow::anyhow!("параллельная загрузка кэша завершилась без результата")),
            };
        }
        Err(tx) => tx,
    };

    struct InFlightGuard {
        key: String,
        done_tx: Option<tokio::sync::watch::Sender<InFlightDownloadResult>>,
        completed: bool,
    }
    impl InFlightGuard {
        fn finish(&mut self, outcome: std::result::Result<PathBuf, String>) {
            self.completed = true;
            if let Some(tx) = self.done_tx.take() {
                let _ = tx.send(Some(outcome));
            }
        }
    }
    impl Drop for InFlightGuard {
        fn drop(&mut self) {
            let mut map = in_flight_cache_downloads()
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            map.remove(&self.key);
            if !self.completed {
                if let Some(tx) = self.done_tx.take() {
                    let _ = tx.send(Some(Err("загрузка кэша отменена".to_string())));
                }
            }
        }
    }
    let mut in_flight = InFlightGuard {
        key,
        done_tx: Some(done_tx),
        completed: false,
    };

    let part_dest = dir.join(format!(
        "{stem}.{ext}.part-{}",
        uuid::Uuid::new_v4().simple()
    ));
    if let Err(err) = download_playback_source(source, &part_dest).await {
        in_flight.finish(Err(err.to_string()));
        return Err(err);
    }

    let track_val = track.clone();
    let part_val = part_dest.clone();
    let dest_val = dest.clone();
    let commit_res = tokio::task::spawn_blocking(move || -> Result<()> {
        if let Err(e) = validate_cached_file(&track_val, &part_val) {
            let _ = std::fs::remove_file(&part_val);
            return Err(e);
        }
        if let Err(err) = crate::fs_util::replace_file_atomic(&part_val, &dest_val) {
            let _ = std::fs::remove_file(&part_val);
            return Err(err)
                .with_context(|| format!("не удалось сохранить кэш-файл в {}", dest_val.display()));
        }
        enforce_track_cache_quota(MAX_TRACK_CACHE_BYTES);
        Ok(())
    })
    .await
    .context("ошибка фоновой проверки кэша трека")
    .and_then(|inner| inner);

    if let Err(err) = commit_res {
        in_flight.finish(Err(err.to_string()));
        return Err(err);
    }

    in_flight.finish(Ok(dest.clone()));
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
            let orig_c = orig.clone();
            let path_c = path.clone();
            let _ = tokio::task::spawn_blocking(move || link_path_to_track(&orig_c, &path_c)).await;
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
    validate_cached_file_opts(track, path, true)
}

fn validate_cached_file_opts(track: &TrackRef, path: &Path, delete_on_error: bool) -> Result<()> {
    let metadata =
        std::fs::metadata(path).with_context(|| format!("кэш-файл исчез: {}", path.display()))?;
    if metadata.len() == 0 {
        if delete_on_error {
            let _ = std::fs::remove_file(path);
        }
        anyhow::bail!("кэш-файл пустой: {}", path.display());
    }
    let min_bytes = min_valid_cache_bytes_for(track);
    if metadata.len() < min_bytes {
        if delete_on_error {
            let _ = std::fs::remove_file(path);
        }
        anyhow::bail!("кэш-файл слишком мал ({} байт)", metadata.len());
    }
    let Some(expected_ms) = track.duration_ms else {
        return Ok(());
    };
    if let Some(decoded) = probe_duration_ms(path) {
        if is_truncated_duration(decoded, expected_ms) {
            if delete_on_error {
                let _ = std::fs::remove_file(path);
            }
            anyhow::bail!(
                "кэш-файл обрезан (декодер {decoded}ms < метаданные {expected_ms}ms)"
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
            let is_stale_download = file_name.contains(".download-")
                && meta
                    .modified()
                    .ok()
                    .and_then(|m| SystemTime::now().duration_since(m).ok())
                    .is_some_and(|age| age > std::time::Duration::from_secs(3600));
            let is_empty = meta.len() == 0;
            if is_part || is_stale_download || is_empty {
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
            artist_ids: Vec::new(),
            play_count: None,
        };

        let file_path = temp.path().join("sp_corrupttesttrack.mp3");
        // Записываем битый файл размером 35 КБ (больше 32 КБ, но меньше 64 КБ)
        std::fs::write(&file_path, vec![0u8; 35 * 1024]).unwrap();
        assert!(file_path.is_file());

        // cached_source должен отклонить битый 35 КБ файл для 3-минутного трека,
        // при этом read-only lookup (cached_track_path / is_cached / cached_source) НЕ удаляет файлы на диске.
        let source = cached_source(&track);
        assert!(source.is_none());
        assert!(file_path.exists(), "read-only cache lookup must not delete files on disk");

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
            artist_ids: Vec::new(),
            play_count: None,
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

    #[tokio::test]
    async fn c1_in_flight_watch_wakes_immediately_without_missed_wakeup() {
        let key = format!("c1_watch_test_{}", uuid::Uuid::new_v4().simple());
        let (tx, rx) = tokio::sync::watch::channel::<InFlightDownloadResult>(None);
        {
            let mut map = in_flight_cache_downloads()
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            map.insert(key.clone(), rx);
        }

        let mut waiter_rx = {
            let map = in_flight_cache_downloads()
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            map.get(&key).cloned().expect("entry must exist")
        };

        // Завершаем загрузчик ДО того, как waiter вызовет wait_for — missed-wakeup невозможен.
        {
            let mut map = in_flight_cache_downloads()
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            map.remove(&key);
            let _ = tx.send(Some(Ok(PathBuf::from("dummy.m4a"))));
            drop(tx);
        }

        let wake = tokio::time::timeout(
            std::time::Duration::from_millis(200),
            waiter_rx.wait_for(|res| res.is_some()),
        )
        .await;
        assert!(wake.is_ok(), "waiter must wake immediately even after early completion");
        assert!(
            !in_flight_cache_downloads()
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .contains_key(&key)
        );
    }

    #[test]
    fn c3_enforce_track_cache_quota_skips_active_part_and_download_files() {
        let dir = tempfile::tempdir().unwrap();
        let part_file = dir.path().join("yt_123.m4a.part-abcdef");
        let download_file = dir.path().join("yt_456.mp3.download-123456");
        let old_cached = dir.path().join("yt_old.m4a");
        std::fs::write(&part_file, vec![1u8; 4096]).unwrap();
        std::fs::write(&download_file, vec![2u8; 4096]).unwrap();
        std::fs::write(&old_cached, vec![3u8; 4096]).unwrap();

        // Квота 1024 байт: завершённый кэш вытесняется, а активные `.part-`/`.download-` файлы обязаны выжить.
        enforce_track_cache_quota_in(dir.path(), 1024);
        assert!(part_file.exists(), "active .part- file must not be evicted");
        assert!(
            download_file.exists(),
            "active .download- file must not be evicted"
        );
        assert!(!old_cached.exists(), "completed old cache file should be evicted");
    }

    #[test]
    fn d2_pinned_cache_file_survives_quota_and_short_track_threshold_is_adaptive() {
        let dir = tempfile::tempdir().unwrap();
        let pinned = dir.path().join("yt_pinned.m4a");
        let victim = dir.path().join("yt_victim.m4a");
        std::fs::write(&pinned, vec![1u8; 4096]).unwrap();
        std::fs::write(&victim, vec![2u8; 4096]).unwrap();

        let _pin = pin_cached_path(&pinned);
        enforce_track_cache_quota_in(dir.path(), 1024);
        assert!(pinned.exists(), "pinned active reader file must survive quota eviction");
        assert!(!victim.exists(), "unpinned file above quota should be evicted");

        // Короткий трек (< 10 с) может весить < 64 KiB и не должен считаться битым.
        let short_track = TrackRef {
            provider: ProviderKind::YouTubeMusic,
            id: "short_id".to_string(),
            title: "Jingle".to_string(),
            artists: vec!["Artist".to_string()],
            duration_ms: Some(3_000),
            artwork_url: None,
            web_url: url::Url::parse("https://music.youtube.com/watch?v=short_id").unwrap(),
            capability: PlaybackCapability::Full,
            genres: Vec::new(),
            explicit: false,
            drm: false,
            isrc: None,
            origin: crate::model::TrackOrigin::Original,
            album_url: None,
            album_title: None,
            artist_ids: Vec::new(),
            play_count: None,
        };
        assert_eq!(min_valid_cache_bytes_for(&short_track), 1024);
    }

    #[tokio::test]
    async fn d2_in_flight_propagates_leader_error_to_waiter() {
        let key = format!("d2_err_prop_{}", uuid::Uuid::new_v4().simple());
        let (tx, rx) = tokio::sync::watch::channel::<InFlightDownloadResult>(None);
        {
            let mut map = in_flight_cache_downloads()
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            map.insert(key.clone(), rx);
        }
        let mut waiter_rx = {
            let map = in_flight_cache_downloads()
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            map.get(&key).cloned().expect("entry must exist")
        };

        let _ = tx.send(Some(Err("upstream HTTP 403".to_string())));
        {
            let mut map = in_flight_cache_downloads()
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            map.remove(&key);
        }

        let got = waiter_rx
            .wait_for(|res| res.is_some())
            .await
            .expect("waiter must receive leader result");
        assert_eq!(
            got.as_ref().and_then(|r| r.as_ref().err()).map(String::as_str),
            Some("upstream HTTP 403")
        );
    }
}
