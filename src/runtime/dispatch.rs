use std::time::SystemTime;

use super::Runtime;
use crate::{action::Action, effect::AppEffect};

impl Runtime {
    pub fn dispatch(&mut self, effects: Vec<AppEffect>) -> Vec<Action> {
        let mut actions = Vec::new();
        for effect in effects {
            match effect {
                AppEffect::SetLiked { track, liked } => {
                    let result = self.set_liked(&track, liked);
                    if result.is_ok() {
                        let occurred_at_ms = SystemTime::now()
                            .duration_since(SystemTime::UNIX_EPOCH)
                            .map(|d| d.as_millis().min(i64::MAX as u128) as i64)
                            .unwrap_or_default();
                        let is_current_track = self.current_track.as_ref().is_some_and(|cur| {
                            cur.provider == track.provider && cur.id == track.id
                        });
                        let (context, wave_session_id, coll) = if is_current_track {
                            (
                                self.telemetry_tracker.context,
                                self.telemetry_tracker.wave_session_id.clone(),
                                self.telemetry_tracker.collection.as_ref(),
                            )
                        } else {
                            (crate::protocol::TelemetryContext::default(), None, None)
                        };
                        let (local_hour, day_of_week) =
                            super::playback::current_local_clock();
                        let event = crate::protocol::TelemetryEventPayload {
                            event_id: uuid::Uuid::new_v4().to_string(),
                            track: (*track).clone(),
                            outcome: if liked {
                                crate::protocol::TelemetryOutcome::Like
                            } else {
                                crate::protocol::TelemetryOutcome::Unlike
                            },
                            context,
                            active_played_ms: 0,
                            duration_ms: track.duration_ms,
                            occurred_at_ms,
                            wave_session_id,
                            context_playlist_id: coll.and_then(|c| c.playlist_id.clone()),
                            context_playlist_url: coll.and_then(|c| c.playlist_url.clone()),
                            context_playlist_title: coll.and_then(|c| c.title.clone()),
                            context_playlist_author: coll.and_then(|c| c.author.clone()),
                            context_playlist_cover: coll.and_then(|c| c.cover_url.clone()),
                            context_is_album: coll.map(|c| c.is_album),
                            impression_id: None,
                            local_hour: Some(local_hour),
                            day_of_week: Some(day_of_week),
                            skip_at_ms: None,
                        };
                        let storage = self.storage.clone();
                        let expected_gen = crate::session_guard::current_account_generation();
                        crate::storage::enqueue_persist_job(move || {
                            let _ = storage.enqueue_telemetry_if_gen(expected_gen, &event);
                        });
                    }
                    actions.push(Action::LikeSaved {
                        result,
                        track,
                        liked,
                    });
                }
                AppEffect::Play { track, generation } => {
                    self.start_playback_with_cache_flag(*track, generation, true, &mut actions)
                }
                AppEffect::PlayWithoutCache { track, generation } => {
                    // Сначала освобождаем файловый дескриптор в AudioEngine, чтобы на Windows
                    // удаление битого локального кэша прошло успешно, и выносим удаление с диска
                    // в фоновый persist-воркер (не блокируя Mutex<GuiCore>).
                    if let Some(audio) = &self.audio {
                        audio.reset_for_generation(generation);
                    }
                    let corrupt_track = (*track).clone();
                    crate::storage::enqueue_persist_job(move || {
                        // Не спим на `vessel-persist`, если кэш-файла нет вообще;
                        // если файл есть, но ещё удерживается потоком декодера на Windows — делаем короткие повторы.
                        for attempt in 0..5 {
                            if crate::media::cache::cached_track_path(&corrupt_track).is_none() {
                                break;
                            }
                            if crate::media::cache::delete_cached_track(&corrupt_track) {
                                break;
                            }
                            if attempt + 1 < 5 {
                                std::thread::sleep(std::time::Duration::from_millis(60));
                            }
                        }
                    });
                    self.start_playback_with_cache_flag(*track, generation, false, &mut actions)
                }
                AppEffect::Pause => {
                    self.telemetry_tracker.on_paused();
                    if let Some(audio) = &self.audio {
                        audio.pause();
                    }
                }
                AppEffect::Resume => {
                    if let Some(audio) = &self.audio {
                        audio.resume();
                    }
                }
                AppEffect::Seek(position_ms) => {
                    if position_ms <= 5_000 {
                        self.record_manual_rewind_if_completed();
                    }
                    if let Some(audio) = &self.audio
                        && let Err(error) = audio.seek_to(position_ms)
                        && !error
                            .downcast_ref::<crate::audio::AudioError>()
                            .is_some_and(|e| e.kind == crate::audio::AudioErrorKind::NotPlaying)
                    {
                        // «Нечего мотать» (buffering/резолв нового трека) —
                        // не фейлим воспроизведение, просто игнорируем seek
                        self.record_current_with_error(false, true, true);
                        actions.push(Action::PlaybackFailed {
                            generation: self.playback_generation,
                            error: error.to_string(),
                        });
                    }
                }
                AppEffect::SetVolume(volume) => {
                    if let Some(audio) = &self.audio {
                        audio.set_volume(volume);
                    }
                }
                AppEffect::Stop { generation } => {
                    self.record_current(false, true);
                    self.cancel_playback(generation);
                    if let Some(audio) = &self.audio {
                        audio.stop_for_generation(generation);
                    }
                }
            }
        }
        actions
    }
}
