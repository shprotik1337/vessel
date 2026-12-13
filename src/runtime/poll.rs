use std::time::{Duration, SystemTime};

use super::{Runtime, message::RuntimeMessage};
use crate::{action::Action, storage::HistoryEntry};

impl Runtime {
    pub fn poll_actions(&mut self) -> Vec<Action> {
        let mut actions = Vec::new();
        while let Ok(message) = self.receiver.try_recv() {
            match message {
                RuntimeMessage::SearchFinished {
                    generation,
                    query,
                    tracks,
                    failures,
                } if generation == self.search_generation => {
                    actions.push(Action::SearchFinished {
                        query,
                        tracks,
                        failures,
                    });
                }
                RuntimeMessage::ControlSearchFinished {
                    generation,
                    tracks,
                    failures,
                } if generation == self.control_search_generation => {
                    actions.push(Action::ControlSearchFinished { tracks, failures });
                }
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
                        actions.push(Action::PlaybackNotice(notice));
                    }
                    if let Some(replaced) = replaced_track {
                        actions.push(Action::TrackReplaced {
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
                                let _ = crate::provider::cache::download_track_to_cache(
                                    &cache_track,
                                    &cache_source,
                                )
                                .await;
                            }));
                        }
                        audio.play(source);
                    } else {
                        actions.push(Action::PlaybackFailed(
                            "в системе не найден аудиовыход".to_string(),
                        ));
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
                        audio.play_at(source, resume_ms);
                    }
                }
                RuntimeMessage::PlaybackNotice { generation, message }
                    if generation == self.playback_generation =>
                {
                    actions.push(Action::PlaybackNotice(message));
                }
                RuntimeMessage::PlaybackFailed { generation, error }
                    if generation == self.playback_generation =>
                {
                    crate::dlog!(
                        "[Playback][{}] playback failed: {error}",
                        self.playback_session_id
                    );
                    self.current_track = None;
                    self.current_track_started = false;
                    actions.push(Action::PlaybackFailed(error));
                }
                RuntimeMessage::WaveFinished {
                    generation,
                    tracks,
                    failures,
                } if generation == self.wave_generation => {
                    actions.push(Action::WaveFinished { tracks, failures });
                }
                RuntimeMessage::ControlWaveFinished {
                    generation,
                    tracks,
                    failures,
                } if generation == self.control_wave_generation => {
                    actions.push(Action::ControlWaveFinished { tracks, failures });
                }
                RuntimeMessage::PlaylistImported { generation, result }
                    if generation == self.import_generation =>
                {
                    actions.push(Action::PlaylistImported(result));
                }
                RuntimeMessage::SoundCloudChecked { generation, access }
                    if generation == self.onboarding_generation =>
                {
                    actions.push(Action::SoundCloudChecked(access));
                }
                RuntimeMessage::ZapretPlanned { generation, result }
                    if generation == self.onboarding_generation =>
                {
                    actions.push(Action::ZapretPlanned(result));
                }
                RuntimeMessage::ZapretApplied { generation, result }
                    if generation == self.onboarding_generation =>
                {
                    actions.push(Action::ZapretApplied(result));
                }
                // Устаревшие playback-результаты не имеют права менять
                // состояние нового воспроизведения — только лог
                RuntimeMessage::PlaybackReady { generation, .. }
                | RuntimeMessage::PlaybackRecovered { generation, .. }
                | RuntimeMessage::PlaybackFailed { generation, .. } => {
                    crate::dlog!(
                        "[Playback][{}] stale session result ignored (gen {generation})",
                        self.playback_session_id
                    );
                }
                _ => {}
            }
        }
        let mut audio_events = Vec::new();
        if let Some(audio) = &self.audio {
            while let Some(event) = audio.try_event() {
                audio_events.push(event);
            }
            let status = audio.status();
            if self.last_audio_status.as_ref() != Some(&status) {
                actions.push(Action::AudioProgress {
                    generation: self.playback_generation,
                    position_ms: status.position_ms,
                    buffered_ms: status.buffered_ms,
                    duration_ms: status.duration_ms,
                });
                self.last_audio_status = Some(status);
            }
        }
        for event in audio_events {
            match &event {
                crate::audio::AudioEvent::Playing => {
                    self.telemetry_tracker.on_playing();
                    if !self.current_track_started && self.current_track.is_some() {
                        let played_at = SystemTime::now()
                            .duration_since(SystemTime::UNIX_EPOCH)
                            .map(|d| d.as_millis() as i64)
                            .unwrap_or_default();
                        let storage = self.storage.clone();
                        let track = self.current_track.clone().unwrap();
                        std::thread::spawn(move || {
                            if let Err(error) = storage.record_history(&HistoryEntry {
                                track,
                                played_at_ms: played_at,
                                completed: false,
                                skipped: false,
                            }) {
                                crate::dlog!("[vessel] record_history error: {error}");
                            }
                        });
                    }
                    self.current_track_started = true;
                }
                crate::audio::AudioEvent::Paused => {
                    self.telemetry_tracker.on_paused();
                }
                crate::audio::AudioEvent::Ended => self.record_current_with_error(true, false, false),
                crate::audio::AudioEvent::Failed(err_msg) => {
                    if self.try_recover_expired_stream(err_msg) {
                        actions.push(Action::Audio(crate::audio::AudioEvent::Buffering));
                        continue;
                    }
                    self.record_current_with_error(false, true, true);
                }
                crate::audio::AudioEvent::OutputFailed(_) => {
                    self.record_current_with_error(false, true, true);
                }
                _ => {}
            }
            actions.push(Action::Audio(event));
        }
        actions
    }
}
