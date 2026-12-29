use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use tauri::{AppHandle, Emitter};
use vessel_core::model::{ProviderKind, TrackRef};

use super::common::{lock, CoreState};
use crate::GuiCore;

pub(crate) fn resolve_download_dir(core: &GuiCore) -> String {
    if let Some(dir) = core
        .config
        .download_dir
        .as_deref()
        .map(str::trim)
        .filter(|dir| !dir.is_empty())
    {
        return dir.to_string();
    }
    vessel_core::media::download::downloads_dir()
        .map(|p| p.display().to_string())
        .unwrap_or_default()
}

#[tauri::command]
pub async fn get_download_dir(core: CoreState<'_>) -> Result<String, String> {
    let core = lock(&core);
    Ok(resolve_download_dir(&core))
}

#[tauri::command]
pub async fn set_download_dir(core: CoreState<'_>, path: Option<String>) -> Result<(), String> {
    let current_dir = {
        let core = lock(&core);
        resolve_download_dir(&core)
    };
    let validated = match path.map(|p| p.trim().to_string()).filter(|p| !p.is_empty()) {
        Some(raw) => {
            // Если пользователь нажал «Сохранить» без изменения текущей папки — no-op.
            if !current_dir.is_empty() && raw.eq_ignore_ascii_case(current_dir.trim()) {
                return Ok(());
            }
            let approved = super::common::verify_approved_picked_folder(&raw)?;
            let safe = super::common::validate_safe_storage_dir(&approved.to_string_lossy())?;
            Some(safe.display().to_string())
        }
        None => None,
    };
    let mut core = lock(&core);
    core.config.download_dir = validated;
    core.app.config_dirty = true;
    Ok(())
}

pub(crate) fn resolve_track_cache_dir(core: &GuiCore) -> String {
    core.config
        .track_cache_dir
        .as_deref()
        .map(str::trim)
        .filter(|dir| !dir.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            vessel_core::media::cache::track_cache_dir()
                .display()
                .to_string()
        })
}

#[tauri::command]
pub async fn get_cache_dir(core: CoreState<'_>) -> Result<String, String> {
    let core = lock(&core);
    Ok(resolve_track_cache_dir(&core))
}

#[tauri::command]
pub async fn set_cache_dir(core: CoreState<'_>, path: Option<String>) -> Result<(), String> {
    let current_dir = {
        let core = lock(&core);
        resolve_track_cache_dir(&core)
    };
    let value = match path.map(|p| p.trim().to_string()).filter(|p| !p.is_empty()) {
        Some(raw) => {
            if !current_dir.is_empty() && raw.eq_ignore_ascii_case(current_dir.trim()) {
                return Ok(());
            }
            let approved = super::common::verify_approved_picked_folder(&raw)?;
            let safe = super::common::validate_safe_storage_dir(&approved.to_string_lossy())?;
            Some(safe.display().to_string())
        }
        None => None,
    };
    let mut core = lock(&core);
    core.config.track_cache_dir = value.clone();
    vessel_core::media::cache::set_track_cache_dir(value.map(PathBuf::from));
    core.app.config_dirty = true;
    Ok(())
}

pub use vessel_core::ipc::{CacheProgressPayload, DownloadBatchResult, StorageStats};

const MAX_DIR_RECURSION_DEPTH: usize = 16;

/// HTTP-кэш webview, где лежат обложки: WebView2 в Windows, WebKitGTK в Linux.
fn webview_cache_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let base = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
        Some(base.join("space.vessel.app").join("EBWebView").join("Default").join("Cache"))
    }
    #[cfg(not(windows))]
    {
        // WebKitGTK в Tauri держит HTTP-кэш в каталоге данных приложения, а не в XDG_CACHE_HOME.
        let base = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|dir| dir.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))?;
        Some(base.join("space.vessel.app").join("WebKitCache"))
    }
}

fn dir_recursive_size(path: &Path) -> u64 {
    dir_recursive_size_inner(path, 0)
}

fn dir_recursive_size_inner(path: &Path, depth: usize) -> u64 {
    if depth >= MAX_DIR_RECURSION_DEPTH {
        return 0;
    }
    let mut total = 0u64;
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&p) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_file() {
                total = total.saturating_add(meta.len());
            } else if meta.is_dir() {
                total = total.saturating_add(dir_recursive_size_inner(&p, depth + 1));
            }
        }
    }
    total
}

#[tauri::command]
pub async fn get_auto_cache(core: CoreState<'_>) -> Result<bool, String> {
    let core = lock(&core);
    Ok(core.config.auto_cache)
}

