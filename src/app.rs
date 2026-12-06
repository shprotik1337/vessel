use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use serde::Serialize;

use crate::{
    action::Action,
    config::{AppConfig, HotkeyBindings},
    effect::AppEffect,
    model::{Playlist, RepeatMode, SearchProvider, TrackRef},
    onboarding::OnboardingResult,
    storage::{QueueSnapshot, Storage},
    user::UserProfile,
};

pub fn shuffle_slice<T>(slice: &mut [T]) {
    if slice.len() <= 1 {
        return;
    }
    let mut seed = [0u8; 16];
    let u = uuid::Uuid::new_v4();
    seed.copy_from_slice(u.as_bytes());
    let mut state = u128::from_le_bytes(seed);
    if state == 0 {
        state = 0x853c49e6748fea9b517cc1b727220a95;
    }
    for i in (1..slice.len()).rev() {
        state = state.wrapping_add(0x9e3779b97f4a7c15f39cc0605cedc835);
        let mut z = (state ^ (state >> 64)) as u64;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        let rand_val = z ^ (z >> 31);
        let j = (rand_val as usize) % (i + 1);
        slice.swap(i, j);
    }
}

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
    onboarding_result: Option<OnboardingResult>,
    effects: Vec<AppEffect>,
    /// Поколение воспроизведения на стороне App для фильтрации устаревших событий AudioProgress
    pub playback_generation: u64,
    /// Треки, для которых в текущей сессии уже был выполнен fallback на онлайн-поток
    /// (защита от бесконечного цикла повторных попыток)
    failed_cache_fallbacks: std::collections::HashSet<String>,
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
            failed_cache_fallbacks: std::collections::HashSet::new(),
            consecutive_playback_failures: 0,
        })
    }

    pub fn handle(&mut self, action: Action) {
        match action {
            Action::TogglePause => {
                if let Some(track) = self.now_playing.clone() {
                    let (status, effect) = match self.player.status {
                        PlaybackStatus::Playing | PlaybackStatus::Buffering => {
                            (PlaybackStatus::Paused, AppEffect::Pause)
                        }
                        // Stopped/Error: перезапуск сессии, а не бездействующий Resume
                        PlaybackStatus::Stopped | PlaybackStatus::Error => {
                            self.player.position_ms = 0;
                            self.player.buffered_ms = 0;
                            (PlaybackStatus::Buffering, AppEffect::Play(Box::new(track)))
                        }
                        _ => (PlaybackStatus::Playing, AppEffect::Resume),
                    };
                    self.player.status = status;
                    self.effects.push(effect);
                }
            }
            Action::NextTrack => self.next_track(true),
            Action::PreviousTrack => self.previous_track(),
            Action::ChangeVolume(delta) => {
                self.player.volume_percent =
                    (i16::from(self.player.volume_percent) + i16::from(delta)).clamp(0, 100) as u8;
                self.effects
                    .push(AppEffect::SetVolume(self.player.volume_percent));
                self.config_dirty = true;
            }
            Action::Seek(delta) => {
                self.player.position_ms = (self.player.position_ms as i64 + delta)
                    .clamp(0, self.player.duration_ms as i64)
                    as u64;
                if self.now_playing.is_some() {
                    self.effects.push(AppEffect::Seek(self.player.position_ms));
                }
            }
            Action::ToggleShuffle => {
                self.gui_set_shuffle(!self.player.shuffle);
            }
            Action::CycleRepeat => {
                self.player.repeat = match self.player.repeat {
                    RepeatMode::Off => RepeatMode::All,
                    RepeatMode::All => RepeatMode::One,
                    RepeatMode::One => RepeatMode::Off,
                };
                self.queue_dirty = true;
            }
            Action::ToggleLike => {
                if let Some(track) = self.now_playing.clone() {
                    self.gui_toggle_like_track(&track);
                }
            }
            Action::SearchFinished { .. } => {}
            Action::ControlSearchFinished { .. } => {}
            Action::WaveFinished { .. } => {}
            Action::ControlWaveFinished { .. } => {}
            Action::AudioProgress {
                generation,
                position_ms,
                buffered_ms,
                duration_ms,
            } => {
                // Отбрасываем устаревшие события прогресса от предыдущей сессии/трека
                if generation != self.playback_generation {
                    return;
                }

                // Честная длительность: декодерная — для локальных файлов,
                // метаданные — для потоков
                if duration_ms > 0 {
                    // Лёгкая проверка наличия файла без тяжёлого symphonia::probe каждые 50 мс под mutex
                    let decoded_is_truth = self.now_playing.as_ref().is_some_and(|track| {
                        track.provider == crate::model::ProviderKind::Local
                            || crate::provider::cache::is_cached(track)
                    });
                    if self.player.duration_ms == 0 {
                        self.player.duration_ms = duration_ms;
                    } else if decoded_is_truth && duration_ms > self.player.duration_ms / 2 {
                        self.player.duration_ms = duration_ms;
                    }
                }
                self.player.position_ms = if self.player.duration_ms == 0 {
                    position_ms
                } else {
                    position_ms.min(self.player.duration_ms)
                };
                self.player.buffered_ms = buffered_ms;
            }
            Action::Audio(event) => self.handle_audio_event(event),
            Action::TrackReplaced { new_track } => {
                self.now_playing = Some(new_track.clone());
                if let Some(idx) = self.queue_index {
                    if idx < self.queue.len() {
                        self.queue[idx] = new_track.clone();
                        self.queue_dirty = true;
                    }
                }
                if let Some(dur) = new_track.duration_ms {
                    self.player.duration_ms = dur;
                }
                self.consecutive_playback_failures = 0;
            }
            Action::PlaybackFailed(error) => {
                self.status_message = error.clone();
                self.consecutive_playback_failures += 1;
                let max_failures = self.queue.len().max(1).min(5);
                if !self.queue.is_empty() && self.consecutive_playback_failures < max_failures {
                    let current = self.queue_index.unwrap_or(0);
                    let next = if current + 1 < self.queue.len() {
                        current + 1
                    } else if self.player.repeat == RepeatMode::All {
                        0
                    } else {
                        self.consecutive_playback_failures = 0;
                        self.playback_generation = self.playback_generation.wrapping_add(1);
                        self.player.status = PlaybackStatus::Error;
                        self.effects.push(AppEffect::Stop);
                        return;
                    };
                    self.set_queue_track(next);
                } else {
                    self.consecutive_playback_failures = 0;
                    self.playback_generation = self.playback_generation.wrapping_add(1);
                    self.player.status = PlaybackStatus::Error;
                    self.effects.push(AppEffect::Stop);
                }
            }
            Action::PlaybackNotice(message) => {
                // Некритичное предупреждение (клип-версия и т.п.)
                self.status_message = message;
            }
            Action::OpenPlaylistImport => {
                self.status_message =
                    "Вставь ссылку на плейлист SoundCloud, Yandex или Deezer".to_string();
            }
            Action::CloseModal
            | Action::ModalSubmit
            | Action::ModalPrevious
            | Action::ModalNext
            | Action::ModalToggle
            | Action::ModalInput(_)
            | Action::ModalBackspace => {}
            Action::CredentialSaved { kind, result } => {
                if let Err(error) = result {
                    self.status_message = format!("Не удалось сохранить {:?}: {error}", kind);
                }
            }
            Action::PlaylistImported(result) => {
                if let Ok(playlist) = result {
                    if !self.playlists.iter().any(|p| p.id == playlist.id) {
                        self.playlists.insert(0, playlist);
                    }
                    self.playlists_dirty = true;
                } else if let Err(error) = result {
                    self.status_message = format!("Импорт не удался: {error}");
                }
            }
            Action::LikeSaved {
                track,
                liked,
                result,
            } => {
                if result.is_err() {
                    let key = track.provider_key();
                    if liked {
                        self.library.retain(|current| current.provider_key() != key);
                    } else if !self.library.iter().any(|c| c.provider_key() == key) {
                        self.library.insert(0, *track);
                    }
                    self.status_message = "Библиотека не сохранилась".to_string();
                }
            }
            Action::SoundCloudChecked(_) => {
                self.onboarding_result = Some(OnboardingResult {
                    soundcloud_enabled: true,
                    yandex_enabled: true,
                    audio_output: None,
                });
            }
            Action::ZapretPlanned(_) | Action::ZapretApplied(_) => {}
            Action::AudioOutputChanged(result) => {
                self.status_message = match result {
                    Ok(name) => format!("Аудиовыход готов: {name}"),
                    Err(error) => format!("Аудиовыход не переключился: {error}"),
                };
            }
            Action::Quit => {}
        }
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

    pub fn control_play(&mut self, track: TrackRef) {
        self.playback_generation = self.playback_generation.wrapping_add(1);
        self.failed_cache_fallbacks.clear();
        if let Some(index) = self
            .queue
            .iter()
            .position(|current| current.provider_key() == track.provider_key())
        {
            self.queue_index = Some(index);
        } else {
            self.queue.push(track.clone());
            if let Some(orig) = &mut self.unshuffled_queue {
                orig.push(track.clone());
            }
            self.queue_index = Some(self.queue.len() - 1);
        }
        self.now_playing = Some(track.clone());
        self.player.position_ms = 0;
        self.player.buffered_ms = 0;
        self.player.duration_ms = track.duration_ms.unwrap_or_default();
        self.player.status = PlaybackStatus::Buffering;
        self.queue_dirty = true;
        self.effects.push(AppEffect::Play(Box::new(track)));
    }

    pub fn control_queue_add(&mut self, track: TrackRef) -> usize {
        if let Some(orig) = &mut self.unshuffled_queue {
            orig.push(track.clone());
        }
        self.queue.push(track);
        self.queue_dirty = true;
        self.queue.len()
    }

    pub fn control_queue_clear(&mut self) {
        self.playback_generation = self.playback_generation.wrapping_add(1);
        self.queue.clear();
        self.unshuffled_queue = None;
        self.queue_index = None;
        self.now_playing = None;
        self.player.status = PlaybackStatus::Stopped;
        self.queue_dirty = true;
        self.effects.push(AppEffect::Stop);
    }

    pub fn control_pause(&mut self) -> Result<(), String> {
        if self.now_playing.is_none() {
            return Err("сейчас ничего не играет".to_string());
        }
        self.player.status = PlaybackStatus::Paused;
        self.effects.push(AppEffect::Pause);
        Ok(())
    }

    pub fn control_resume(&mut self) -> Result<(), String> {
        let Some(track) = self.now_playing.clone() else {
            return Err("нечего продолжать".to_string());
        };
        if matches!(
            self.player.status,
            PlaybackStatus::Stopped | PlaybackStatus::Error
        ) {
            // После Stop/Error перезапускаем сессию с нуля (retry для ERROR)
            self.player.position_ms = 0;
            self.player.buffered_ms = 0;
            self.player.status = PlaybackStatus::Buffering;
            self.effects.push(AppEffect::Play(Box::new(track)));
        } else {
            self.player.status = PlaybackStatus::Playing;
            self.effects.push(AppEffect::Resume);
        }
        Ok(())
    }

    pub fn control_toggle(&mut self) -> Result<(), String> {
        if matches!(
            self.player.status,
            PlaybackStatus::Playing | PlaybackStatus::Buffering
        ) {
            self.control_pause()
        } else {
            self.control_resume()
        }
    }

    pub fn control_next(&mut self) {
        self.next_track(true);
    }

    pub fn control_previous(&mut self) {
        self.previous_track();
    }

    pub fn control_stop(&mut self) {
        self.playback_generation = self.playback_generation.wrapping_add(1);
        self.player.status = PlaybackStatus::Stopped;
        self.effects.push(AppEffect::Stop);
    }

    pub fn take_effects(&mut self) -> Vec<AppEffect> {
        std::mem::take(&mut self.effects)
    }

    pub fn set_credentials(&mut self, _credentials: crate::credentials::CredentialState) {
        self.status_message = "Ключи загружены".to_string();
    }

    // ── Управление очередью ────────────────────────────────────────────────

    fn next_track(&mut self, manual: bool) {
        if self.queue.is_empty() {
            return;
        }
        let current = self.queue_index.unwrap_or(0);
        let next = if self.player.repeat == RepeatMode::One && !manual {
            current
        } else if current + 1 < self.queue.len() {
            current + 1
        } else if self.player.repeat == RepeatMode::All
            || (self.player.repeat == RepeatMode::One && manual)
        {
            if self.player.repeat == RepeatMode::All && self.player.shuffle && self.queue.len() > 1 {
                let prev_key = self.queue.get(current).map(TrackRef::provider_key);
                shuffle_slice(&mut self.queue);
                if prev_key.is_some()
                    && self.queue.first().map(TrackRef::provider_key) == prev_key
                {
                    self.queue.swap(0, 1);
                }
            }
            0
        } else {
            self.playback_generation = self.playback_generation.wrapping_add(1);
            self.player.status = PlaybackStatus::Stopped;
            self.effects.push(AppEffect::Stop);
            return;
        };

        self.set_queue_track(next);
    }

    fn previous_track(&mut self) {
        if self.queue.is_empty() {
            return;
        }
        if self.player.position_ms > 5_000 {
            self.player.position_ms = 0;
            self.effects.push(AppEffect::Seek(0));
            return;
        }
        let current = self.queue_index.unwrap_or(0);
        let previous = if current > 0 {
            current - 1
        } else if self.player.repeat == RepeatMode::All {
            self.queue.len() - 1
        } else {
            0
        };
        self.set_queue_track(previous);
    }

    fn set_queue_track(&mut self, index: usize) {
        self.playback_generation = self.playback_generation.wrapping_add(1);
        self.failed_cache_fallbacks.clear();
        self.queue_index = Some(index);
        self.now_playing = self.queue.get(index).cloned();
        self.player.position_ms = 0;
        self.player.buffered_ms = 0;
        self.player.duration_ms = self
            .now_playing
            .as_ref()
            .and_then(|t| t.duration_ms)
            .unwrap_or_default();
        self.player.status = PlaybackStatus::Buffering;
        self.queue_dirty = true;
        if let Some(track) = self.now_playing.clone() {
            self.effects.push(AppEffect::Play(Box::new(track)));
        }
    }

    fn handle_audio_event(&mut self, event: crate::audio::AudioEvent) {
        match event {
            crate::audio::AudioEvent::Buffering => {
                self.player.status = PlaybackStatus::Buffering;
                self.status_message.clear();
            }
            crate::audio::AudioEvent::Playing => {
                self.player.status = PlaybackStatus::Playing;
                self.status_message.clear();
                self.failed_cache_fallbacks.clear();
                self.consecutive_playback_failures = 0;
            }
            crate::audio::AudioEvent::Paused => self.player.status = PlaybackStatus::Paused,
            crate::audio::AudioEvent::Stopped => self.player.status = PlaybackStatus::Stopped,
            crate::audio::AudioEvent::Ended => self.next_track(false),
            crate::audio::AudioEvent::Failed(error)
            | crate::audio::AudioEvent::OutputFailed(error) => {
                let is_cache_err = error.contains("сбой локального кэша")
                    || error.contains("os error 2")
                    || error.contains("Не удается найти указанный файл")
                    || error.contains("кэш-файл не найден")
                    || error.contains("локальный кэш")
                    || error.contains("No such file or directory");

                if let Some(track) = self.now_playing.clone() {
                    let key = track.provider_key();
                    if is_cache_err && self.failed_cache_fallbacks.insert(key) {
                        crate::dlog!(
                            "[cache] локальный файл недоступен ({error}) — мгновенный онлайн-фоллбек без переключения трека"
                        );
                        crate::provider::cache::delete_cached_track(&track);
                        self.player.status = PlaybackStatus::Buffering;
                        self.playback_generation = self.playback_generation.wrapping_add(1);
                        self.effects
                            .push(AppEffect::PlayWithoutCache(Box::new(track)));
                        return;
                    }
                }

                self.player.status = PlaybackStatus::Error;
                self.status_message = format!("Аудио сломалось: {error}");
            }
        }
    }
}

