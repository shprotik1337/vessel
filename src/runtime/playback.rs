use std::{sync::Arc, time::SystemTime};

use tokio::{sync::mpsc::UnboundedSender, task::JoinHandle};

use crate::{
    action::Action,
    audio::equalizer::{EARS_BAND_COUNT, EarsBandParams},
    model::{ProviderKind, TrackRef},
    provider::MusicProvider,
    storage::HistoryEntry,
};

use super::{Runtime, message::RuntimeMessage, playback_resolver::PlaybackSourceKind};

pub(super) fn spawn_playback(
    provider: Arc<dyn MusicProvider>,
    sender: UnboundedSender<RuntimeMessage>,
    generation: u64,
    track: TrackRef,
    allow_cache: bool,
    auto_cache: bool,
    session: String,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        // 1. Единственная асинхронная проверка локального кэша (в `spawn_blocking`, без блокировки Tokio
        //    и без повторного вызова в Runtime/ServerProvider).
        if allow_cache
            && let Some(mut cached) = crate::media::cache::cached_source_async(track.clone()).await
        {
            if cached.duration_ms.is_none() {
                cached.duration_ms = track.duration_ms;
            }
            let _ = sender.send(RuntimeMessage::PlaybackReady {
                generation,
                source: cached,
                video_only_notice: None,
                replaced_track: None,
            });
            return;
        }

        // 2. Получаем поток от провайдера (allow_cache: false — кэш уже проверен выше один раз)
        let source_res = provider
            .playback_source_with_options(
                &track,
                crate::provider::PlaybackResolveOptions { allow_cache: false },
            )
            .await;
        let mut source = match source_res {
            Ok(s) => s,
            Err(error) => {
                crate::dlog!(
                    "[Playback][{session}] playback failed for {}: {error}",
                    track.provider.label()
                );
                let _ = sender.send(RuntimeMessage::PlaybackFailed {
                    generation,
                    error: error.to_string(),
                });
                return;
            }
        };
        if source.duration_ms.is_none() {
            source.duration_ms = track.duration_ms;
        }
        let _ = auto_cache;

        // 3. Отдаём источник воспроизведения для потокового стриминга (отменяемый auto_cache запускается в Runtime)
        let _ = sender.send(RuntimeMessage::PlaybackReady {
            generation,
            source,
            video_only_notice: None,
            replaced_track: None,
        });
    })
}

impl Runtime {
    /// Текущий источник аудио для Spotify-треков.
    pub fn spotify_playback_source(&self) -> PlaybackSourceKind {
        self.playback_source
    }

    /// Сменить источник аудио для Spotify-треков (сразу, без перезапуска).
    pub fn set_spotify_playback_source(&mut self, source: PlaybackSourceKind) {
        self.playback_source = source;
        self.config.spotify_playback_source = Some(source.as_str().to_string());
        self.reload_providers();
    }

    pub fn set_audio_crossfade(&self, duration_ms: u32) {
        if let Some(audio) = &self.audio {
            audio.set_crossfade(duration_ms);
        }
    }

    pub fn set_audio_agc(&self, enabled: bool) {
        if let Some(audio) = &self.audio {
            audio.set_agc(enabled);
        }
    }

    /// `None`, если аудиовыход недоступен; иначе частота дискретизации DSP.
    pub fn set_audio_equalizer(
        &self,
        enabled: bool,
        bands: &[EarsBandParams; EARS_BAND_COUNT],
    ) -> Option<u32> {
        self.audio
            .as_ref()
            .map(|audio| audio.set_equalizer(enabled, bands))
    }

    pub fn set_audio_preamp(&self, db: f32) {
        if let Some(audio) = &self.audio {
            audio.set_preamp(db);
        }
    }

    pub fn set_playback_speed(&self, rate: f32) {
        if let Some(audio) = &self.audio {
            audio.set_speed(rate);
        }
    }