#[tauri::command]
pub async fn set_auto_cache(core: CoreState<'_>, enabled: bool) -> Result<(), String> {
    let mut core = lock(&core);
    core.config.auto_cache = enabled;
    core.runtime.set_auto_cache(enabled);
    core.app.config_dirty = true;
    Ok(())
}

#[tauri::command]
pub async fn get_auto_fallback(core: CoreState<'_>) -> Result<bool, String> {
    let core = lock(&core);
    Ok(core.config.auto_fallback)
}

#[tauri::command]
pub async fn set_auto_fallback(core: CoreState<'_>, enabled: bool) -> Result<(), String> {
    let mut core = lock(&core);
    core.config.auto_fallback = enabled;
    core.runtime.set_auto_fallback(enabled);
    core.app.config_dirty = true;
    Ok(())
}

#[tauri::command]
pub async fn get_storage_stats(core: CoreState<'_>) -> Result<StorageStats, String> {
    let (track_cache, profile_dir) = {
        let core = lock(&core);
        (
            PathBuf::from(resolve_track_cache_dir(&core)),
            core.paths.data_dir.clone(),
        )
    };

    tokio::task::spawn_blocking(move || {
        let mut tracks_bytes = 0u64;
        let mut tracks_count = 0usize;
        if let Ok(entries) = std::fs::read_dir(&track_cache) {
            for entry in entries.flatten() {
                if let Ok(meta) = std::fs::symlink_metadata(entry.path()) {
                    if !meta.file_type().is_symlink() && meta.is_file() {
                        tracks_count += 1;
                        tracks_bytes = tracks_bytes.saturating_add(meta.len());
                    }
                }
            }
        }

        let covers_bytes = webview_cache_dir()
            .filter(|dir| dir.exists())
            .map_or(0, |dir| dir_recursive_size(&dir));

        let mut lyrics_bytes = 0u64;
        let lyrics_dir = profile_dir.join("lyrics");
        if lyrics_dir.exists() {
            lyrics_bytes = dir_recursive_size(&lyrics_dir);
        }

        let total_bytes = tracks_bytes + covers_bytes + lyrics_bytes;

        StorageStats {
            tracks_bytes,
            tracks_count,
            covers_bytes,
            lyrics_bytes,
            total_bytes,
        }
    })
    .await
    .map_err(|e| format!("ошибка подсчёта кэша: {e}"))
}

#[tauri::command]
pub async fn clear_storage_cache(
    core: CoreState<'_>,
    target: Option<String>,
) -> Result<StorageStats, String> {
    let target = target.unwrap_or_else(|| "all".to_string());
    let track_cache = {
        let core = lock(&core);
        PathBuf::from(resolve_track_cache_dir(&core))
    };

    if target == "all" || target == "covers" || target == "images" {
        crate::image_proxy::clear_image_cache();
    }

    let _ = tokio::task::spawn_blocking(move || {
        if target == "all" || target == "tracks" {
            if let Ok(entries) = std::fs::read_dir(&track_cache) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    let Ok(meta) = std::fs::symlink_metadata(&p) else {
                        continue;
                    };
                    if meta.file_type().is_symlink() || !meta.is_file() {
                        continue;
                    }
                    let ext = p
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(|e| e.to_ascii_lowercase())
                        .unwrap_or_default();
                    let stem = p
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or_default();
                    let is_vessel_cache_file = matches!(
                        ext.as_str(),
                        "mp3" | "m4a" | "mp4" | "aac" | "flac" | "ogg" | "wav" | "opus" | "webm" | "part"
                    ) && stem
                        .split_once('_')
                        .is_some_and(|(prefix, id)| {
                            !id.is_empty()
                                && vessel_core::media::cache::provider_from_prefix(prefix).is_some()
                        });
                    if is_vessel_cache_file {
                        let _ = std::fs::remove_file(p);
                    }
                }
            }
        }

        if target == "all" || target == "covers" || target == "images" {
            if let Some(webview_cache) = webview_cache_dir() {
                if let Ok(entries) = std::fs::read_dir(&webview_cache) {
                    for entry in entries.flatten() {
                        let p = entry.path();
                        if let Ok(meta) = std::fs::symlink_metadata(&p) {
                            if !meta.file_type().is_symlink() && meta.is_file() {
                                let _ = std::fs::remove_file(p);
                            } else if cfg!(not(windows)) && meta.is_dir() {
                                // WebKitCache хранит записи во вложенных каталогах.
                                let _ = std::fs::remove_dir_all(p);
                            }
                        }
                    }
                }
            }
        }
    })
    .await;

    get_storage_stats(core).await
}