// ── GUI-методы ──────────────────────────────────────────────────────────────

impl App {
    pub fn gui_play_tracks(&mut self, mut tracks: Vec<TrackRef>, start: usize) -> bool {
        if tracks.is_empty() {
            return false;
        }
        let index = start.min(tracks.len() - 1);
        if self.player.shuffle {
            self.unshuffled_queue = Some(tracks.clone());
            let selected = tracks.remove(index);
            shuffle_slice(&mut tracks);
            tracks.insert(0, selected);
            self.queue = tracks;
            self.queue_index = Some(0);
        } else {
            self.unshuffled_queue = None;
            self.queue = tracks;
            self.queue_index = Some(index);
        }
        let track = self.queue[self.queue_index.unwrap()].clone();
        self.playback_generation = self.playback_generation.wrapping_add(1);
        self.failed_cache_fallbacks.clear();
        self.now_playing = Some(track.clone());
        self.player.position_ms = 0;
        self.player.buffered_ms = 0;
        self.player.duration_ms = track.duration_ms.unwrap_or_default();
        self.player.status = PlaybackStatus::Buffering;
        self.queue_dirty = true;
        self.effects.push(AppEffect::Play(Box::new(track)));
        true
    }

    pub fn gui_play_queue_index(&mut self, index: usize) -> bool {
        if self.queue.is_empty() || index >= self.queue.len() {
            return false;
        }
        self.queue_index = Some(index);
        let track = self.queue[index].clone();
        self.playback_generation = self.playback_generation.wrapping_add(1);
        self.failed_cache_fallbacks.clear();
        self.now_playing = Some(track.clone());
        self.player.position_ms = 0;
        self.player.buffered_ms = 0;
        self.player.duration_ms = track.duration_ms.unwrap_or_default();
        self.player.status = PlaybackStatus::Buffering;
        self.queue_dirty = true;
        self.effects.push(AppEffect::Play(Box::new(track)));
        true
    }

