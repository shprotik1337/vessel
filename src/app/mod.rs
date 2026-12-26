mod actions;
mod controls;
mod gui;
#[cfg(test)]
mod tests;

use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;

use crate::{
    config::{AppConfig, HotkeyBindings},
    effect::AppEffect,
    model::{Playlist, TrackRef},
    storage::{QueueSnapshot, Storage},
    user::UserProfile,
};

pub use vessel_protocol::ipc::{PlaybackStatus, PlayerState};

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
    /// Точечный набор изменённых плейлистов для инкрементальной записи (пустой при `playlists_dirty == true` означает полную перезапись).
    pub dirty_playlist_ids: std::collections::HashSet<uuid::Uuid>,
    pub status_message: String,
    pub user_profile: Option<UserProfile>,
    pub user_dirty: bool,
    pub unshuffled_queue: Option<Vec<TrackRef>>,
    /// Исходный порядок только что очищенной очереди — для кнопки «Вернуть».
    pub(super) cleared_unshuffled_queue: Option<Vec<TrackRef>>,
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
            dirty_playlist_ids: std::collections::HashSet::new(),
            status_message: "Готово к работе".to_string(),
            user_profile: None,
            user_dirty: false,
            unshuffled_queue: None,
            cleared_unshuffled_queue: None,
            effects: Vec::new(),
            playback_generation: 0,
            now_playing_is_cached: false,
            failed_cache_fallbacks: std::collections::HashSet::new(),
            consecutive_playback_failures: 0,
        })
    }

    pub(super) fn bump_playback_generation(&mut self) -> u64 {
        self.playback_generation = self.playback_generation.wrapping_add(1);
        self.now_playing_is_cached = false;
        self.playback_generation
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

    /// Помечает конкретный плейлист для инкрементального сохранения (вместо перезаписи всей библиотеки).
    pub fn mark_playlist_dirty(&mut self, id: uuid::Uuid) {
        self.playlists_dirty = true;
        self.dirty_playlist_ids.insert(id);
    }

    /// Помечает все плейлисты для полной синхронизации с SQLite.
    pub fn mark_all_playlists_dirty(&mut self) {
        self.playlists_dirty = true;
        self.dirty_playlist_ids.clear();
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