#[tauri::command]
pub async fn download_track(core: CoreState<'_>, track: TrackRef) -> Result<String, String> {
    let (key_track, source) = {
        let registry = {
            let core = lock(&core);
            core.runtime.provider_registry()
        };
        let Some(provider) = registry.get(track.provider) else {
            return Err("провайдер не подключён".to_string());
        };
        let source = provider
            .download_source(&track)
            .await
            .map_err(|e| format!("{e:#}"))?;
        (track.clone(), source)
    };
    let dir = {
        let core = lock(&core);
        resolve_download_dir(&core)
    };

    let is_relayed = source.url.path().starts_with("/api/v1/s/");
    let mut source = source;
    if is_relayed {
        let mut url = source.url.clone();
        url.query_pairs_mut().append_pair("format", "mp3");
        source.url = url;
        source.mime_type = Some("audio/mpeg".to_string());
        // Серверное транскодирование `format=mp3` активируется только на полном запросе без Range,
        // а итоговый размер MP3 отличается от исходного FLAC/M4A — сбрасываем `content_length`.
        source.supports_range = false;
        source.content_length = None;
    }

    let file_name = vessel_core::media::download::track_file_name(&key_track, &source);
    let dest = Path::new(&dir).join(file_name);
    let final_mp3_dest = dest.with_extension("mp3");
    if final_mp3_dest.exists() {
        return Ok(final_mp3_dest.display().to_string());
    }
    if dest.exists() && dest != final_mp3_dest {
        if let Ok(mp3) = transcode_to_mp3_locally(&dest).await {
            return Ok(mp3.display().to_string());
        }
        return Ok(dest.display().to_string());
    }
    vessel_core::media::download::download_playback_source(&source, &dest)
        .await
        .map_err(|e| format!("{e:#}"))?;

    if !is_relayed
        && dest
            .extension()
            .and_then(|e| e.to_str())
            .is_none_or(|e| !e.eq_ignore_ascii_case("mp3"))
    {
        if let Ok(mp3) = transcode_to_mp3_locally(&dest).await {
            return Ok(mp3.display().to_string());
        }
    }
    Ok(dest.display().to_string())
}

/// Вне Windows FFmpeg ставится пакетным менеджером. Берём только фиксированные системные пути,
/// без поиска по `PATH` и cwd (защита от binary planting).
#[cfg(not(windows))]
fn resolve_ffmpeg_path() -> Option<PathBuf> {
    ["/usr/bin/ffmpeg", "/usr/local/bin/ffmpeg"]
        .into_iter()
        .map(PathBuf::from)
        .find(|candidate| candidate.is_file())
}

/// Ожидаемый SHA-256 встроенного `resources/ffmpeg.exe` (защита от binary planting / подмены).
#[cfg(windows)]
const BUNDLED_FFMPEG_SHA256: &str =
    "04e1307997530f9cf2fe35cba2ca7e8875ca91da02f89d6c7243df819c94ad00";

#[cfg(windows)]
fn resolve_ffmpeg_path() -> Option<PathBuf> {
    static VERIFIED_PATH: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    VERIFIED_PATH
        .get_or_init(|| {
            // Ищем ffmpeg.exe СТРОГО внутри каталога установленного приложения (без cwd и PATH),
            // проверяем канонический путь и SHA-256 встроенного бинарника.
            let exe = std::env::current_exe().ok()?;
            let dir = exe.parent()?;
            let canon_dir = std::fs::canonicalize(dir).ok()?;
            let candidates = [
                dir.join("ffmpeg.exe"),
                dir.join("resources").join("ffmpeg.exe"),
                dir.join("resources").join("resources").join("ffmpeg.exe"),
            ];
            for candidate in candidates {
                let Ok(canon) = std::fs::canonicalize(&candidate) else {
                    continue;
                };
                if !canon.starts_with(&canon_dir) || !canon.is_file() {
                    continue;
                }
                if vessel_core::config::verify_file_sha256(&canon, BUNDLED_FFMPEG_SHA256) {
                    return Some(canon);
                }
                vessel_core::dlog!(
                    "[security] ffmpeg.exe hash mismatch — refusing to execute {}",
                    canon.display()
                );
            }
            None
        })
        .clone()
}