    pub(super) fn start_playback_with_cache_flag(
        &mut self,
        track: TrackRef,
        generation: u64,
        allow_cache: bool,
        actions: &mut Vec<Action>,
    ) {
        self.record_current(false, true);
        self.telemetry_tracker.reset_track();
        self.cancel_playback(generation);

        // Session id для корреляции логов всего playback-пайплайна
        self.playback_session_id = format!("p{:04x}", self.playback_session_counter);
        self.playback_session_counter = self.playback_session_counter.wrapping_add(1);
        let session = self.playback_session_id.clone();
        crate::dlog!(
            "[Playback][{session}] requested {} track «{}» ({}), source={}, allow_cache={allow_cache}",
            track.provider.label(),
            track.title,
            track.id,
            self.playback_source.as_str()
        );

        // Защита от SMB/Net-NTLMv2 утечек: удалённый трек никогда не может ссылаться на file://.
        if track.provider != ProviderKind::Local && track.web_url.scheme() == "file" {
            if let Some(audio) = &self.audio {
                audio.reset_for_generation(generation);
            }
            actions.push(Action::PlaybackFailed {
                generation,
                error: format!("Недопустимый URL file:// для удалённого трека «{}»", track.title),
            });
            return;
        }

        // Локальные файлы (строго ProviderKind::Local, без UNC/сетевых путей) играются напрямую с диска.
        if track.provider == ProviderKind::Local {
            if track.web_url.scheme() != "file" || is_remote_or_unc_file_url(&track.web_url) {
                if let Some(audio) = &self.audio {
                    audio.reset_for_generation(generation);
                }
                actions.push(Action::PlaybackFailed {
                    generation,
                    error: format!(
                        "Сетевые и UNC-пути запрещены для локального трека «{}»",
                        track.title
                    ),
                });
                return;
            }
            let file_path = match track.web_url.to_file_path() {
                Ok(p)
                    if !is_unc_fs_path(&p)
                        && std::fs::symlink_metadata(&p)
                            .map(|m| !m.file_type().is_symlink() && m.is_file())
                            .unwrap_or(false) =>
                {
                    p
                }
                _ => {
                    if let Some(audio) = &self.audio {
                        audio.reset_for_generation(generation);
                    }
                    actions.push(Action::PlaybackFailed {
                        generation,
                        error: format!("Локальный файл для «{}» не найден на диске", track.title),
                    });
                    return;
                }
            };
            let mut local_source = match crate::media::cache::cache_file_source(&file_path) {
                Ok(src) => src,
                Err(error) => {
                    if let Some(audio) = &self.audio {
                        audio.reset_for_generation(generation);
                    }
                    actions.push(Action::PlaybackFailed {
                        generation,
                        error: format!(
                            "Не удалось открыть локальный файл «{}»: {error:#}",
                            track.title
                        ),
                    });
                    return;
                }
            };
            if local_source.duration_ms.is_none() {
                local_source.duration_ms = track.duration_ms;
            }
            if let Some(audio) = &self.audio {
                audio.reset_for_generation(generation);
            }
            self.current_track = Some(track);
            self.current_track_started = false;
            actions.push(Action::Audio {
                generation,
                event: crate::audio::AudioEvent::Buffering,
            });
            let sender = self.sender.clone();
            let generation = self.playback_generation;
            self.playback_task = Some(tokio::spawn(async move {
                let _ = sender.send(RuntimeMessage::PlaybackReady {
                    generation,
                    source: local_source,
                    video_only_notice: None,
                    replaced_track: None,
                });
            }));
            return;
        }

        // Все стриминговые треки проверяют локальный кэш один раз в `spawn_playback`
        // (асинхронно в `spawn_blocking`, без синхронного `symphonia`-проба на вызывающем потоке).
        match self.providers.get(track.provider) {
            Some(provider) => {
                self.start_native_playback(provider, track, allow_cache, actions);
            }
            None if allow_cache => {
                // Офлайн-фолбэк: даже без подключения к серверу пробуем поднять трек из локального кэша асинхронно.
                if let Some(audio) = &self.audio {
                    audio.reset_for_generation(generation);
                }
                self.current_track = Some(track.clone());
                self.current_track_started = false;
                actions.push(Action::Audio {
                    generation,
                    event: crate::audio::AudioEvent::Buffering,
                });
                let sender = self.sender.clone();
                self.playback_task = Some(tokio::spawn(async move {
                    if let Some(mut cached) =
                        crate::media::cache::cached_source_async(track.clone()).await
                    {
                        if cached.duration_ms.is_none() {
                            cached.duration_ms = track.duration_ms;
                        }
                        let _ = sender.send(RuntimeMessage::PlaybackReady {
                            generation,
                            source: cached,
                            video_only_notice: None,
                            replaced_track: None,
                        });
                    } else {
                        let _ = sender.send(RuntimeMessage::PlaybackFailed {
                            generation,
                            error: format!(
                                "{} недоступен без подключения к серверу Vessel",
                                track.provider.label()
                            ),
                        });
                    }
                }));
            }
            None => {
                if let Some(audio) = &self.audio {
                    audio.reset_for_generation(generation);
                }
                actions.push(Action::PlaybackFailed {
                    generation,
                    error: format!(
                        "{} недоступен без подключения к серверу Vessel",
                        track.provider.label()
                    ),
                });
            }
        }
    }

