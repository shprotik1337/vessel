#[cfg(feature = "desktop-client")]
use std::{
    io::{self, Read, Seek, SeekFrom},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

#[cfg(feature = "desktop-client")]
use anyhow::Result;
#[cfg(feature = "desktop-client")]
use symphonia::core::io::MediaSource;

use crate::model::PlaybackSource;

#[cfg(feature = "desktop-client")]
use super::{
    HlsSource,
    http_source::{HttpRangeSource, SharedTrackBuffer},
};

#[cfg(feature = "desktop-client")]
struct DesktopHlsSource(HlsSource);

#[cfg(feature = "desktop-client")]
impl Read for DesktopHlsSource {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf)
    }
}

#[cfg(feature = "desktop-client")]
impl Seek for DesktopHlsSource {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.0.seek(pos)
    }
}

#[cfg(feature = "desktop-client")]
impl MediaSource for DesktopHlsSource {
    fn is_seekable(&self) -> bool {
        false
    }

    fn byte_len(&self) -> Option<u64> {
        None
    }
}

#[cfg(feature = "desktop-client")]
pub(super) struct OpenedMedia {
    pub(super) source: Box<dyn MediaSource>,
    pub(super) extension: Option<String>,
    pub(super) mime_type: Option<String>,
    pub(super) seek_in_format: bool,
    pub(super) seek_rejected: bool,
    pub(super) discard_ms: u64,
}

#[cfg(feature = "desktop-client")]
struct CancellableFile {
    file: Option<std::fs::File>,
    byte_len: Option<u64>,
    cancel: Arc<AtomicBool>,
    _cache_pin: Option<crate::media::cache::CachedPathPinGuard>,
}

#[cfg(feature = "desktop-client")]
impl CancellableFile {
    fn new_with_pin(
        file: std::fs::File,
        cancel: Arc<AtomicBool>,
        cache_pin: Option<crate::media::cache::CachedPathPinGuard>,
    ) -> Self {
        let byte_len = file.metadata().ok().map(|m| m.len());
        Self {
            file: Some(file),
            byte_len,
            cancel,
            _cache_pin: cache_pin,
        }
    }

    fn ensure_open(&mut self) -> io::Result<&mut std::fs::File> {
        if self.cancel.load(Ordering::Acquire) {
            self.file = None;
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "чтение файла отменено",
            ));
        }
        self.file
            .as_mut()
            .ok_or_else(|| io::Error::new(io::ErrorKind::Interrupted, "чтение файла отменено"))
    }
}

#[cfg(feature = "desktop-client")]
impl Read for CancellableFile {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.ensure_open()?.read(buf)
    }
}

#[cfg(feature = "desktop-client")]
impl Seek for CancellableFile {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.ensure_open()?.seek(pos)
    }
}

#[cfg(feature = "desktop-client")]
impl MediaSource for CancellableFile {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        self.byte_len
    }
}

#[cfg(feature = "desktop-client")]
pub(super) fn open_media(
    source: &PlaybackSource,
    position_ms: u64,
    shared_buffer: Option<Arc<SharedTrackBuffer>>,
    cancel: Arc<AtomicBool>,
) -> Result<OpenedMedia> {
    if cancel.load(Ordering::Acquire) {
        anyhow::bail!("открытие медиа отменено");
    }
    if source.url.scheme() == "file" {
        let path = crate::fs_util::validate_safe_local_file_url(&source.url)?;
        let cache_pin = crate::media::cache::pin_if_in_track_cache(&path);
        let file = std::fs::File::open(&path)
            .map_err(|e| anyhow::anyhow!("локальный кэш-файл не найден: {e}"))?;
        return Ok(OpenedMedia {
            source: Box::new(CancellableFile::new_with_pin(file, cancel, cache_pin)),
            extension: path
                .extension()
                .and_then(|value| value.to_str())
                .map(str::to_string),
            mime_type: source.mime_type.clone(),
            seek_in_format: position_ms > 0,
            seek_rejected: false,
            discard_ms: 0,
        });
    }
    if is_hls(source) {
        let hls = HlsSource::open_with_options(
            &source.url,
            &source.headers,
            position_ms,
            None,
            cancel,
        )?;
        let discard_ms = position_ms.saturating_sub(hls.start_ms());
        let extension = Some(hls.extension().to_string());
        return Ok(OpenedMedia {
            source: Box::new(DesktopHlsSource(hls)),
            extension,
            mime_type: None,
            seek_in_format: false,
            seek_rejected: false,
            discard_ms,
        });
    }

    let media = match shared_buffer {
        Some(buffer) => HttpRangeSource::from_shared_buffer_with_cancel(buffer, Some(cancel)),
        None => HttpRangeSource::open_with_cancel(
            source.url.as_str(),
            &source.headers,
            source.supports_range,
            Some(cancel),
        )?,
    };
    let is_seekable = media.is_seekable();
    Ok(OpenedMedia {
        source: Box::new(media),
        extension: extension_from_url(source),
        mime_type: source.mime_type.clone(),
        seek_in_format: position_ms > 0 && is_seekable,
        seek_rejected: position_ms > 0 && !is_seekable,
        discard_ms: 0,
    })
}

pub(crate) fn is_hls(source: &PlaybackSource) -> bool {
    let mime_is_hls = source.mime_type.as_deref().is_some_and(|mime| {
        let mime = mime.to_ascii_lowercase();
        mime.contains("mpegurl") || mime.contains("x-mpegurl")
    });
    let path = source.url.path().to_ascii_lowercase();
    let last_segment = path.rsplit('/').next().unwrap_or_default();
    mime_is_hls || path.ends_with(".m3u8") || last_segment.starts_with("chunklist")
}

fn extension_from_url(source: &PlaybackSource) -> Option<String> {
    if let Some(ext) = source
        .url
        .path_segments()
        .and_then(|mut segments| segments.next_back())
        .and_then(|name| {
            name.rsplit_once('.')
                .map(|(_, extension)| extension.to_string())
        })
    {
        return Some(ext);
    }
    match source.mime_type.as_deref()? {
        m if m.contains("mp4") || m.contains("m4a") || m.contains("aac") => Some("m4a".to_string()),
        m if m.contains("mpeg") || m.contains("mp3") => Some("mp3".to_string()),
        m if m.contains("ogg") || m.contains("opus") || m.contains("vorbis") => {
            Some("ogg".to_string())
        }
        m if m.contains("flac") => Some("flac".to_string()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use url::Url;

    use crate::model::{PlaybackCapability, PlaybackSource};

    use super::is_hls;

    #[test]
    fn hls_is_recognized_by_mime_or_path() {
        assert!(is_hls(&source(
            "https://cdn.example/audio",
            Some("application/vnd.apple.mpegurl")
        )));
        assert!(is_hls(&source("https://cdn.example/chunklist_42", None)));
        assert!(!is_hls(&source(
            "https://cdn.example/audio.mp3",
            Some("audio/mpeg")
        )));
    }

    fn source(url: &str, mime_type: Option<&str>) -> PlaybackSource {
        PlaybackSource {
            url: Url::parse(url).unwrap(),
            headers: BTreeMap::new(),
            mime_type: mime_type.map(str::to_string),
            supports_range: false,
            expires_at_ms: None,
            capability: PlaybackCapability::Full,
            duration_ms: None,
            content_length: None,
        }
    }
}