    pub fn gui_toggle_like_track(&mut self, track: &TrackRef) -> bool {
        let key = track.provider_key();
        let liked = !self
            .library
            .iter()
            .any(|current| current.provider_key() == key);
        if liked {
            self.library.insert(0, track.clone());
        } else {
            self.library.retain(|current| current.provider_key() != key);
        }
        self.effects.push(AppEffect::SetLiked {
            track: Box::new(track.clone()),
            liked,
        });
        liked
    }

    pub fn gui_seek_to(&mut self, position_ms: u64) {
        let clamped = if self.player.duration_ms > 0 {
            position_ms.min(self.player.duration_ms)
        } else {
            position_ms
        };
        self.player.position_ms = clamped;
        self.effects.push(AppEffect::Seek(clamped));
    }

    pub fn gui_play_next(&mut self, track: TrackRef) {
        let index = self.queue_index.map(|i| i + 1).unwrap_or(self.queue.len());
        if let Some(orig) = &mut self.unshuffled_queue {
            let insert_at = self
                .now_playing
                .as_ref()
                .and_then(|now| orig.iter().position(|t| t.provider_key() == now.provider_key()))
                .map(|i| i + 1)
                .unwrap_or(orig.len());
            orig.insert(insert_at.min(orig.len()), track.clone());
        }
        self.queue.insert(index.min(self.queue.len()), track);
        self.queue_dirty = true;
    }