    /// Запуск потокового воспроизведения через активный (серверный) провайдер.
    pub(super) fn start_native_playback(
        &mut self,
        provider: Arc<dyn MusicProvider>,
        track: TrackRef,
        allow_cache: bool,
        _actions: &mut Vec<Action>,
    ) {
        if let Some(audio) = &self.audio {
            audio.reset_for_generation(self.playback_generation);
        }
        self.current_track = Some(track.clone());
        self.current_track_started = false;
        let session = self.playback_session_id.clone();
        self.playback_task = Some(spawn_playback(
            provider,
            self.sender.clone(),
            self.playback_generation,
            track,
            allow_cache,
            self.config.auto_cache,
            session,
        ));
    }

    pub(super) fn cancel_playback(&mut self, generation: u64) {
        if let Some(task) = self.playback_task.take() {
            task.abort();
            crate::dlog!("[Playback][{}] session cancelled", self.playback_session_id);
        }
        if let Some(task) = self.auto_cache_task.take() {
            task.abort();
        }
        self.playback_generation = generation;
        self.stream_recovery_attempts = 0;
        self.last_audio_status = None;
    }

    /// BUG-3: при протухании relay/YouTube URL или 401/403/410 в середине/хвосте трека
    /// прозрачно перерезолвливаем `PlaybackSource` (до 2 попыток на трек) и продолжаем с `position_ms`.
    pub(super) fn try_recover_expired_stream(&mut self, error: &crate::audio::AudioError) -> bool {
        const MAX_STREAM_RECOVERY_ATTEMPTS: u8 = 2;
        if self.stream_recovery_attempts >= MAX_STREAM_RECOVERY_ATTEMPTS {
            return false;
        }
        let Some(track) = self.current_track.clone() else {
            return false;
        };
        if track.provider == ProviderKind::Local || !error.is_recoverable_stream() {
            return false;
        }
        let Some(provider) = self.providers.get(track.provider) else {
            return false;
        };
        self.stream_recovery_attempts = self.stream_recovery_attempts.saturating_add(1);
        let resume_ms = self
            .last_audio_status
            .as_ref()
            .map(|s| s.position_ms)
            .unwrap_or(0);
        let generation = self.playback_generation;
        let sender = self.sender.clone();
        let session = self.playback_session_id.clone();
        let attempt = self.stream_recovery_attempts;
        crate::dlog!(
            "[Playback][{session}] BUG-3 recovery #{attempt} at {resume_ms}ms after error ({:?}): {error}",
            error.kind
        );
        if let Some(old_task) = self.playback_task.take() {
            old_task.abort();
        }
        if let Some(old_cache) = self.auto_cache_task.take() {
            old_cache.abort();
        }
        self.playback_task = Some(tokio::spawn(async move {
            match provider
                .playback_source_with_options(
                    &track,
                    crate::provider::PlaybackResolveOptions { allow_cache: false },
                )
                .await
            {
                Ok(mut source) => {
                    if source.duration_ms.is_none() {
                        source.duration_ms = track.duration_ms;
                    }
                    let _ = sender.send(RuntimeMessage::PlaybackRecovered {
                        generation,
                        source,
                        resume_ms,
                    });
                }
                Err(error) => {
                    crate::dlog!("[Playback][{session}] BUG-3 recovery failed: {error}");
                    let _ = sender.send(RuntimeMessage::PlaybackFailed {
                        generation,
                        error: error.to_string(),
                    });
                }
            }
        }));
        true
    }

    pub(super) fn record_current(&mut self, completed: bool, skipped: bool) {
        self.record_current_with_error(completed, skipped, false);
    }

