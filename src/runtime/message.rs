use crate::model::{PlaybackSource, TrackRef};

pub(crate) enum RuntimeMessage {
    PlaybackReady {
        generation: u64,
        source: PlaybackSource,
        /// Предупреждение для юзера: матч из общего поиска YTM — играем
        /// клип-версию, а не полный трек (видео-only fallback).
        video_only_notice: Option<String>,
        /// Если трек заменён на другой платформе при фолбэке
        replaced_track: Option<TrackRef>,
    },
    /// BUG-3: прозрачный перерезолв протухшего relay/YouTube URL с продолжением с позиции `resume_ms`.
    PlaybackRecovered {
        generation: u64,
        source: PlaybackSource,
        resume_ms: u64,
    },
    #[allow(dead_code)]
    PlaybackNotice {
        generation: u64,
        message: String,
    },
    PlaybackFailed {
        generation: u64,
        error: String,
    },
}
