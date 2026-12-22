use crate::model::TrackRef;

#[derive(Clone, Debug, PartialEq)]
pub enum AppEffect {
    SetLiked {
        track: Box<TrackRef>,
        liked: bool,
    },
    Play {
        track: Box<TrackRef>,
        generation: u64,
    },
    /// Принудительный онлайн-запуск трека в обход локального кэша (fallback при сбое кэш-файла)
    PlayWithoutCache {
        track: Box<TrackRef>,
        generation: u64,
    },
    Pause,
    Resume,
    Seek(u64),
    SetVolume(u8),
    Stop {
        generation: u64,
    },
}