    /// Фиксирует дослушанное воспроизведение при ручной перемотке трека в самое начало
    /// (чтобы повторное прослушивание через seek не склеивалось в 1 событие).
    pub(super) fn record_manual_rewind_if_completed(&mut self) {
        let Some(track) = self.current_track.clone() else {
            return;
        };
        if !self.current_track_started {
            return;
        }
        let duration_ms = track.duration_ms.or_else(|| {
            self.last_audio_status
                .as_ref()
                .map(|s| s.duration_ms)
                .filter(|&d| d > 0)
        });
        let active_ms = self.telemetry_tracker.peek_active_ms();
        let qualifies = match duration_ms.filter(|&d| d > 0) {
            Some(d) => {
                let ratio = active_ms as f64 / d as f64;
                (d >= 30_000 && ratio >= 0.75 && active_ms >= 20_000)
                    || (d < 30_000 && ratio >= 0.75 && active_ms >= 10_000)
            }
            None => active_ms >= 45_000,
        };
        if !qualifies {
            return;
        }
        let was_playing = self.telemetry_tracker.playing_since.is_some();
        let taken_ms = self.telemetry_tracker.take_active_ms();
        if was_playing {
            self.telemetry_tracker.on_playing();
        }
        let context = self.telemetry_tracker.context;
        let wave_session_id = self.telemetry_tracker.wave_session_id.clone();
        let coll = self.telemetry_tracker.collection.clone();
        let played_at_ms = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|duration| duration.as_millis() as i64)
            .unwrap_or_default();
        let outcome = classify_playback_outcome(taken_ms, duration_ms, true, false);
        let (local_hour, day_of_week) = current_local_clock();
        let event = crate::protocol::TelemetryEventPayload {
            event_id: uuid::Uuid::new_v4().to_string(),
            track: track.clone(),
            outcome,
            context,
            active_played_ms: taken_ms,
            duration_ms,
            occurred_at_ms: played_at_ms,
            wave_session_id,
            context_playlist_id: coll.as_ref().and_then(|c| c.playlist_id.clone()),
            context_playlist_url: coll.as_ref().and_then(|c| c.playlist_url.clone()),
            context_playlist_title: coll.as_ref().and_then(|c| c.title.clone()),
            context_playlist_author: coll.as_ref().and_then(|c| c.author.clone()),
            context_playlist_cover: coll.as_ref().and_then(|c| c.cover_url.clone()),
            context_is_album: coll.as_ref().map(|c| c.is_album),
            impression_id: None,
            local_hour: Some(local_hour),
            day_of_week: Some(day_of_week),
            skip_at_ms: None,
        };
        let entry = HistoryEntry {
            track,
            played_at_ms,
            completed: true,
            skipped: false,
        };
        let started_at_ms = self.current_track_started_at_ms.take();
        let storage = self.storage.clone();
        let expected_gen = crate::session_guard::current_account_generation();
        crate::storage::enqueue_persist_job(move || {
            if let Err(error) = storage.finish_history_if_gen(expected_gen, &entry, started_at_ms) {
                crate::dlog!("[vessel] record_history error: {error}");
            }
            if let Err(error) = storage.enqueue_telemetry_if_gen(expected_gen, &event) {
                crate::dlog!("[vessel] enqueue_telemetry error: {error}");
            }
        });
    }

    pub(super) fn record_current_with_error(
        &mut self,
        completed: bool,
        skipped: bool,
        failed: bool,
    ) {
        let Some(track) = self.current_track.take() else {
            self.telemetry_tracker.reset_track();
            return;
        };
        if !self.current_track_started {
            self.current_track_started_at_ms = None;
            self.telemetry_tracker.reset_track();
            return;
        }
        self.current_track_started = false;
        let started_at_ms = self.current_track_started_at_ms.take();
        let active_ms = self.telemetry_tracker.take_active_ms();
        let context = self.telemetry_tracker.context;
        let wave_session_id = self.telemetry_tracker.wave_session_id.clone();
        let coll = self.telemetry_tracker.collection.clone();
        let duration_ms = track.duration_ms.or_else(|| {
            self.last_audio_status
                .as_ref()
                .map(|s| s.duration_ms)
                .filter(|&d| d > 0)
        });
        let played_at_ms = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|duration| duration.as_millis() as i64)
            .unwrap_or_default();
        let outcome = classify_playback_outcome(active_ms, duration_ms, completed, failed);
        let (local_hour, day_of_week) = current_local_clock();
        let skip_at_ms = if matches!(
            outcome,
            crate::protocol::TelemetryOutcome::EarlySkip
                | crate::protocol::TelemetryOutcome::MidSkip
                | crate::protocol::TelemetryOutcome::Skim
        ) {
            Some(active_ms)
        } else {
            None
        };
        let event = crate::protocol::TelemetryEventPayload {
            event_id: uuid::Uuid::new_v4().to_string(),
            track: track.clone(),
            outcome,
            context,
            active_played_ms: active_ms,
            duration_ms,
            occurred_at_ms: played_at_ms,
            wave_session_id,
            context_playlist_id: coll.as_ref().and_then(|c| c.playlist_id.clone()),
            context_playlist_url: coll.as_ref().and_then(|c| c.playlist_url.clone()),
            context_playlist_title: coll.as_ref().and_then(|c| c.title.clone()),
            context_playlist_author: coll.as_ref().and_then(|c| c.author.clone()),
            context_playlist_cover: coll.as_ref().and_then(|c| c.cover_url.clone()),
            context_is_album: coll.as_ref().map(|c| c.is_album),
            impression_id: None,
            local_hour: Some(local_hour),
            day_of_week: Some(day_of_week),
            skip_at_ms,
        };
        let storage = self.storage.clone();
        let expected_gen = crate::session_guard::current_account_generation();
        crate::storage::enqueue_persist_job(move || {
            if let Err(error) = storage.finish_history_if_gen(
                expected_gen,
                &HistoryEntry {
                    track,
                    played_at_ms,
                    completed,
                    skipped,
                },
                started_at_ms,
            ) {
                crate::dlog!("[vessel] finish_history error: {error}");
            }
            if let Err(error) = storage.enqueue_telemetry_if_gen(expected_gen, &event) {
                crate::dlog!("[vessel] enqueue_telemetry error: {error}");
            }
        });
    }
}