    pub fn gui_add_to_queue(&mut self, track: TrackRef) {
        self.control_queue_add(track);
    }

    pub fn gui_remove_from_queue(&mut self, index: usize) {
        if index < self.queue.len() {
            let removed = self.queue.remove(index);
            if let Some(orig) = &mut self.unshuffled_queue {
                let removed_key = removed.provider_key();
                if let Some(pos) = orig.iter().position(|t| t.provider_key() == removed_key) {
                    orig.remove(pos);
                }
            }
            self.queue_index = match self.queue_index {
                Some(current) if current == index => {
                    self.playback_generation = self.playback_generation.wrapping_add(1);
                    self.now_playing = None;
                    self.player.status = PlaybackStatus::Stopped;
                    self.effects.push(AppEffect::Stop);
                    None
                }
                Some(current) if current > index => Some(current - 1),
                Some(current) if self.queue.is_empty() => None,
                Some(current) => Some(current.min(self.queue.len() - 1)),
                None => None,
            };
            self.queue_dirty = true;
        }
    }

    pub fn gui_clear_history(&mut self) {
        self.home_tracks.clear();
    }

    /// Полностью сбрасывает пользовательское состояние сессии при выходе или смене аккаунта.
    pub fn gui_reset_session(&mut self) {
        self.playback_generation = self.playback_generation.wrapping_add(1);
        self.consecutive_playback_failures = 0;
        self.failed_cache_fallbacks.clear();
        self.library.clear();
        self.playlists.clear();
        self.home_tracks.clear();
        self.queue.clear();
        self.queue_index = None;
        self.now_playing = None;
        self.unshuffled_queue = None;
        self.player.status = PlaybackStatus::Stopped;
        self.player.position_ms = 0;
        self.player.buffered_ms = 0;
        self.player.duration_ms = 0;
        self.queue_dirty = false;
        self.playlists_dirty = false;
        self.effects.push(AppEffect::Stop);
    }

