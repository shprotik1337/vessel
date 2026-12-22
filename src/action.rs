use crate::{audio::AudioEvent, model::TrackRef};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Action {
    TogglePause,
    NextTrack,
    PreviousTrack,
    ChangeVolume(i8),
    Seek(i64),
    ToggleShuffle,
    CycleRepeat,
    ToggleLike,
    AudioProgress {
        generation: u64,
        position_ms: u64,
        buffered_ms: u64,
        /// Длительность от декодера (0 = не изменилась/неизвестна)
        duration_ms: u64,
    },
    Audio {
        generation: u64,
        event: AudioEvent,
    },
    PlaybackFailed {
        generation: u64,
        error: String,
    },
    /// Трек заменён на альтернативной платформе (Deezer / YTM / SoundCloud)
    TrackReplaced {
        generation: u64,
        new_track: TrackRef,
    },
    /// Определён реальный источник воспроизведения (локальный кэш или сеть) без блокирующего I/O в App::apply
    PlaybackSourceResolved {
        generation: u64,
        is_cached: bool,
    },
    /// Некритичное предупреждение playback-пайплайна (например «играю
    /// клип-версию, полный трек недоступен») — показываем в статусной строке.
    PlaybackNotice {
        generation: u64,
        message: String,
    },
    LikeSaved {
        track: Box<TrackRef>,
        liked: bool,
        result: Result<(), String>,
    },
}
