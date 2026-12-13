use super::{App, PlaybackStatus};
use crate::{
    action::Action,
    effect::AppEffect,
    model::RepeatMode,
    onboarding::OnboardingResult,
};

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
            Action::Audio(event) => self.handle_audio_event(event),
            Action::PlaybackSourceResolved {
                generation,
                is_cached,
            } => {
                if generation == self.playback_generation {
                    self.now_playing_is_cached = is_cached;
                }
            }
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
                        self.bump_playback_generation();
                        self.player.status = PlaybackStatus::Error;
                        self.effects.push(AppEffect::Stop);
                        return;
                    };
                    self.set_queue_track(next);
                } else {
                    self.consecutive_playback_failures = 0;
                    self.bump_playback_generation();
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
                        self.player.status = PlaybackStatus::Buffering;
                        self.bump_playback_generation();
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