pub(crate) fn current_local_clock() -> (u8, u8) {
    use chrono::{Datelike, Timelike};
    let now = chrono::Local::now();
    (now.hour() as u8, now.weekday().num_days_from_monday() as u8)
}

pub(crate) fn classify_playback_outcome(
    active_ms: u64,
    duration_ms: Option<u64>,
    completed: bool,
    failed: bool,
) -> crate::protocol::TelemetryOutcome {
    use crate::protocol::TelemetryOutcome;
    if failed {
        return TelemetryOutcome::Error;
    }
    let ratio = duration_ms
        .filter(|&d| d > 0)
        .map(|d| active_ms as f64 / d as f64)
        .unwrap_or(0.0);
    if completed {
        if duration_ms.is_some_and(|d| d > 5_000) && ratio >= 1.45 {
            return TelemetryOutcome::Replay;
        }
        if active_ms < 2_000 {
            return TelemetryOutcome::Skim;
        }
        if duration_ms.is_some_and(|d| d >= 30_000) && active_ms < 20_000 && ratio < 0.35 {
            return TelemetryOutcome::MidSkip;
        }
        return TelemetryOutcome::Completed;
    }
    if ratio >= 0.80 && active_ms >= 15_000 {
        return TelemetryOutcome::Completed;
    }
    if active_ms < 2_000 {
        return TelemetryOutcome::Skim;
    }
    if active_ms <= 18_000 && ratio < 0.35 {
        return TelemetryOutcome::EarlySkip;
    }
    TelemetryOutcome::MidSkip
}

fn is_remote_or_unc_file_url(url: &url::Url) -> bool {
    if url
        .host_str()
        .is_some_and(|h| !h.is_empty() && !h.eq_ignore_ascii_case("localhost"))
    {
        return true;
    }
    let raw = url.as_str();
    let path = url.path();
    path.starts_with("//") || path.contains('\\') || raw.contains(r"\\")
}