    pub fn gui_move_queue_item(&mut self, from: usize, to: usize) {
        if from >= self.queue.len() || to >= self.queue.len() || from == to {
            return;
        }
        let track = self.queue.remove(from);
        self.queue.insert(to, track);
        if let Some(current) = self.queue_index {
            self.queue_index = Some(match (from, current, to) {
                (_, _, _) if from == current => to,
                (_, _, _) if from < current && to >= current => current - 1,
                (_, _, _) if from > current && to <= current => current + 1,
                _ => current,
            });
        }
        self.queue_dirty = true;
    }

    pub fn gui_set_shuffle(&mut self, on: bool) {
        if self.player.shuffle == on {
            return;
        }
        self.player.shuffle = on;
        if on {
            if self.unshuffled_queue.is_none() {
                self.unshuffled_queue = Some(self.queue.clone());
            }
            if !self.queue.is_empty() {
                if let Some(current) = self.queue_index {
                    if current + 1 < self.queue.len() {
                        shuffle_slice(&mut self.queue[current + 1..]);
                    }
                } else {
                    shuffle_slice(&mut self.queue);
                }
            }
        } else if let Some(orig) = self.unshuffled_queue.take() {
            if let Some(now) = &self.now_playing {
                let key = now.provider_key();
                if let Some(orig_idx) = orig.iter().position(|t| t.provider_key() == key) {
                    self.queue = orig;
                    self.queue_index = Some(orig_idx);
                } else {
                    self.queue = orig;
                    self.queue_index = if self.queue.is_empty() {
                        None
                    } else {
                        self.queue_index.map(|i| i.min(self.queue.len() - 1))
                    };
                }
            } else {
                self.queue = orig;
                self.queue_index = if self.queue.is_empty() {
                    None
                } else {
                    self.queue_index.map(|i| i.min(self.queue.len() - 1))
                };
            }
        }
        self.queue_dirty = true;
    }