/// Определяет безопасный бинарный аудио-демуксер по магическим байтам файла.
/// Категорически отклоняет текстовые/плейлистные контейнеры (`ffconcat`, `#EXTM3U`/HLS, XML/HTML),
/// чтобы FFmpeg никогда не мог прочитать произвольные локальные `file:`-пути по ссылке из файла.
fn detect_safe_audio_demuxer(head: &[u8]) -> Option<&'static str> {
    if head.len() < 4 {
        return None;
    }
    // Отклоняем текстовые плейлисты / ffconcat / HTML / XML
    let trimmed = head
        .iter()
        .copied()
        .skip_while(|b| b.is_ascii_whitespace())
        .take(16)
        .collect::<Vec<_>>();
    let lower = String::from_utf8_lossy(&trimmed).to_ascii_lowercase();
    if lower.starts_with("ffconcat")
        || lower.starts_with("#extm3u")
        || lower.starts_with("<!doctype")
        || lower.starts_with("<html")
        || lower.starts_with("<?xml")
    {
        return None;
    }
    if head.starts_with(b"fLaC") {
        return Some("flac");
    }
    if head.starts_with(b"OggS") {
        return Some("ogg");
    }
    if head.len() >= 12 && &head[0..4] == b"RIFF" && &head[8..12] == b"WAVE" {
        return Some("wav");
    }
    if head.len() >= 8 && &head[4..8] == b"ftyp" {
        return Some("mov,mp4,m4a,3gp,3g2,mj2");
    }
    if head.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        return Some("matroska,webm");
    }
    // ADTS AAC: syncword 0xFFF и layer == 0b00 (`(head[1] & 0xF6) == 0xF0`) — проверяем ДО MP3!
    if head[0] == 0xFF && (head[1] & 0xF6) == 0xF0 {
        return Some("aac");
    }
    // MPEG-TS (HLS сегменты, 188-байтные пакеты с синхробайтом 0x47)
    if head[0] == 0x47 && (head.len() < 189 || head[188] == 0x47) {
        return Some("mpegts");
    }
    if head.starts_with(b"ID3")
        || (head[0] == 0xFF && (head[1] & 0xE0) == 0xE0 && (head[1] & 0x06) != 0x00)
    {
        return Some("mp3");
    }
    None
}

async fn transcode_to_mp3_locally(input: &Path) -> Result<PathBuf, String> {
    // Защита от самоуничтожения на case-insensitive Windows NTFS при расширении `.MP3`
    if input
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("mp3"))
    {
        return Ok(input.to_path_buf());
    }
    let meta = tokio::fs::symlink_metadata(input)
        .await
        .map_err(|e| format!("Не удалось проверить входной файл для FFmpeg: {e}"))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err("Входной файл для FFmpeg не является обычным файлом".to_string());
    }
    let demuxer = {
        use tokio::io::AsyncReadExt;
        let mut f = tokio::fs::File::open(input)
            .await
            .map_err(|e| format!("Не удалось открыть файл для FFmpeg: {e}"))?;
        let mut head = [0u8; 64];
        let n = f
            .read(&mut head)
            .await
            .map_err(|e| format!("Не удалось прочитать заголовок аудиофайла: {e}"))?;
        detect_safe_audio_demuxer(&head[..n]).ok_or_else(|| {
            "Неподдерживаемый или небезопасный аудиоконтейнер для локальной конвертации".to_string()
        })?
    };

    let Some(ffmpeg) = resolve_ffmpeg_path() else {
        return Err("FFmpeg не найден на устройстве".to_string());
    };
    let output = input.with_extension("mp3");
    let tmp_name = format!(
        "{}.part-{}",
        output
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("track.mp3"),
        uuid::Uuid::new_v4().simple()
    );
    let tmp_output = output.with_file_name(tmp_name);
    let mut cmd = tokio::process::Command::new(ffmpeg);
    cmd.arg("-nostdin")
        .arg("-y")
        .arg("-protocol_whitelist")
        .arg("file")
        .arg("-f")
        .arg(demuxer)
        .arg("-i")
        .arg(input)
        .arg("-vn")
        .arg("-sn")
        .arg("-dn")
        .arg("-b:a")
        .arg("320k")
        .arg("-f")
        .arg("mp3")
        .arg(&tmp_output);
    cmd.stdin(std::process::Stdio::null());
    cmd.stdout(std::process::Stdio::null());
    cmd.stderr(std::process::Stdio::null());
    cmd.kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            let _ = tokio::fs::remove_file(&tmp_output).await;
            return Err(format!("Не удалось запустить FFmpeg: {e}"));
        }
    };
    let status = match tokio::time::timeout(Duration::from_secs(120), child.wait()).await {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => {
            let _ = child.kill().await;
            let _ = child.wait().await;
            let _ = tokio::fs::remove_file(&tmp_output).await;
            return Err(format!("Ошибка ожидания FFmpeg: {e}"));
        }
        Err(_) => {
            let _ = child.kill().await;
            let _ = child.wait().await;
            let _ = tokio::fs::remove_file(&tmp_output).await;
            return Err("Превышен таймаут конвертации FFmpeg (120с)".to_string());
        }
    };

    if !status.success() {
        let _ = tokio::fs::remove_file(&tmp_output).await;
        return Err(format!("FFmpeg завершился с кодом: {:?}", status.code()));
    }
    let meta = tokio::fs::metadata(&tmp_output).await;
    if meta.map(|m| m.len()).unwrap_or(0) == 0 {
        let _ = tokio::fs::remove_file(&tmp_output).await;
        return Err("FFmpeg создал пустой файл".to_string());
    }
    let tmp_move = tmp_output.clone();
    let dst_move = output.clone();
    let replace_res = tokio::task::spawn_blocking(move || {
        vessel_core::fs_util::replace_file_atomic(&tmp_move, &dst_move)
    })
    .await
    .map_err(|e| format!("Сбой задачи сохранения MP3: {e}"))?;
    if let Err(e) = replace_res {
        let _ = tokio::fs::remove_file(&tmp_output).await;
        return Err(format!("Не удалось сохранить MP3: {e}"));
    }
    if !output.to_string_lossy().eq_ignore_ascii_case(&input.to_string_lossy()) {
        let _ = tokio::fs::remove_file(input).await;
    }
    Ok(output)
}