fn is_unc_fs_path(path: &std::path::Path) -> bool {
    let raw = path.to_string_lossy();
    if raw.starts_with(r"\\") || raw.starts_with("//") {
        return true;
    }
    matches!(
        path.components().next(),
        Some(std::path::Component::Prefix(prefix))
            if matches!(
                prefix.kind(),
                std::path::Prefix::UNC(..)
                    | std::path::Prefix::VerbatimUNC(..)
                    | std::path::Prefix::DeviceNS(..)
            )
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{PlaybackCapability, TrackOrigin};

    fn dummy_track(provider: ProviderKind, id: &str) -> TrackRef {
        TrackRef {
            provider,
            id: id.to_string(),
            title: format!("Cached {id}"),
            artists: vec!["Artist".to_string()],
            duration_ms: None,
            artwork_url: None,
            web_url: url::Url::parse("https://music.youtube.com/watch?v=test").unwrap(),
            capability: PlaybackCapability::Full,
            genres: Vec::new(),
            explicit: false,
            drm: false,
            isrc: None,
            origin: TrackOrigin::Original,
            album_url: None,
            album_title: None,
            artist_ids: Vec::new(),
            play_count: None,
        }
    }

    #[tokio::test]
    async fn cached_tracks_play_for_all_providers_even_with_empty_registry() {
        let temp = tempfile::tempdir().unwrap();
        let cache_dir = temp.path().join("track-cache");
        std::fs::create_dir_all(&cache_dir).unwrap();
        crate::media::cache::set_track_cache_dir(Some(cache_dir.clone()));

        struct CacheDirReset;
        impl Drop for CacheDirReset {
            fn drop(&mut self) {
                crate::media::cache::set_track_cache_dir(None);
            }
        }
        let _reset = CacheDirReset;

        let yt_track = dummy_track(ProviderKind::YouTubeMusic, "yt_cached_offline_1");
        let sp_track = dummy_track(ProviderKind::Spotify, "sp_cached_offline_1");
        let payload = vec![0xAAu8; 70 * 1024];
        std::fs::write(
            cache_dir.join(format!(
                "{}.mp3",
                crate::media::cache::cache_stem(&yt_track)
            )),
            &payload,
        )
        .unwrap();
        std::fs::write(
            cache_dir.join(format!(
                "{}.mp3",
                crate::media::cache::cache_stem(&sp_track)
            )),
            &payload,
        )
        .unwrap();

        let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
        let mut runtime = Runtime {
            providers: Arc::new(crate::provider::ProviderRegistry::default()),
            playback_source: PlaybackSourceKind::Auto,
            config: crate::config::AppConfig::default(),
            secrets: crate::secrets::SecretStore::file_only(temp.path().join("secrets.json")),
            audio: None,
            sender,
            receiver: tokio::sync::mpsc::unbounded_channel().1,
            playback_task: None,
            auto_cache_task: None,
            playback_generation: 0,
            playback_session_id: String::new(),
            playback_session_counter: 0,
            last_audio_status: None,
            notices: Vec::new(),
            storage: crate::storage::Storage::new(temp.path().join("library.sqlite3")),
            current_track: None,
            current_track_started: false,
            current_track_started_at_ms: None,
            stream_recovery_attempts: 0,
            telemetry_tracker: crate::runtime::PlaybackTelemetryTracker::default(),
            providers_revision: 1,
        };

        for (i, tr) in [yt_track, sp_track].into_iter().enumerate() {
            let mut actions = Vec::new();
            runtime.start_playback_with_cache_flag(tr, (i + 1) as u64, true, &mut actions);
            assert!(
                actions
                    .iter()
                    .all(|a| !matches!(a, Action::PlaybackFailed { .. })),
                "track {i} should not fail offline from cache: {:?}",
                actions
            );
            let msg = tokio::time::timeout(
                std::time::Duration::from_secs(2),
                receiver.recv(),
            )
            .await
            .expect("playback message timeout")
            .expect("channel closed");
            assert!(
                matches!(msg, RuntimeMessage::PlaybackReady { .. }),
                "expected PlaybackReady for cached track {i}"
            );
        }

        // Некешированный трек при пустом реестре падает с явным сообщением вместо локального фолбэка
        // (асинхронно после проверки кэша в `spawn_blocking`, не блокируя вызывающий поток)
        let uncached = dummy_track(ProviderKind::YouTubeMusic, "yt_uncached_offline");
        let mut actions = Vec::new();
        runtime.start_playback_with_cache_flag(uncached.clone(), 3, true, &mut actions);
        let msg = tokio::time::timeout(std::time::Duration::from_secs(2), receiver.recv())
            .await
            .expect("uncached failure timeout")
            .expect("channel closed");
        assert!(
            matches!(msg, RuntimeMessage::PlaybackFailed { generation: 3, .. }),
            "expected async PlaybackFailed for uncached track"
        );

        // При allow_cache=false и пустом реестре ошибка возвращается немедленно синхронно
        let mut actions_no_cache = Vec::new();
        runtime.start_playback_with_cache_flag(uncached, 4, false, &mut actions_no_cache);
        assert!(
            actions_no_cache
                .iter()
                .any(|a| matches!(a, Action::PlaybackFailed { generation: 4, .. }))
        );
    }
}
