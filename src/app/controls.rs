use super::{App, PlaybackStatus};
use crate::{
    effect::AppEffect,
    model::{RepeatMode, TrackRef},
    util::shuffle_slice,
};

impl App {
    pub fn control_play(&mut self, track: TrackRef) {
        self.bump_playback_generation();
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
        self.bump_playback_generation();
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
        self.bump_playback_generation();
        self.player.status = PlaybackStatus::Stopped;
        self.effects.push(AppEffect::Stop);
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
            self.bump_playback_generation();
            self.player.status = PlaybackStatus::Stopped;
            self.effects.push(AppEffect::Stop);
            return;
        };

        self.set_queue_track(next);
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
        self.set_queue_track(previous);
    }

    pub(super) fn set_queue_track(&mut self, index: usize) {
        self.bump_playback_generation();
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
}