#[tauri::command]
pub async fn download_track_to_cache(
    core: CoreState<'_>,
    track: TrackRef,
) -> Result<String, String> {
    // Сначала проверяем, есть ли трек уже в кэше (вынесено в spawn_blocking, без sync FS на Tokio)
    let track_for_cache_check = track.clone();
    if let Ok(Some(path)) = tokio::task::spawn_blocking(move || {
        if vessel_core::media::cache::is_cached(&track_for_cache_check) {
            vessel_core::media::cache::cached_track_path(&track_for_cache_check)
        } else {
            None
        }
    })
    .await
    {
        return Ok(path.display().to_string());
    }

    let (key_track, source) = {
        let registry = {
            let core = lock(&core);
            core.runtime.provider_registry()
        };
        let Some(provider) = registry.get(track.provider) else {
            return Err("провайдер не подключён".to_string());
        };
        let source_fut = provider.download_source(&track);
        let source = match tokio::time::timeout(Duration::from_secs(15), source_fut).await {
            Ok(Ok(source)) => source,
            Ok(Err(e)) => return Err(format!("{e:#}")),
            Err(_) => return Err("Таймаут получения источника аудио (15с)".to_string()),
        };
        (track.clone(), source)
    };

    let dl_fut = vessel_core::media::cache::download_track_to_cache_with_alias(
        &key_track,
        Some(&track),
        &source,
    );
    let path = match tokio::time::timeout(Duration::from_secs(45), dl_fut).await {
        Ok(Ok(path)) => path,
        Ok(Err(e)) => return Err(format!("{e:#}")),
        Err(_) => return Err("Таймаут скачивания аудиофайла в кэш (45с)".to_string()),
    };
    Ok(path.display().to_string())
}