    pub fn gui_apply_smart_shuffle(&mut self, mut recommendations: Vec<TrackRef>) -> Vec<TrackRef> {
        if self.unshuffled_queue.is_none() {
            self.unshuffled_queue = Some(self.queue.clone());
        }

        if let Some(current) = self.queue_index {
            if current + 1 < self.queue.len() {
                shuffle_slice(&mut self.queue[current + 1..]);

                for r in &mut recommendations {
                    r.origin = crate::model::TrackOrigin::SmartShuffle;
                }

                let unplayed = self.queue[current + 1..].to_vec();
                let shuffle_res = crate::wave::SmartShuffleInterleaver::interleave(
                    &unplayed,
                    &recommendations,
                    2,
                );

                self.queue.truncate(current + 1);
                self.queue.extend(shuffle_res.interleaved_queue);
            }
        }
        self.queue_dirty = true;
        self.queue.clone()
    }

    pub fn gui_set_repeat(&mut self, mode: RepeatMode) {
        if self.player.repeat != mode {
            self.player.repeat = mode;
            self.queue_dirty = true;
        }
    }

    pub fn gui_play_playlist(&mut self, id: uuid::Uuid) -> bool {
        let Some(playlist) = self.playlists.iter().find(|item| item.id == id) else {
            return false;
        };
        self.gui_play_tracks(playlist.tracks.clone(), 0)
    }

    pub fn gui_create_playlist(&mut self, title: String) -> uuid::Uuid {
        let playlist = Playlist::new(title, now_ms());
        let id = playlist.id;
        self.playlists.insert(0, playlist);
        self.playlists_dirty = true;
        id
    }

    pub fn gui_rename_playlist(&mut self, id: uuid::Uuid, title: String) {
        if let Some(playlist) = self.playlists.iter_mut().find(|item| item.id == id) {
            if playlist.is_album {
                return;
            }
            playlist.title = title;
            playlist.updated_at_ms = now_ms();
            self.playlists_dirty = true;
        }
    }

    pub fn gui_set_playlist_description(&mut self, id: uuid::Uuid, description: String) {
        if let Some(playlist) = self.playlists.iter_mut().find(|item| item.id == id) {
            if playlist.is_album {
                return;
            }
            playlist.description = description;
            playlist.updated_at_ms = now_ms();
            self.playlists_dirty = true;
        }
    }

    pub fn gui_delete_playlist(&mut self, id: uuid::Uuid) {
        self.playlists.retain(|item| item.id != id);
        self.playlists_dirty = true;
    }

    pub fn gui_set_playlist_cover(&mut self, id: uuid::Uuid, cover_url: Option<url::Url>) {
        if let Some(playlist) = self.playlists.iter_mut().find(|item| item.id == id) {
            if playlist.is_album {
                return;
            }
            playlist.cover_url = cover_url;
            playlist.updated_at_ms = now_ms();
            self.playlists_dirty = true;
        }
    }

