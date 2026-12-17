mod actions;
mod controls;
mod gui;
#[cfg(test)]
mod tests;

use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use serde::Serialize;

use crate::{
    config::{AppConfig, HotkeyBindings},
    effect::AppEffect,
    model::{Playlist, RepeatMode, TrackRef},
    onboarding::OnboardingResult,
    storage::{QueueSnapshot, Storage},
    user::UserProfile,
};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackStatus {
    Playing,
    #[default]
    Paused,
    Buffering,
    Stopped,
    /// Трек не смог включиться (матч не найден / источник недоступен).
    /// От Stopped отличается тем, что UI показывает ошибку и предлагает
    /// повторить; повторный Play пересоздаёт сессию с нуля.
    Error,
}

#[derive(Clone, Debug, Serialize)]
pub struct PlayerState {
    pub status: PlaybackStatus,
    pub position_ms: u64,
    pub buffered_ms: u64,
    pub duration_ms: u64,
    pub volume_percent: u8,
    pub shuffle: bool,
    pub repeat: RepeatMode,
}

impl Default for PlayerState {
    fn default() -> Self {
        Self {
            status: PlaybackStatus::Stopped,
            position_ms: 0,
            buffered_ms: 0,
            duration_ms: 0,
            volume_percent: 75,
            shuffle: false,
            repeat: RepeatMode::Off,
        }
    }
}

#[derive(Debug)]
pub struct App {
    pub home_tracks: Vec<TrackRef>,
    pub library: Vec<TrackRef>,
    pub playlists: Vec<Playlist>,
    pub queue: Vec<TrackRef>,
    pub queue_index: Option<usize>,
    pub now_playing: Option<TrackRef>,
    pub player: PlayerState,
    pub soundcloud_enabled: bool,
    pub yandex_enabled: bool,
    pub deezer_enabled: bool,
    pub spotify_enabled: bool,
    pub youtube_music_enabled: bool,
    pub vk_music_enabled: bool,
    pub global_hotkeys_enabled: bool,
    pub hotkeys: HotkeyBindings,
    pub keybindings_notice_seen: bool,
    pub queue_dirty: bool,
    pub config_dirty: bool,
    pub playlists_dirty: bool,
    pub status_message: String,
    pub user_profile: Option<UserProfile>,
    pub user_dirty: bool,
    pub unshuffled_queue: Option<Vec<TrackRef>>,
    pub(super) onboarding_result: Option<OnboardingResult>,
    pub(super) effects: Vec<AppEffect>,
    /// Поколение воспроизведения на стороне App для фильтрации устаревших событий AudioProgress
    pub playback_generation: u64,
    /// Был ли текущий поток воспроизведения запущен из локального кэша (сообщается рантаймом)
    pub now_playing_is_cached: bool,
    /// Треки, для которых в текущей сессии уже был выполнен fallback на онлайн-поток
    /// (защита от бесконечного цикла повторных попыток)
    pub(super) failed_cache_fallbacks: std::collections::HashSet<String>,
    /// Счётчик подряд идущих неудач воспроизведения для безопасного авто-скипа
    pub consecutive_playback_failures: usize,
}

impl App {
    pub fn load(storage: &Storage, config: &AppConfig) -> Result<Self> {
        let queue = storage.load_queue()?;
        let queue_index = queue.current_index;
        let now_playing = queue_index.and_then(|index| queue.tracks.get(index).cloned());
        Ok(Self {
            home_tracks: storage
                .recent_history(24)?
                .into_iter()
                .map(|entry| entry.track)
                .collect(),
            library: storage.library_tracks()?,
            playlists: storage.list_playlists()?,
            queue: queue.tracks,
            queue_index,
            now_playing,
            player: PlayerState {
                volume_percent: config.volume_percent,
                shuffle: queue.shuffle,
                repeat: queue.repeat,
                ..PlayerState::default()
            },
            soundcloud_enabled: config.soundcloud_enabled,
            yandex_enabled: config.yandex_enabled,
            deezer_enabled: config.deezer_enabled,
            spotify_enabled: config.spotify_enabled,
            youtube_music_enabled: config.youtube_music_enabled,
            vk_music_enabled: config.vk_music_enabled,
            global_hotkeys_enabled: config.global_hotkeys_enabled,
            hotkeys: config.hotkeys.clone(),
            keybindings_notice_seen: config.keybindings_notice_seen,
            queue_dirty: false,
            config_dirty: false,
            playlists_dirty: false,
            status_message: "Готово к работе".to_string(),
            user_profile: None,
            user_dirty: false,
            unshuffled_queue: None,
            onboarding_result: None,
            effects: Vec::new(),
            playback_generation: 0,
            now_playing_is_cached: false,
            failed_cache_fallbacks: std::collections::HashSet::new(),
            consecutive_playback_failures: 0,
        })
    }

    pub(super) fn bump_playback_generation(&mut self) {
        self.playback_generation = self.playback_generation.wrapping_add(1);
        self.now_playing_is_cached = false;
    }

    pub fn take_onboarding_result(&mut self) -> Option<OnboardingResult> {
        self.onboarding_result.take()
    }

    pub fn queue_snapshot(&self) -> QueueSnapshot {
        QueueSnapshot {
            tracks: self.queue.clone(),
            current_index: self.queue_index,
            shuffle: self.player.shuffle,
            repeat: self.player.repeat,
        }
    }

    pub fn take_effects(&mut self) -> Vec<AppEffect> {
        std::mem::take(&mut self.effects)
    }

    pub fn set_credentials(&mut self, _credentials: crate::credentials::CredentialState) {
        self.status_message = "Ключи загружены".to_string();
    }
}

pub(super) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis().min(i64::MAX as u128) as i64)
        .unwrap_or_default()
}