#[tauri::command]
pub async fn download_all_to_cache(
    app: AppHandle,
    core: CoreState<'_>,
    tracks: Vec<TrackRef>,
) -> Result<DownloadBatchResult, String> {
    const MAX_BATCH_TRACKS: usize = 500;
    if tracks.len() > MAX_BATCH_TRACKS {
        return Err(format!(
            "Слишком много треков за один раз (максимум {MAX_BATCH_TRACKS})"
        ));
    }
    let registry = {
        let core = lock(&core);
        core.runtime.provider_registry()
    };
    let total = tracks.len();
    if total == 0 {
        let empty = DownloadBatchResult::default();
        let _ = app.emit_to("main", "cache-complete", &empty);
        return Ok(empty);
    }

    let downloaded = Arc::new(AtomicUsize::new(0));
    let skipped = Arc::new(AtomicUsize::new(0));
    let failed = Arc::new(AtomicUsize::new(0));
    let completed = Arc::new(AtomicUsize::new(0));

    // Скачиваем до 3 треков одновременно для максимальной скорости без блокировок
    const CONCURRENCY: usize = 3;

    futures_util::stream::iter(tracks)
        .map(|track| {
            let app = app.clone();
            let registry = registry.clone();
            let downloaded = downloaded.clone();
            let skipped = skipped.clone();
            let failed = failed.clone();
            let completed = completed.clone();

            async move {
                // 1. Мгновенный пропуск, если трек уже закэширован (без sync FS на Tokio)
                let track_for_check = track.clone();
                let already_cached = tokio::task::spawn_blocking(move || {
                    vessel_core::media::cache::is_cached(&track_for_check)
                })
                .await
                .unwrap_or(false);
                if already_cached {
                    let s = skipped.fetch_add(1, Ordering::SeqCst) + 1;
                    let c = completed.fetch_add(1, Ordering::SeqCst) + 1;
                    let d = downloaded.load(Ordering::SeqCst);
                    let f = failed.load(Ordering::SeqCst);
                    let _ = app.emit_to(
                        "main",
                        "cache-progress",
                        CacheProgressPayload {
                            completed: c,
                            total,
                            title: format!("В кэше: {}", track.title),
                            downloaded: d,
                            skipped: s,
                            failed: f,
                        },
                    );
                    return;
                }

                // Эмитим статус начала обработки трека ДО ожидания резолва и скачивания!
                let cur_c = completed.load(Ordering::SeqCst);
                let cur_d = downloaded.load(Ordering::SeqCst);
                let cur_s = skipped.load(Ordering::SeqCst);
                let cur_f = failed.load(Ordering::SeqCst);
                let _ = app.emit_to(
                    "main",
                    "cache-progress",
                    CacheProgressPayload {
                        completed: cur_c,
                        total,
                        title: format!("Скачивание: {}", track.title),
                        downloaded: cur_d,
                        skipped: cur_s,
                        failed: cur_f,
                    },
                );

                // 2. Поиск источника аудио через серверного провайдера
                let resolved = if let Some(provider) = registry.get(track.provider) {
                    let source_fut = provider.download_source(&track);
                    match tokio::time::timeout(Duration::from_secs(15), source_fut).await {
                        Ok(Ok(source)) => Some((track.clone(), source)),
                        _ => None,
                    }
                } else {
                    None
                };

                let Some((key_track, source)) = resolved else {
                    let f = failed.fetch_add(1, Ordering::SeqCst) + 1;
                    let c = completed.fetch_add(1, Ordering::SeqCst) + 1;
                    let d = downloaded.load(Ordering::SeqCst);
                    let s = skipped.load(Ordering::SeqCst);
                    let _ = app.emit_to(
                        "main",
                        "cache-progress",
                        CacheProgressPayload {
                            completed: c,
                            total,
                            title: format!("Ошибка: {}", track.title),
                            downloaded: d,
                            skipped: s,
                            failed: f,
                        },
                    );
                    return;
                };

                // 3. Проверка алиаса (если yt_... уже скачан для Spotify)
                let alias_track = track.clone();
                let target_track = key_track.clone();
                let alias_linked = tokio::task::spawn_blocking(move || {
                    if vessel_core::media::cache::is_cached(&target_track) {
                        let _ = vessel_core::media::cache::link_cache_alias(
                            &alias_track,
                            &target_track,
                        );
                        true
                    } else {
                        false
                    }
                })
                .await
                .unwrap_or(false);
                if alias_linked {
                    let s = skipped.fetch_add(1, Ordering::SeqCst) + 1;
                    let c = completed.fetch_add(1, Ordering::SeqCst) + 1;
                    let d = downloaded.load(Ordering::SeqCst);
                    let f = failed.load(Ordering::SeqCst);
                    let _ = app.emit_to(
                        "main",
                        "cache-progress",
                        CacheProgressPayload {
                            completed: c,
                            total,
                            title: format!("В кэше: {}", track.title),
                            downloaded: d,
                            skipped: s,
                            failed: f,
                        },
                    );
                    return;
                }

                // 4. Скачивание аудиофайла в кэш
                let dl_fut = vessel_core::media::cache::download_track_to_cache_with_alias(
                    &key_track,
                    Some(&track),
                    &source,
                );
                match tokio::time::timeout(Duration::from_secs(25), dl_fut).await {
                    Ok(Ok(_)) => {
                        let d = downloaded.fetch_add(1, Ordering::SeqCst) + 1;
                        let c = completed.fetch_add(1, Ordering::SeqCst) + 1;
                        let s = skipped.load(Ordering::SeqCst);
                        let f = failed.load(Ordering::SeqCst);
                        let _ = app.emit_to(
                            "main",
                            "cache-progress",
                            CacheProgressPayload {
                                completed: c,
                                total,
                                title: format!("Готово: {}", track.title),
                                downloaded: d,
                                skipped: s,
                                failed: f,
                            },
                        );
                    }
                    _ => {
                        let f = failed.fetch_add(1, Ordering::SeqCst) + 1;
                        let c = completed.fetch_add(1, Ordering::SeqCst) + 1;
                        let d = downloaded.load(Ordering::SeqCst);
                        let s = skipped.load(Ordering::SeqCst);
                        let _ = app.emit_to(
                            "main",
                            "cache-progress",
                            CacheProgressPayload {
                                completed: c,
                                total,
                                title: format!("Сбой: {}", track.title),
                                downloaded: d,
                                skipped: s,
                                failed: f,
                            },
                        );
                    }
                }
            }
        })
        .buffer_unordered(CONCURRENCY)
        .collect::<Vec<()>>()
        .await;

    let final_res = DownloadBatchResult {
        total,
        downloaded: downloaded.load(Ordering::SeqCst),
        skipped: skipped.load(Ordering::SeqCst),
        failed: failed.load(Ordering::SeqCst),
    };

    let _ = app.emit_to("main", "cache-complete", &final_res);
    Ok(final_res)
}

