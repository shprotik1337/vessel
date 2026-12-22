pub use vessel_common::audio_error::{AudioError, AudioErrorKind};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AudioEvent {
    Buffering,
    Playing,
    Paused,
    Stopped,
    Ended,
    Failed(AudioError),
    OutputFailed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct AudioStatus {
    pub generation: u64,
    pub playback_generation: u64,
    pub position_ms: u64,
    pub buffered_ms: u64,
    /// Длительность трека, определённая декодером (0 = неизвестна)
    pub duration_ms: u64,
    pub paused: bool,
    pub volume_percent: u8,
    pub output_name: String,
}
