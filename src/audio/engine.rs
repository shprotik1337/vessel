use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    },
    thread::{self, JoinHandle},
};

use anyhow::{Context, Result, anyhow};
use cpal::{
    Device, Stream, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use crossbeam_channel::{Receiver, Sender, bounded, unbounded};

use crate::model::PlaybackSource;

use super::{
    decoder::decode_source,
    equalizer::{EARS_BAND_COUNT, EarsBandParams},
    http_source::{SharedTrackBuffer, spawn_preloader},
    output::{AudioChunk, build_stream},
    types::{AudioEvent, AudioStatus},
};

const AUDIO_CHUNKS: usize = 128;

pub(crate) struct PreloadSession {
    pub(crate) cancel: Arc<AtomicBool>,
    pub(crate) buffer: Arc<SharedTrackBuffer>,
    pub(crate) _handle: JoinHandle<()>,
}

impl Drop for PreloadSession {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

pub struct AudioEngine {
    _stream: Stream,
    source: Arc<Mutex<Option<PlaybackSource>>>,
    active_session: Arc<Mutex<Option<PreloadSession>>>,
    chunks: Sender<AudioChunk>,
    events: Receiver<super::output::StampedAudioEvent>,
    event_tx: Sender<super::output::StampedAudioEvent>,
    generation: Arc<AtomicU64>,
    paused: Arc<AtomicBool>,
    volume: Arc<AtomicU32>,
    played_samples: Arc<AtomicU64>,
    buffered_samples: Arc<AtomicU64>,
    /// Длительность текущего трека от декодера (0 = неизвестна)
    duration_ms: Arc<AtomicU64>,
    crossfade_ms: Arc<AtomicU32>,
    agc_enabled: Arc<AtomicBool>,
    equalizer: Arc<crate::audio::equalizer::SharedEqualizer>,
    preamp_db: Arc<AtomicU32>,
    speed_rate: Arc<AtomicU32>,
    output_rate: u32,
    output_channels: usize,
    output_name: String,
}

impl AudioEngine {
    pub fn new(preferred_output: Option<&str>, volume_percent: u8) -> Result<Self> {
        let host = cpal::default_host();
        let device = select_output(&host, preferred_output)?;
        let output_name = device
            .description()
            .map(|description| description.name().to_string())
            .unwrap_or_else(|_| "Системный аудиовыход".to_string());
        let supported = device
            .default_output_config()
            .context("не удалось получить формат аудиовыхода")?;
        let sample_format = supported.sample_format();
        let config: StreamConfig = supported.into();
        let output_rate = config.sample_rate;
        let output_channels = usize::from(config.channels);
        let (chunk_tx, chunk_rx) = bounded(AUDIO_CHUNKS);
        let (event_tx, event_rx) = unbounded();
        let generation = Arc::new(AtomicU64::new(0));
        let paused = Arc::new(AtomicBool::new(false));
        let volume = Arc::new(AtomicU32::new(volume_percent.min(100) as u32));
        let played_samples = Arc::new(AtomicU64::new(0));
        let buffered_samples = Arc::new(AtomicU64::new(0));
        let duration_ms = Arc::new(AtomicU64::new(0));
        let crossfade_ms = Arc::new(AtomicU32::new(0));
        let agc_enabled = Arc::new(AtomicBool::new(false));
        let equalizer = crate::audio::equalizer::SharedEqualizer::new();
        let preamp_db = Arc::new(AtomicU32::new(0.0f32.to_bits()));
        let speed_rate = Arc::new(AtomicU32::new(1.0f32.to_bits()));

        // В колбэке нельзя устраивать сходку с мьютексами, аудиодрайвер за такое этапирует звук в лагерь 🫩
        let stream = build_stream(
            &device,
            &config,
            sample_format,
            chunk_rx,
            event_tx.clone(),
            Arc::clone(&generation),
            Arc::clone(&paused),
            Arc::clone(&volume),
            Arc::clone(&played_samples),
            Arc::clone(&buffered_samples),
            Arc::clone(&duration_ms),
            Arc::clone(&crossfade_ms),
            Arc::clone(&agc_enabled),
            Arc::clone(&equalizer),
            Arc::clone(&preamp_db),
            Arc::clone(&speed_rate),
        )?;
        stream.play().context("не удалось запустить аудиовыход")?;

        Ok(Self {
            _stream: stream,
            source: Arc::new(Mutex::new(None)),
            active_session: Arc::new(Mutex::new(None)),
            chunks: chunk_tx,
            events: event_rx,
            event_tx,
            generation,
            paused,
            volume,
            played_samples,
            buffered_samples,
            duration_ms,
            crossfade_ms,
            agc_enabled,
            equalizer,
            preamp_db,
            speed_rate,
            output_rate,
            output_channels,
            output_name,
        })
    }

    pub fn set_crossfade(&self, duration_ms: u32) {
        self.crossfade_ms.store(duration_ms, Ordering::Release);
    }

    pub fn set_agc(&self, enabled: bool) {
        self.agc_enabled.store(enabled, Ordering::Release);
    }

    /// Возвращает частоту дискретизации, на которой работает каскад (нужна UI для точной кривой).
    pub fn set_equalizer(
        &self,
        enabled: bool,
        bands: &[EarsBandParams; EARS_BAND_COUNT],
    ) -> u32 {
        self.equalizer.set_ears_params(enabled, 1.0, bands);
        self.output_rate
    }

    pub(crate) fn copy_effects_from(&self, previous: &AudioEngine) {
        self.equalizer.copy_from(&previous.equalizer);
        self.preamp_db
            .store(previous.preamp_db.load(Ordering::Acquire), Ordering::Release);
        self.speed_rate
            .store(previous.speed_rate.load(Ordering::Acquire), Ordering::Release);
        self.crossfade_ms.store(
            previous.crossfade_ms.load(Ordering::Acquire),
            Ordering::Release,
        );
        self.agc_enabled.store(
            previous.agc_enabled.load(Ordering::Acquire),
            Ordering::Release,
        );
    }

    pub fn set_preamp(&self, db: f32) {
        let clamped = if db.is_finite() {
            db.clamp(0.0, 12.0)
        } else {
            0.0
        };
        self.preamp_db.store(clamped.to_bits(), Ordering::Release);
    }

    pub fn preamp(&self) -> f32 {
        f32::from_bits(self.preamp_db.load(Ordering::Acquire))
    }

    pub fn set_speed(&self, rate: f32) {
        let clamped = if rate.is_finite() {
            rate.clamp(0.5, 2.0)
        } else {
            1.0
        };
        self.speed_rate.store(clamped.to_bits(), Ordering::Release);
    }

    pub fn speed(&self) -> f32 {
        f32::from_bits(self.speed_rate.load(Ordering::Acquire))
    }

    pub fn output_devices() -> Result<Vec<String>> {
        let host = cpal::default_host();
        let mut names = host
            .output_devices()
            .context("не удалось получить аудиовыходы")?
            .filter_map(|device| {
                device
                    .description()
                    .ok()
                    .map(|value| value.name().to_string())
            })
            .collect::<Vec<_>>();
        names.sort_unstable();
        names.dedup();
        Ok(names)
    }

    pub fn play(&self, source: PlaybackSource) {
        self.play_at(source, 0);
    }

    pub fn play_at(&self, source: PlaybackSource, start_position_ms: u64) {
        let initial_duration_ms = source.duration_ms.unwrap_or(0);
        if let Ok(mut current) = self.source.lock() {
            *current = Some(source.clone());
        }
        self.played_samples.store(0, Ordering::Release);
        self.buffered_samples.store(0, Ordering::Release);
        self.duration_ms
            .store(initial_duration_ms, Ordering::Release);

        // Проверяем, не принадлежит ли уже активная сессия буферизации этому же треку
        let is_same_track = self
            .active_session
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().map(|s| s.buffer.url() == source.url.as_str()))
            .unwrap_or(false);

        let shared_buffer = if is_same_track {
            // Переиспользуем существующую сессию буферизации этого же трека (не прерываем и не дублируем)
            self.active_session
                .lock()
                .ok()
                .and_then(|guard| guard.as_ref().map(|s| Arc::clone(&s.buffer)))
        } else {
            // Переключение на другой трек: отменяем сессию предыдущего трека
            if let Ok(mut session_guard) = self.active_session.lock() {
                if let Some(old_session) = session_guard.take() {
                    old_session.cancel.store(true, Ordering::Release);
                }
            }

            // Для сетевого источника создаем общий буфер без блокирующего HTTP-запроса
            // под GuiCore mutex и запускаем фоновый Full Track Preloader
            if source.url.scheme() != "file" && !super::media::is_hls(&source) {
                match SharedTrackBuffer::new_deferred_with_length(
                    source.url.as_str(),
                    &source.headers,
                    source.supports_range,
                    source.content_length,
                ) {
                    Ok(buffer) => {
                        let cancel = Arc::new(AtomicBool::new(false));
                        let handle = spawn_preloader(Arc::clone(&buffer), Arc::clone(&cancel));
                        if let Ok(mut session_guard) = self.active_session.lock() {
                            *session_guard = Some(PreloadSession {
                                cancel,
                                buffer: Arc::clone(&buffer),
                                _handle: handle,
                            });
                        }
                        Some(buffer)
                    }
                    Err(err) => {
                        crate::dlog!("[engine] не удалось создать SharedTrackBuffer: {err}");
                        None
                    }
                }
            } else {
                None
            }
        };

        self.start_decoder(source, start_position_ms, shared_buffer, false);
    }

    pub fn seek_to(&self, position_ms: u64) -> Result<()> {
        const MAX_SEEK_POSITION_MS: u64 = 24 * 3600 * 1000;
        let duration = self.duration_ms.load(Ordering::Acquire);
        let max_pos = if duration > 0 {
            duration.min(MAX_SEEK_POSITION_MS)
        } else {
            MAX_SEEK_POSITION_MS
        };
        let position_ms = position_ms.min(max_pos);

        let source = self
            .source
            .lock()
            .map_err(|_| anyhow!("состояние аудио повреждено"))?
            .clone()
            .context("сейчас ничего не воспроизводится")?;

        let shared_buffer = self
            .active_session
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().map(|s| Arc::clone(&s.buffer)));

        if let Some(buf) = &shared_buffer {
            let total_len = buf.total_length().unwrap_or(0);
            if duration > 0 && total_len > 0 {
                let est_offset = ((u128::from(position_ms) * u128::from(total_len))
                    / u128::from(duration))
                .min(u128::from(u64::MAX)) as u64;
                buf.set_playback_offset(est_offset);
            }
        }

        let preserve_pause = self.paused.load(Ordering::Acquire);
        self.start_decoder(source, position_ms, shared_buffer, preserve_pause);
        Ok(())
    }

    pub fn pause(&self) {
        self.paused.store(true, Ordering::Release);
        let event_gen = self.generation.load(Ordering::Acquire);
        let _ = self.event_tx.send((event_gen, AudioEvent::Paused));
    }

    pub fn resume(&self) {
        self.paused.store(false, Ordering::Release);
        let event_gen = self.generation.load(Ordering::Acquire);
        let _ = self.event_tx.send((event_gen, AudioEvent::Playing));
    }

    pub fn toggle_pause(&self) {
        if self.paused.load(Ordering::Acquire) {
            self.resume();
        } else {
            self.pause();
        }
    }

    fn drain_stale_events(&self) {
        while self.events.try_recv().is_ok() {}
    }

    pub fn stop(&self) {
        let event_gen = self.generation.fetch_add(1, Ordering::AcqRel) + 1;
        self.played_samples.store(0, Ordering::Release);
        self.buffered_samples.store(0, Ordering::Release);
        self.paused.store(false, Ordering::Release);
        self.drain_stale_events();
        // Важно: Stop НЕ отменяет буферизацию текущего трека — фоновая загрузка продолжается до конца!
        let _ = self.event_tx.send((event_gen, AudioEvent::Stopped));
    }

    pub fn reset(&self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
        self.played_samples.store(0, Ordering::Release);
        self.buffered_samples.store(0, Ordering::Release);
        self.duration_ms.store(0, Ordering::Release);
        self.paused.store(false, Ordering::Release);
        self.drain_stale_events();
        if let Ok(mut current) = self.source.lock() {
            *current = None;
        }
        // active_session не отменяется при reset/stop; отмена происходит строго при смене трека в play()
    }

    pub fn set_volume(&self, volume_percent: u8) {
        self.volume
            .store(volume_percent.min(100) as u32, Ordering::Release);
    }

    pub fn status(&self) -> AudioStatus {
        let samples_per_second = u64::from(self.output_rate) * self.output_channels as u64;
        AudioStatus {
            generation: self.generation.load(Ordering::Acquire),
            position_ms: samples_to_ms(
                self.played_samples.load(Ordering::Acquire),
                samples_per_second,
            ),
            buffered_ms: samples_to_ms(
                self.buffered_samples.load(Ordering::Acquire),
                samples_per_second,
            ),
            duration_ms: self.duration_ms.load(Ordering::Acquire),
            paused: self.paused.load(Ordering::Acquire),
            volume_percent: self.volume.load(Ordering::Acquire) as u8,
            output_name: self.output_name.clone(),
        }
    }

    pub fn try_event(&self) -> Option<AudioEvent> {
        let active_gen = self.generation.load(Ordering::Acquire);
        while let Ok((event_gen, event)) = self.events.try_recv() {
            if event_gen == active_gen || event_gen == super::output::GLOBAL_EVENT_GEN {
                return Some(event);
            }
        }
        None
    }

    #[cfg(test)]
    pub(crate) fn active_buffer(&self) -> Option<Arc<SharedTrackBuffer>> {
        self.active_session
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().map(|s| Arc::clone(&s.buffer)))
    }

    fn start_decoder(
        &self,
        source: PlaybackSource,
        position_ms: u64,
        shared_buffer: Option<Arc<SharedTrackBuffer>>,
        preserve_pause: bool,
    ) {
        let generation = self.generation.fetch_add(1, Ordering::AcqRel) + 1;
        let initial_samples = ((u128::from(position_ms)
            * u128::from(self.output_rate)
            * u128::from(self.output_channels as u64))
            / 1000)
            .min(u128::from(u64::MAX)) as u64;
        self.played_samples.store(initial_samples, Ordering::Release);
        self.buffered_samples.store(0, Ordering::Release);
        self.paused.store(preserve_pause, Ordering::Release);
        self.drain_stale_events();
        let chunks = self.chunks.clone();
        let events = self.event_tx.clone();
        let current_generation = Arc::clone(&self.generation);
        let played_samples = Arc::clone(&self.played_samples);
        let buffered_samples = Arc::clone(&self.buffered_samples);
        let duration_ms = Arc::clone(&self.duration_ms);
        let output_rate = self.output_rate;
        let output_channels = self.output_channels;
        if !preserve_pause {
            let _ = events.send((generation, AudioEvent::Buffering));
        }

        let is_file_source = source.url.scheme() == "file";
        thread::spawn(move || {
            let result = decode_source(
                source,
                position_ms,
                generation,
                &current_generation,
                output_rate,
                output_channels,
                &chunks,
                &played_samples,
                &buffered_samples,
                &duration_ms,
                shared_buffer,
            );
            if current_generation.load(Ordering::Acquire) != generation {
                return;
            }
            match result {
                Ok(()) => {
                    // Последняя пустая посылка это конвойный с табличкой КОНЕЦ, не стреляем в пианиста))))
                    let _ = chunks.send(AudioChunk {
                        generation,
                        samples: Vec::new(),
                        end: true,
                    });
                }
                Err(error) => {
                    let err_msg = if is_file_source {
                        format!("сбой локального кэша: {error:#}")
                    } else {
                        error.to_string()
                    };
                    let _ = events.send((generation, AudioEvent::Failed(err_msg)));
                }
            }
        });
    }
}

fn samples_to_ms(samples: u64, samples_per_second: u64) -> u64 {
    if samples_per_second == 0 {
        0
    } else {
        ((u128::from(samples) * 1000) / u128::from(samples_per_second))
            .min(u128::from(u64::MAX)) as u64
    }
}

fn select_output(host: &cpal::Host, preferred: Option<&str>) -> Result<Device> {
    if let Some(preferred) = preferred.filter(|name| !name.trim().is_empty())
        && let Some(device) = host
            .output_devices()
            .context("не удалось получить аудиовыходы")?
            .find(|device| {
                device
                    .description()
                    .is_ok_and(|description| description.name() == preferred)
            })
    {
        return Ok(device);
    }
    host.default_output_device()
        .context("в системе не найден аудиовыход")
}