#[tauri::command]
pub async fn get_downloaded_tracks(core: CoreState<'_>) -> Result<Vec<TrackRef>, String> {
    use std::collections::{HashMap, HashSet};

    let (mut known_tracks, storage, download_dir_str) = {
        let core = lock(&core);
        let mut candidates = Vec::new();
        // Приоритет: Избранное и плейлисты выше истории, чтобы обложки и провайдер не терялись
        candidates.extend(core.app.library.iter().cloned());
        for pl in &core.app.playlists {
            candidates.extend(pl.tracks.iter().cloned());
        }
        (candidates, core.storage.clone(), resolve_download_dir(&core))
    };

    tauri::async_runtime::spawn_blocking(move || {
        if let Ok(hist) = storage.recent_history(2000) {
            for h in hist {
                known_tracks.push(h.track);
            }
        }
        let mut by_stem: HashMap<String, TrackRef> = HashMap::new();
        let mut by_legacy_key: HashMap<(ProviderKind, String), TrackRef> = HashMap::new();
        for track in known_tracks {
            let stem = vessel_core::media::cache::cache_stem(&track);
            by_stem.entry(stem).or_insert_with(|| track.clone());
            if !matches!(
                track.provider,
                ProviderKind::VkMusic | ProviderKind::YouTubeMusic
            ) {
                let prefix_id: String = track
                    .id
                    .trim()
                    .chars()
                    .filter(|c| c.is_alphanumeric())
                    .take(64)
                    .collect();
                if !prefix_id.is_empty() {
                    by_legacy_key
                        .entry((track.provider, prefix_id))
                        .or_insert(track);
                }
            }
        }

        let mut cached_entries = vessel_core::media::cache::list_cached_entries();
        // Сортируем так, чтобы Spotify / SoundCloud / Deezer / Yandex шли раньше YouTube-алиасов
        cached_entries.sort_by_key(|e| match e.provider {
            ProviderKind::Spotify => 0,
            ProviderKind::SoundCloud => 1,
            ProviderKind::Deezer => 2,
            ProviderKind::YandexMusic => 3,
            ProviderKind::VkMusic => 4,
            ProviderKind::YouTubeMusic => 5,
            ProviderKind::Local => 6,
        });

        let mut result: Vec<TrackRef> = Vec::new();
        let mut seen_canonical: HashSet<String> = HashSet::new();

        // 1. Треки из офлайн-кэша (track-cache)
        for entry in cached_entries {
            let entry_stem = entry.path.file_stem().and_then(|s| s.to_str());
            let found = entry_stem
                .and_then(|s| by_stem.get(s))
                .or_else(|| by_legacy_key.get(&(entry.provider, entry.id_part.clone())));
            let track = if let Some(found) = found {
                found.clone()
            } else {
                let meta = vessel_core::media::cache::probe_audio_metadata(&entry.path);
                // Для удалённых провайдеров НИКОГДА не ставим file:// (отклоняется в runtime/playback.rs),
                // воспроизведение и удаление таких кэш-треков идут через cache::cached_source / delete_cached_track.
                let web_url = if entry.provider == ProviderKind::Local {
                    let Ok(u) = url::Url::from_file_path(&entry.path) else {
                        continue;
                    };
                    u
                } else {
                    let prefix = vessel_core::media::cache::provider_prefix(entry.provider);
                    let encoded_id: String =
                        url::form_urlencoded::byte_serialize(entry.id_part.as_bytes()).collect();
                    let Ok(u) = url::Url::parse(&format!(
                        "https://vessel.invalid/cached/{prefix}/{encoded_id}"
                    )) else {
                        continue;
                    };
                    u
                };
                let fallback_title = entry
                    .path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&entry.id_part)
                    .to_string();
                TrackRef {
                    provider: entry.provider,
                    id: entry.id_part,
                    title: meta.title.unwrap_or(fallback_title),
                    artists: meta.artist.into_iter().collect(),
                    duration_ms: meta.duration_ms,
                    artwork_url: None,
                    web_url,
                    capability: vessel_core::model::PlaybackCapability::Full,
                    genres: Vec::new(),
                    explicit: false,
                    drm: false,
                    isrc: None,
                    origin: vessel_core::model::TrackOrigin::Original,
                    album_url: None,
                    album_title: meta.album,
                    artist_ids: Vec::new(),
                    play_count: None,
                }
            };
            let canon = track.canonical_key();
            if seen_canonical.insert(canon) {
                result.push(track);
            }
        }

        // 2. Отдельные файлы, скачанные пользователем в папку загрузок (Музыка/Vessel)
        let dl_dir = PathBuf::from(&download_dir_str);
        if dl_dir.is_dir() {
            if let Ok(entries) = std::fs::read_dir(&dl_dir) {
                let mut files: Vec<_> = entries
                    .flatten()
                    .filter(|e| e.path().is_file())
                    .collect();
                files.sort_by_key(|e| {
                    std::cmp::Reverse(
                        e.metadata()
                            .and_then(|m| m.modified())
                            .unwrap_or(std::time::SystemTime::UNIX_EPOCH),
                    )
                });
                for entry in files {
                    let path = entry.path();
                    let Ok(meta) = entry.metadata() else {
                        continue;
                    };
                    if meta.len() < 32 * 1024 {
                        continue;
                    }
                    if let Ok((_path_str, track)) = super::local::build_local_track_from_path(&path, "dl") {
                        let canon = track.canonical_key();
                        if seen_canonical.insert(canon) {
                            result.push(track);
                        }
                    }
                }
            }
        }

        result
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn remove_downloaded_track(core: CoreState<'_>, track: TrackRef) -> Result<(), String> {
    let dl_dir_str = {
        let core = lock(&core);
        resolve_download_dir(&core)
    };
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        if track.web_url.scheme() == "file" {
            let has_remote_host = track
                .web_url
                .host_str()
                .is_some_and(|h| !h.is_empty() && !h.eq_ignore_ascii_case("localhost"));
            if has_remote_host {
                return Err("Сетевые UNC-пути запрещены".to_string());
            }
            if let Ok(path) = track.web_url.to_file_path() {
                if !super::common::is_safe_local_path(&path) {
                    return Err("Недопустимый локальный путь".to_string());
                }
                if let Ok(meta) = std::fs::symlink_metadata(&path) {
                    if !meta.file_type().is_symlink() && meta.is_file() {
                        let ext = path
                            .extension()
                            .and_then(|e| e.to_str())
                            .map(|e| e.to_ascii_lowercase())
                            .unwrap_or_default();
                        let is_audio = matches!(
                            ext.as_str(),
                            "mp3" | "m4a" | "mp4" | "aac" | "flac" | "ogg" | "wav" | "opus" | "webm"
                        );
                        if is_audio {
                            if let Ok(canonical_target) = std::fs::canonicalize(&path) {
                                let allowed_cache = std::fs::canonicalize(
                                    vessel_core::media::cache::track_cache_dir(),
                                )
                                .ok();
                                let allowed_dl = std::fs::canonicalize(&dl_dir_str).ok();
                                let in_cache = allowed_cache
                                    .as_ref()
                                    .is_some_and(|c| canonical_target.starts_with(c));
                                let in_dl = allowed_dl
                                    .as_ref()
                                    .is_some_and(|d| canonical_target.starts_with(d));
                                if in_cache || in_dl {
                                    if let Err(err) = std::fs::remove_file(&canonical_target)
                                        && err.kind() != std::io::ErrorKind::NotFound
                                    {
                                        return Err(format!("Не удалось удалить файл трека: {err}"));
                                    }
                                    return Ok(());
                                }
                            }
                        }
                    }
                }
            }
        }
        vessel_core::media::cache::delete_cached_track(&track);
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}
