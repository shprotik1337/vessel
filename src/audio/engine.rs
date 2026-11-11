use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    },
    thread,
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
    media::is_hls,
    output::{AudioChunk, build_stream},
    session::TrackStreamingSession,
    types::{AudioEvent, AudioStatus},
};

const AUDIO_CHUNKS: usize = 128;

pub struct AudioEngine {
    _stream: Stream,
    source: Arc<Mutex<Option<PlaybackSource>>>,
    session: Arc<Mutex<Option<Arc<TrackStreamingSession>>>>,
    chunks: Sender<AudioChunk>,
    events: Receiver<AudioEvent>,
    event_tx: Sender<AudioEvent>,
    generation: Arc<AtomicU64>,
    paused: Arc<AtomicBool>,
    volume: Arc<AtomicU32>,
    played_samples: Arc<AtomicU64>,
    buffered_samples: Arc<AtomicU64>,
    /// Длительность текущего трека от декодера (0 = неизвестна)
    duration_ms: Arc<AtomicU64>,
    crossfade_ms: Arc<AtomicU32>,
    agc_enabled: Arc<AtomicBool>,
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
        )?;
        stream.play().context("не удалось запустить аудиовыход")?;

        Ok(Self {
            _stream: stream,
            source: Arc::new(Mutex::new(None)),
            session: Arc::new(Mutex::new(None)),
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
        let initial_duration_ms = source.duration_ms.unwrap_or(0);

        // 1. Управление сессией: для HTTP-источников создаём TrackStreamingSession
        let maybe_session = if source.url.scheme() != "file" && !is_hls(&source) {
            let next_id = self.generation.load(Ordering::Acquire) + 1;
            match TrackStreamingSession::new(next_id, &source, self.event_tx.clone()) {
                Ok(new_session) => {
                    new_session.start();
                    let arc_session = Arc::new(new_session);
                    if let Ok(mut guard) = self.session.lock() {
                        if let Some(old) = guard.take() {
                            old.stop();
                        }
                        *guard = Some(arc_session.clone());
                    }
                    Some(arc_session)
                }
                Err(err) => {
                    let _ = self.event_tx.send(AudioEvent::Failed(format!(
                        "не удалось инициализировать сетевой поток: {err}"
                    )));
                    if let Ok(mut guard) = self.session.lock() {
                        if let Some(old) = guard.take() {
                            old.stop();
                        }
                    }
                    None
                }
            }
        } else {
            // Для локальных файлов и HLS останавливаем сетевую сессию (если была)
            if let Ok(mut guard) = self.session.lock() {
                if let Some(old) = guard.take() {
                    old.stop();
                }
            }
            None
        };

        if let Ok(mut current) = self.source.lock() {
            *current = Some(source.clone());
        }
        self.played_samples.store(0, Ordering::Release);
        self.buffered_samples.store(0, Ordering::Release);
        self.duration_ms
            .store(initial_duration_ms, Ordering::Release);
        self.start_decoder(source, 0, maybe_session);
    }

    /// Запуск воспроизведения с явной потоковой сессией (для интеграционного тестирования).
    pub fn play_with_session(&self, source: PlaybackSource, session: Arc<TrackStreamingSession>) {
        session.start();
        if let Ok(mut guard) = self.session.lock() {
            if let Some(old) = guard.take() {
                old.stop();
            }
            *guard = Some(session.clone());
        }
        let initial_duration_ms = source.duration_ms.unwrap_or(0);
        if let Ok(mut current) = self.source.lock() {
            *current = Some(source.clone());
        }
        self.played_samples.store(0, Ordering::Release);
        self.buffered_samples.store(0, Ordering::Release);
        self.duration_ms
            .store(initial_duration_ms, Ordering::Release);
        self.start_decoder(source, 0, Some(session));
    }

    pub fn seek_to(&self, position_ms: u64) -> Result<()> {
        let source = self
            .source
            .lock()
            .map_err(|_| anyhow!("состояние аудио повреждено"))?
            .clone()
            .context("сейчас ничего не воспроизводится")?;

        // КРИТИЧНО: При перемотке потоковая сессия, TrackStorage и StreamLoader
        // НЕ пересоздаются и НЕ сбрасываются! Мы удерживаем существующую сессию.
        let existing_session = self.session.lock().ok().and_then(|guard| guard.clone());

        self.start_decoder(source, position_ms, existing_session);
        Ok(())
    }

    pub fn pause(&self) {
        self.paused.store(true, Ordering::Release);
        let _ = self.event_tx.send(AudioEvent::Paused);
    }

    pub fn resume(&self) {
        self.paused.store(false, Ordering::Release);
        let _ = self.event_tx.send(AudioEvent::Playing);
    }

    pub fn toggle_pause(&self) {
        if self.paused.load(Ordering::Acquire) {
            self.resume();
        } else {
            self.pause();
        }
    }

    pub fn stop(&self) {
        self.reset();
        let _ = self.event_tx.send(AudioEvent::Stopped);
    }

    pub fn reset(&self) {
        if let Ok(mut guard) = self.session.lock() {
            if let Some(old) = guard.take() {
                old.stop();
            }
        }
        self.generation.fetch_add(1, Ordering::AcqRel);
        self.played_samples.store(0, Ordering::Release);
        self.buffered_samples.store(0, Ordering::Release);
        self.duration_ms.store(0, Ordering::Release);
        if let Ok(mut current) = self.source.lock() {
            *current = None;
        }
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
        self.events.try_recv().ok()
    }

    /// Ссылка на текущую активную потоковую сессию (для инспекции и интеграционных проверок).
    pub fn current_session(&self) -> Option<Arc<TrackStreamingSession>> {
        self.session.lock().ok().and_then(|guard| guard.clone())
    }

    fn start_decoder(
        &self,
        source: PlaybackSource,
        position_ms: u64,
        session: Option<Arc<TrackStreamingSession>>,
    ) {
        let generation = self.generation.fetch_add(1, Ordering::AcqRel) + 1;
        self.played_samples.store(
            position_ms
                .saturating_mul(u64::from(self.output_rate))
                .saturating_mul(self.output_channels as u64)
                / 1000,
            Ordering::Release,
        );
        self.buffered_samples.store(0, Ordering::Release);
        self.paused.store(false, Ordering::Release);
        let chunks = self.chunks.clone();
        let events = self.event_tx.clone();
        let current_generation = Arc::clone(&self.generation);
        let buffered_samples = Arc::clone(&self.buffered_samples);
        let duration_ms = Arc::clone(&self.duration_ms);
        let output_rate = self.output_rate;
        let output_channels = self.output_channels;
        let _ = events.send(AudioEvent::Buffering);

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
                &buffered_samples,
                &duration_ms,
                session,
            );
            if current_generation.load(Ordering::Acquire) != generation {
                return;
            }
            match result {
                Ok(()) => {
                    // Последняя пустая посылка это конвойный с табличкой КОНЕЦ, не стреляем в пианиста))))
                    while current_generation.load(Ordering::Acquire) == generation {
                        match chunks.send_timeout(
                            AudioChunk {
                                generation,
                                samples: Vec::new(),
                                end: true,
                            },
                            std::time::Duration::from_millis(50),
                        ) {
                            Ok(()) => break,
                            Err(crossbeam_channel::SendTimeoutError::Timeout(_)) => continue,
                            Err(crossbeam_channel::SendTimeoutError::Disconnected(_)) => break,
                        }
                    }
                }
                Err(error) => {
                    let err_msg = if is_file_source {
                        format!("сбой локального кэша: {error:#}")
                    } else {
                        error.to_string()
                    };
                    let _ = events.send(AudioEvent::Failed(err_msg));
                }
            }
        });
    }
}

fn samples_to_ms(samples: u64, samples_per_second: u64) -> u64 {
    if samples_per_second == 0 {
        0
    } else {
        samples.saturating_mul(1000) / samples_per_second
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
