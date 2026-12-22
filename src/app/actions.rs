use super::{App, PlaybackStatus};
use crate::{action::Action, effect::AppEffect, model::RepeatMode};

impl App {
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
                            let generation = self.bump_playback_generation();
                            self.player.position_ms = 0;
                            self.player.buffered_ms = 0;
                            (
                                PlaybackStatus::Buffering,
                                AppEffect::Play {
                                    track: Box::new(track),
                                    generation,
                                },
                            )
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
                let raw = (self.player.position_ms as i64)
                    .saturating_add(delta)
                    .max(0) as u64;
                self.player.position_ms = if self.player.duration_ms > 0 {
                    raw.min(self.player.duration_ms)
                } else {
                    raw
                };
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
                    // Флаг локального кэша приходит из runtime после разрешения источника, без fs::metadata на каждый тик
                    let decoded_is_truth = self.now_playing_is_cached
                        || self
                            .now_playing
                            .as_ref()
                            .is_some_and(|track| track.provider == crate::model::ProviderKind::Local);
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
            Action::Audio { generation, event } => {
                if generation == self.playback_generation
                    || matches!(&event, crate::audio::AudioEvent::OutputFailed(_))
                {
                    self.handle_audio_event(event);
                }
            }
            Action::PlaybackSourceResolved {
                generation,
                is_cached,
            } => {
                if generation == self.playback_generation {
                    self.now_playing_is_cached = is_cached;
                }
            }
            Action::TrackReplaced {
                generation,
                new_track,
            } => {
                if generation != self.playback_generation {
                    return;
                }
                let prev_key = self.now_playing.as_ref().map(|t| t.provider_key());
                self.now_playing = Some(new_track.clone());
                if let Some(idx) = self.queue_index {
                    if idx < self.queue.len() {
                        self.queue[idx] = new_track.clone();
                        self.queue_dirty = true;
                    }
                }
                if let Some(prev_k) = prev_key
                    && let Some(unshuf) = self.unshuffled_queue.as_mut()
                {
                    for item in unshuf.iter_mut() {
                        if item.provider_key() == prev_k {
                            *item = new_track.clone();
                            break;
                        }
                    }
                }
                if let Some(dur) = new_track.duration_ms {
                    self.player.duration_ms = dur;
                }
                self.consecutive_playback_failures = 0;
            }
            Action::PlaybackFailed { generation, error } => {
                if generation != self.playback_generation {
                    return;
                }
                self.handle_playback_failure(error);
            }
            Action::PlaybackNotice {
                generation,
                message,
            } => {
                // Некритичное предупреждение (клип-версия и т.п.) — только для активного поколения
                if generation == self.playback_generation {
                    self.status_message = message;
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
        }
    }

    pub(super) fn handle_audio_event(&mut self, event: crate::audio::AudioEvent) {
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
            crate::audio::AudioEvent::Failed(error) => {
                if error.is_local_cache() {
                    if let Some(track) = self.now_playing.clone()
                        && track.provider != crate::model::ProviderKind::Local
                        && self.failed_cache_fallbacks.insert(track.provider_key())
                    {
                        crate::dlog!(
                            "[cache] локальный файл недоступен ({error}) — мгновенный онлайн-фоллбек без переключения трека"
                        );
                        self.player.status = PlaybackStatus::Buffering;
                        let generation = self.bump_playback_generation();
                        self.effects.push(AppEffect::PlayWithoutCache {
                            track: Box::new(track),
                            generation,
                        });
                        return;
                    }
                    self.player.status = PlaybackStatus::Error;
                    self.status_message = format!("Аудио сломалось: {error}");
                    return;
                }

                self.handle_playback_failure(format!("Аудио сломалось: {error}"));
            }
            crate::audio::AudioEvent::OutputFailed(error) => {
                self.player.status = PlaybackStatus::Error;
                self.status_message = format!("Аудио сломалось: {error}");
            }
        }
    }

    fn handle_playback_failure(&mut self, error: String) {
        self.status_message = error;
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
                let generation = self.bump_playback_generation();
                self.player.status = PlaybackStatus::Error;
                self.effects.push(AppEffect::Stop { generation });
                return;
            };
            self.start_track_at(next, false);
        } else {
            self.consecutive_playback_failures = 0;
            let generation = self.bump_playback_generation();
            self.player.status = PlaybackStatus::Error;
            self.effects.push(AppEffect::Stop { generation });
        }
    }
}
