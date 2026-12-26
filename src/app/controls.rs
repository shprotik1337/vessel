use super::{App, PlaybackStatus};
use crate::{
    effect::AppEffect,
    model::{RepeatMode, TrackRef},
    util::shuffle_slice,
};

impl App {
    pub fn control_play(&mut self, track: TrackRef) {
        let index = if let Some(index) = self
            .queue
            .iter()
            .position(|current| current.provider_key() == track.provider_key())
        {
            index
        } else {
            self.queue.push(track.clone());
            if let Some(orig) = &mut self.unshuffled_queue {
                orig.push(track);
            }
            self.queue.len() - 1
        };
        self.start_track_at(index, true);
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
        let generation = self.bump_playback_generation();
        self.queue.clear();
        self.cleared_unshuffled_queue = self.unshuffled_queue.take();
        self.queue_index = None;
        self.now_playing = None;
        self.player.status = PlaybackStatus::Stopped;
        self.queue_dirty = true;
        self.effects.push(AppEffect::Stop { generation });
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
            let generation = self.bump_playback_generation();
            self.player.position_ms = 0;
            self.player.buffered_ms = 0;
            self.player.status = PlaybackStatus::Buffering;
            self.effects.push(AppEffect::Play {
                track: Box::new(track),
                generation,
            });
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
        let generation = self.bump_playback_generation();
        self.player.status = PlaybackStatus::Stopped;
        self.effects.push(AppEffect::Stop { generation });
    }

    // ── Управление очередью ────────────────────────────────────────────────

    pub(super) fn next_track(&mut self, manual: bool) {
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
            let generation = self.bump_playback_generation();
            self.player.status = PlaybackStatus::Stopped;
            self.effects.push(AppEffect::Stop { generation });
            return;
        };

        self.start_track_at(next, true);
    }

    pub(super) fn previous_track(&mut self) {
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
        self.start_track_at(previous, true);
    }

    /// Единая точка запуска трека из очереди: обновляет `generation`, состояние плеера,
    /// сбрасывает `failed_cache_fallbacks` (и `consecutive_playback_failures` при ручном запуске).
    pub(super) fn start_track_at(&mut self, index: usize, reset_failures: bool) {
        let Some(track) = self.queue.get(index).cloned() else {
            return;
        };
        let generation = self.bump_playback_generation();
        self.failed_cache_fallbacks.clear();
        if reset_failures {
            self.consecutive_playback_failures = 0;
        }
        self.queue_index = Some(index);
        self.player.position_ms = 0;
        self.player.buffered_ms = 0;
        self.player.duration_ms = track.duration_ms.unwrap_or_default();
        self.now_playing = Some(track.clone());
        self.player.status = PlaybackStatus::Buffering;
        self.queue_dirty = true;
        self.effects.push(AppEffect::Play {
            track: Box::new(track),
            generation,
        });
    }
}