    pub fn gui_add_to_playlist(&mut self, id: uuid::Uuid, track: TrackRef) -> bool {
        if let Some(playlist) = self.playlists.iter_mut().find(|item| item.id == id) {
            if playlist.push_unique(track) {
                playlist.updated_at_ms = now_ms();
                self.playlists_dirty = true;
                return true;
            }
        }
        false
    }

    pub fn gui_remove_from_playlist(&mut self, id: uuid::Uuid, index: usize) {
        if let Some(playlist) = self.playlists.iter_mut().find(|item| item.id == id)
            && index < playlist.tracks.len()
        {
            playlist.tracks.remove(index);
            playlist.updated_at_ms = now_ms();
            self.playlists_dirty = true;
        }
    }

    pub fn gui_reorder_playlist(&mut self, id: uuid::Uuid, from: usize, to: usize) {
        if let Some(playlist) = self.playlists.iter_mut().find(|item| item.id == id)
            && from < playlist.tracks.len()
            && to < playlist.tracks.len()
            && from != to
        {
            let track = playlist.tracks.remove(from);
            playlist.tracks.insert(to, track);
            playlist.updated_at_ms = now_ms();
            self.playlists_dirty = true;
        }
    }

    pub fn gui_search(&mut self, query: String, provider: SearchProvider, immediate: bool) {
        self.effects.push(AppEffect::Search {
            query,
            provider,
            immediate,
        });
    }

