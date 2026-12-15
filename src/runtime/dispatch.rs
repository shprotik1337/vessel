use std::time::SystemTime;

use super::{
    Runtime,
    onboarding::{spawn_soundcloud_probe, spawn_zapret_apply, spawn_zapret_plan},
};
use crate::{action::Action, audio::AudioEngine, effect::AppEffect};

impl Runtime {
    pub fn dispatch(&mut self, effects: Vec<AppEffect>) -> Vec<Action> {
        let mut actions = Vec::new();
        for effect in effects {
            match effect {
                AppEffect::Search {
                    query,
                    provider,
                    immediate,
                } => self.start_search(query, provider, immediate, &mut actions),
                AppEffect::ControlSearch { query, provider } => {
                    self.start_control_search(query, provider)
                }
                AppEffect::GenerateWave => self.start_wave(&mut actions),
                AppEffect::ControlWave => self.start_control_wave(&mut actions),
                AppEffect::SetLiked { track, liked } => {
                    let result = self.set_liked(&track, liked);
                    if result.is_ok() {
                        let occurred_at_ms = SystemTime::now()
                            .duration_since(SystemTime::UNIX_EPOCH)
                            .map(|d| d.as_millis().min(i64::MAX as u128) as i64)
                            .unwrap_or_default();
                        let coll = self.telemetry_tracker.collection.as_ref();
                        let event = crate::protocol::TelemetryEventPayload {
                            event_id: uuid::Uuid::new_v4().to_string(),
                            track: (*track).clone(),
                            outcome: if liked {
                                crate::protocol::TelemetryOutcome::Like
                            } else {
                                crate::protocol::TelemetryOutcome::Unlike
                            },
                            context: self.telemetry_tracker.context,
                            active_played_ms: 0,
                            duration_ms: track.duration_ms,
                            occurred_at_ms,
                            wave_session_id: self.telemetry_tracker.wave_session_id.clone(),
                            context_playlist_id: coll.and_then(|c| c.playlist_id.clone()),
                            context_playlist_url: coll.and_then(|c| c.playlist_url.clone()),
                            context_playlist_title: coll.and_then(|c| c.title.clone()),
                            context_playlist_author: coll.and_then(|c| c.author.clone()),
                            context_playlist_cover: coll.and_then(|c| c.cover_url.clone()),
                            context_is_album: coll.map(|c| c.is_album),
                        };
                        let storage = self.storage.clone();
                        std::thread::spawn(move || {
                            let _ = storage.enqueue_telemetry(&event);
                        });
                    }
                    actions.push(Action::LikeSaved {
                        result,
                        track,
                        liked,
                    });
                }
                AppEffect::ImportPlaylist(source) => self.start_import(source),
                AppEffect::SaveCredential { kind, value } => {
                    actions.push(Action::CredentialSaved {
                        kind,
                        result: self.save_credential(kind, &value),
                    });
                }
                AppEffect::ProbeSoundCloud => {
                    self.start_onboarding_task(|sender, generation| {
                        spawn_soundcloud_probe(sender, generation)
                    });
                }
                AppEffect::PlanZapret(path) => {
                    self.start_onboarding_task(|sender, generation| {
                        spawn_zapret_plan(sender, generation, path)
                    });
                }
                AppEffect::ApplyZapret(plan) => {
                    self.start_onboarding_task(|sender, generation| {
                        spawn_zapret_apply(sender, generation, *plan)
                    });
                }
                AppEffect::SelectAudioOutput {
                    output,
                    volume_percent,
                } => match AudioEngine::new(output.as_deref(), volume_percent) {
                    Ok(audio) => {
                        if let Some(prev) = &self.audio {
                            audio.copy_effects_from(prev);
                        }
                        let name = audio.status().output_name;
                        self.audio = Some(audio);
                        self.last_audio_status = None;
                        actions.push(Action::AudioOutputChanged(Ok(name)));
                    }
                    Err(error) => {
                        actions.push(Action::AudioOutputChanged(Err(error.to_string())));
                    }
                },
                AppEffect::Play(track) => {
                    self.start_playback_with_cache_flag(*track, true, &mut actions)
                }
                AppEffect::PlayWithoutCache(track) => {
                    crate::provider::cache::delete_cached_track(&track);
                    self.start_playback_with_cache_flag(*track, false, &mut actions)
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
                            .to_string()
                            .contains("сейчас ничего не воспроизводится")
                    {
                        // «Нечего мотать» ( buffering/резолв нового трека) —
                        // не фейлим воспроизведение, просто игнорируем seek
                        actions.push(Action::PlaybackFailed(error.to_string()));
                    }
                }
                AppEffect::SetVolume(volume) => {
                    if let Some(audio) = &self.audio {
                        audio.set_volume(volume);
                    }
                }
                AppEffect::Stop => {
                    self.record_current(false, true);
                    self.cancel_playback();
                    if let Some(audio) = &self.audio {
                        audio.stop();
                    }
                }
            }
        }
        actions
    }
}
