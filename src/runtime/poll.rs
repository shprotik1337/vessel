use std::time::{Duration, SystemTime};

use super::{Runtime, message::RuntimeMessage};
use crate::{action::Action, storage::HistoryEntry};

impl Runtime {
    pub fn poll_actions(&mut self) -> Vec<Action> {
        let mut actions = Vec::new();
        while let Ok(message) = self.receiver.try_recv() {
            match message {
                RuntimeMessage::PlaybackReady {
                    generation,
                    source,
                    video_only_notice,
                    replaced_track,
                } if generation == self.playback_generation => {
                    crate::dlog!(
                        "[Playback][{}] playback started (gen {generation})",
                        self.playback_session_id
                    );
                    self.last_audio_status = None;
                    actions.push(Action::PlaybackSourceResolved {
                        generation,
                        is_cached: source.url.scheme() == "file",
                    });
                    if let Some(replaced) = &replaced_track {
                        self.current_track = Some(replaced.clone());
                    }
                    if let Some(notice) = video_only_notice {
                        actions.push(Action::PlaybackNotice {
                            generation,
                            message: notice,
                        });
                    }
                    if let Some(replaced) = replaced_track {
                        actions.push(Action::TrackReplaced {
                            generation,
                            new_track: replaced,
                        });
                    }
                    if let Some(audio) = &self.audio {
                        if self.config.auto_cache
                            && source.url.scheme() != "file"
                            && let Some(cache_track) = self.current_track.clone()
                        {
                            if let Some(old) = self.auto_cache_task.take() {
                                old.abort();
                            }
                            let cache_source = source.clone();
                            self.auto_cache_task = Some(tokio::spawn(async move {
                                // Даём прелоадеру плеера 3 сек на буферизацию без гонки за RelayLimiter.
                                tokio::time::sleep(Duration::from_secs(3)).await;
                                let _ = crate::media::cache::download_track_to_cache(
                                    &cache_track,
                                    &cache_source,
                                )
                                .await;
                            }));
                        }
                        audio.play_for_generation(generation, source);
                    } else {
                        actions.push(Action::PlaybackFailed {
                            generation,
                            error: "в системе не найден аудиовыход".to_string(),
                        });
                    }
                }
                RuntimeMessage::PlaybackRecovered {
                    generation,
                    source,
                    resume_ms,
                } if generation == self.playback_generation => {
                    crate::dlog!(
                        "[Playback][{}] stream recovered — resuming at {}ms",
                        self.playback_session_id,
                        resume_ms
                    );
                    if let Some(audio) = &self.audio {
                        audio.play_at_for_generation(generation, source, resume_ms);
                    }
                }
                RuntimeMessage::PlaybackNotice { generation, message }
                    if generation == self.playback_generation =>
                {
                    actions.push(Action::PlaybackNotice { generation, message });
                }
                RuntimeMessage::PlaybackFailed { generation, error }
                    if generation == self.playback_generation =>
                {
                    crate::dlog!(
                        "[Playback][{}] playback failed: {error}",
                        self.playback_session_id
                    );
                    self.record_current_with_error(false, true, true);
                    self.current_track = None;
                    self.current_track_started = false;
                    actions.push(Action::PlaybackFailed { generation, error });
                }
                // Устаревшие playback-результаты не имеют права менять
                // состояние нового воспроизведения — только лог
                RuntimeMessage::PlaybackReady { generation, .. }
                | RuntimeMessage::PlaybackRecovered { generation, .. }
                | RuntimeMessage::PlaybackNotice { generation, .. }
                | RuntimeMessage::PlaybackFailed { generation, .. } => {
                    crate::dlog!(
                        "[Playback][{}] stale session result ignored (gen {generation})",
                        self.playback_session_id
                    );
                }
            }
        }
        let mut audio_events = Vec::new();
        if let Some(audio) = &self.audio {
            while let Some((ev_pb_gen, event)) = audio.try_event_with_playback_gen() {
                if ev_pb_gen == self.playback_generation || ev_pb_gen == u64::MAX {
                    audio_events.push((ev_pb_gen, event));
                }
            }
            let status = audio.status();
            if status.playback_generation == self.playback_generation
                && self.last_audio_status.as_ref() != Some(&status)
            {
                actions.push(Action::AudioProgress {
                    generation: status.playback_generation,
                    position_ms: status.position_ms,
                    buffered_ms: status.buffered_ms,
                    duration_ms: status.duration_ms,
                });
                self.last_audio_status = Some(status);
            }
        }
        for (ev_pb_gen, event) in audio_events {
            match &event {
                crate::audio::AudioEvent::Playing => {
                    self.stream_recovery_attempts = 0;
                    self.telemetry_tracker.on_playing();
                    if !self.current_track_started
                        && let Some(track) = self.current_track.clone()
                    {
                        let played_at = SystemTime::now()
                            .duration_since(SystemTime::UNIX_EPOCH)
                            .map(|d| d.as_millis().min(i64::MAX as u128) as i64)
                            .unwrap_or_default();
                        self.current_track_started_at_ms = Some(played_at);
                        let storage = self.storage.clone();
                        let expected_gen = crate::session_guard::current_account_generation();
                        crate::storage::enqueue_persist_job(move || {
                            if let Err(error) = storage.record_history_if_gen(
                                expected_gen,
                                &HistoryEntry {
                                    track,
                                    played_at_ms: played_at,
                                    completed: false,
                                    skipped: false,
                                },
                            ) {
                                crate::dlog!("[vessel] record_history error: {error}");
                            }
                        });
                    }
                    self.current_track_started = true;
                }
                crate::audio::AudioEvent::Paused
                | crate::audio::AudioEvent::Buffering
                | crate::audio::AudioEvent::Stopped => {
                    self.telemetry_tracker.on_paused();
                }
                crate::audio::AudioEvent::Ended => self.record_current_with_error(true, false, false),
                crate::audio::AudioEvent::Failed(audio_err) => {
                    if self.try_recover_expired_stream(audio_err) {
                        self.telemetry_tracker.on_paused();
                        actions.push(Action::Audio {
                            generation: ev_pb_gen,
                            event: crate::audio::AudioEvent::Buffering,
                        });
                        continue;
                    }
                    let is_streaming_cache_fallback = audio_err.is_local_cache()
                        && self
                            .current_track
                            .as_ref()
                            .is_some_and(|t| t.provider != crate::model::ProviderKind::Local);
                    if is_streaming_cache_fallback {
                        // Не записываем ложный Error/skip: App сейчас прозрачно перезапустит трек онлайн.
                        self.telemetry_tracker.on_paused();
                    } else {
                        self.record_current_with_error(false, true, true);
                    }
                }
                crate::audio::AudioEvent::OutputFailed(_) => {
                    self.record_current_with_error(false, true, true);
                    if let Some(task) = self.playback_task.take() {
                        task.abort();
                    }
                    self.last_audio_status = None;
                    self.current_track = None;
                    self.current_track_started = false;
                    // Пытаемся автоматически восстановить CPAL-поток (с сохранением живой громкости,
                    // поколения воспроизведения и DSP/EQ-настроек), чтобы отключение наушников
                    // или сброс WASAPI не требовали перезапуска приложения.
                    let live_vol = self
                        .audio
                        .as_ref()
                        .map(|a| a.status().volume_percent)
                        .unwrap_or(self.config.volume_percent);
                    let recovered = crate::audio::AudioEngine::new(
                        self.config.audio_output.as_deref(),
                        live_vol,
                    )
                    .or_else(|_| crate::audio::AudioEngine::new(None, live_vol));
                    match recovered {
                        Ok(new_audio) => {
                            if let Some(prev) = self.audio.as_ref() {
                                new_audio.copy_effects_from(prev);
                            }
                            // reset_for_generation синхронизирует поколение без эмиссии AudioEvent::Stopped,
                            // чтобы не перебить статус Error и текст ошибки на следующем тике.
                            new_audio.reset_for_generation(self.playback_generation);
                            crate::dlog!("[audio] CPAL output stream recovered after OutputFailed");
                            self.audio = Some(new_audio);
                        }
                        Err(err) => {
                            crate::dlog!("[audio] CPAL recovery failed after OutputFailed: {err}");
                            self.audio = None;
                        }
                    }
                }
            }
            actions.push(Action::Audio {
                generation: ev_pb_gen,
                event,
            });
        }
        actions
    }
}