    pub fn gui_dispatch(&mut self, effect: AppEffect) {
        self.effects.push(effect);
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis().min(i64::MAX as u128) as i64)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::AppConfig,
        effect::AppEffect,
        model::{PlaybackCapability, ProviderKind},
    };
    use url::Url;

    fn test_track() -> TrackRef {
        TrackRef {
            provider: ProviderKind::SoundCloud,
            id: "test".to_string(),
            title: "Test Track".to_string(),
            artists: vec!["Test Artist".to_string()],
            duration_ms: Some(180_000),
            artwork_url: None,
            web_url: Url::parse("https://soundcloud.com/test/track").unwrap(),
            capability: PlaybackCapability::Full,
            genres: Vec::new(),
            explicit: false,
            drm: false,
            isrc: None,
            origin: crate::model::TrackOrigin::Original,
            album_url: None,
            album_title: None,
        }
    }

    fn test_app() -> (tempfile::TempDir, App) {
        let temp = tempfile::tempdir().unwrap();
        let storage = crate::storage::Storage::new(temp.path().join("db.sqlite3"));
        storage.initialize().unwrap();
        let app = App::load(&storage, &AppConfig::default()).unwrap();
        (temp, app)
    }

    #[test]
    fn queue_roundtrip_works() {
        let (_temp, mut app) = test_app();
        let track = test_track();
        app.control_play(track.clone());
        assert_eq!(app.queue, vec![track.clone()]);
        assert_eq!(app.queue_index, Some(0));
        assert_eq!(app.now_playing, Some(track.clone()));
        assert_eq!(app.take_effects(), vec![AppEffect::Play(Box::new(track))]);
    }

    #[test]
    fn toggle_like_adds_and_removes_from_library() {
        let (_temp, mut app) = test_app();
        let track = test_track();
        assert!(app.gui_toggle_like_track(&track));
        assert_eq!(app.library, vec![track.clone()]);
        assert!(!app.gui_toggle_like_track(&track));
        assert!(app.library.is_empty());
    }

    #[test]
    fn play_playlist_sets_queue_and_returns_true() {
        let (_temp, mut app) = test_app();
        let pl = Playlist::new("Test", 1);
        let id = pl.id;
        let track = test_track();
        app.playlists.push(pl);
        app.gui_add_to_playlist(id, track.clone());
        assert!(app.gui_play_playlist(id));
        assert_eq!(app.now_playing, Some(track));
    }

    #[test]
    fn audio_progress_clamps_to_duration() {
        let (_temp, mut app) = test_app();
        app.player.duration_ms = 100_000;
        app.handle(Action::AudioProgress {
            generation: app.playback_generation,
            position_ms: 200_000,
            buffered_ms: 50_000,
            duration_ms: 0,
        });
        assert_eq!(app.player.position_ms, 100_000);
        assert_eq!(app.player.buffered_ms, 50_000);
    }

    #[test]
    fn stale_progress_from_previous_track_ignored() {
        let (_temp, mut app) = test_app();
        let mut track_a = test_track();
        track_a.id = "track_a".to_string();
        track_a.duration_ms = Some(150_000);

        let mut track_b = test_track();
        track_b.id = "track_b".to_string();
        track_b.duration_ms = Some(240_000);

        app.control_play(track_a);
        let gen_a = app.playback_generation;
        let _ = app.take_effects();

        app.control_play(track_b.clone());
        let gen_b = app.playback_generation;
        assert_ne!(gen_a, gen_b);
        let _ = app.take_effects();

        // Устаревшее событие прогресса от трека A с duration = 10000ms
        app.handle(Action::AudioProgress {
            generation: gen_a,
            position_ms: 50_000,
            buffered_ms: 60_000,
            duration_ms: 10_000,
        });

        // Длительность и позиция трека B не должны были быть повреждены старым событием
        assert_eq!(app.player.duration_ms, 240_000);
        assert_eq!(app.player.position_ms, 0);

        // Актуальное событие поколения B применяется корректно
        app.handle(Action::AudioProgress {
            generation: gen_b,
            position_ms: 15_000,
            buffered_ms: 30_000,
            duration_ms: 240_000,
        });
        assert_eq!(app.player.position_ms, 15_000);
        assert_eq!(app.player.buffered_ms, 30_000);
    }

    #[test]
    fn local_cache_failure_triggers_seamless_online_fallback_without_skipping() {
        let (_temp, mut app) = test_app();
        let mut track_a = test_track();
        track_a.id = "track_a".to_string();

        let mut track_b = test_track();
        track_b.id = "track_b".to_string();

        // Заполняем очередь двумя треками [A, B] и включаем трек A
        app.gui_play_tracks(vec![track_a.clone(), track_b.clone()], 0);
        assert_eq!(app.queue_index, Some(0));
        assert_eq!(
            app.now_playing.as_ref().map(|t| t.id.as_str()),
            Some("track_a")
        );
        let _ = app.take_effects();

        // Имитируем сбой открытия локального кэш-файла
        app.handle(Action::Audio(crate::audio::AudioEvent::Failed(
            "локальный кэш-файл не найден: Не удается найти указанный файл. (os error 2)"
                .to_string(),
        )));

        // КРИТИЧНО: очередь НЕ должна была перескочить на трек B!
        assert_eq!(app.queue_index, Some(0));
        assert_eq!(
            app.now_playing.as_ref().map(|t| t.id.as_str()),
            Some("track_a")
        );
        assert_eq!(app.player.status, PlaybackStatus::Buffering);

        // Должен быть порожден эффект PlayWithoutCache для трека A
        let effects = app.take_effects();
        assert_eq!(
            effects,
            vec![AppEffect::PlayWithoutCache(Box::new(track_a.clone()))]
        );

        // Если повторный онлайн-запуск тоже окончательно падает,
        // то бесконечный цикл не возникает — статус переходит в Error без перескока очереди
        app.handle(Action::Audio(crate::audio::AudioEvent::Failed(
            "сбой локального кэша: сеть недоступна".to_string(),
        )));
        assert_eq!(app.player.status, PlaybackStatus::Error);
        assert_eq!(app.queue_index, Some(0));
        assert_eq!(
            app.now_playing.as_ref().map(|t| t.id.as_str()),
            Some("track_a")
        );
    }

    #[test]
    fn fast_track_switch_prevents_stale_fallback_race() {
        let (_temp, mut app) = test_app();
        let mut track_a = test_track();
        track_a.id = "track_a".to_string();

        let mut track_b = test_track();
        track_b.id = "track_b".to_string();

        // Пользователь нажал A, а затем сразу B
        app.control_play(track_a);
        let _ = app.take_effects();

        app.control_play(track_b.clone());
        let _ = app.take_effects();

        assert_eq!(
            app.now_playing.as_ref().map(|t| t.id.as_str()),
            Some("track_b")
        );

        // Успешный старт трека B очищает состояния fallback
        app.handle(Action::Audio(crate::audio::AudioEvent::Playing));
        assert_eq!(app.player.status, PlaybackStatus::Playing);
        assert_eq!(
            app.now_playing.as_ref().map(|t| t.id.as_str()),
            Some("track_b")
        );
    }
}
