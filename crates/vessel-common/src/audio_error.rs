use std::fmt;

/// Типизированная категория сбоя аудиопотока/кэша.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AudioErrorKind {
    LocalCacheCorrupt,
    StreamAuthExpired,
    StreamRateLimited,
    StreamTruncated,
    StreamRangeUnsupported,
    StreamTimeout,
    NotPlaying,
    OutputDevice,
    DecodeOrOther,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AudioError {
    pub kind: AudioErrorKind,
    pub message: String,
}

impl AudioError {
    pub fn new(kind: AudioErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    pub fn is_local_cache(&self) -> bool {
        self.kind == AudioErrorKind::LocalCacheCorrupt
    }

    pub fn is_recoverable_stream(&self) -> bool {
        matches!(
            self.kind,
            AudioErrorKind::StreamAuthExpired
                | AudioErrorKind::StreamRateLimited
                | AudioErrorKind::StreamTruncated
                | AudioErrorKind::StreamRangeUnsupported
                | AudioErrorKind::StreamTimeout
        )
    }

    pub fn from_anyhow(error: &anyhow::Error, is_file_source: bool) -> Self {
        if is_file_source {
            return Self::new(
                AudioErrorKind::LocalCacheCorrupt,
                format!("сбой локального кэша: {error:#}"),
            );
        }
        let mut kind = AudioErrorKind::DecodeOrOther;
        for cause in error.chain() {
            if let Some(typed) = cause.downcast_ref::<AudioError>() {
                kind = typed.kind;
                break;
            }
            if let Some(io_err) = cause.downcast_ref::<std::io::Error>() {
                if let Some(inner) = io_err.get_ref().and_then(|e| e.downcast_ref::<AudioError>()) {
                    kind = inner.kind;
                    break;
                }
                match io_err.kind() {
                    std::io::ErrorKind::TimedOut => {
                        kind = AudioErrorKind::StreamTimeout;
                        break;
                    }
                    std::io::ErrorKind::UnexpectedEof => {
                        kind = AudioErrorKind::StreamTruncated;
                        break;
                    }
                    _ => {}
                }
            }
            if let Some(req_err) = cause.downcast_ref::<reqwest::Error>() {
                if req_err.is_timeout() {
                    kind = AudioErrorKind::StreamTimeout;
                    break;
                }
                if let Some(status) = req_err.status() {
                    kind = match status.as_u16() {
                        401 | 403 | 404 | 410 => AudioErrorKind::StreamAuthExpired,
                        429 => AudioErrorKind::StreamRateLimited,
                        _ => AudioErrorKind::DecodeOrOther,
                    };
                    if kind != AudioErrorKind::DecodeOrOther {
                        break;
                    }
                }
            }
        }
        Self::new(kind, error.to_string())
    }
}

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for AudioError {}
