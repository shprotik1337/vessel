use std::{
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    },
    thread::{self, JoinHandle},
};

use anyhow::{Context, Result, anyhow};
use cpal::{
    Device, Stream, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use crossbeam_channel::{Receiver, Sender, bounded};

use crate::model::PlaybackSource;

use super::{
    decoder::decode_source,
    equalizer::{EARS_BAND_COUNT, EarsBandParams},
    http_source::{SharedTrackBuffer, spawn_preloader},
    output::{AudioChunk, build_stream},
    types::{AudioEvent, AudioStatus},
};

const AUDIO_CHUNKS: usize = 128;
const RECYCLE_POOL_CAP: usize = 512;
const AUDIO_EVENTS: usize = 64;

struct DecodeJob {
    source: PlaybackSource,
    position_ms: u64,
    generation: u64,
    playback_gen: u64,
    decoder_cancel: Arc<AtomicBool>,
    shared_buffer: Option<Arc<SharedTrackBuffer>>,
}

struct DecodeWorkerState {
    pending: Option<DecodeJob>,
    shutdown: bool,
}

pub(crate) struct PreloadSession {
    pub(crate) cancel: Arc<AtomicBool>,
    pub(crate) buffer: Arc<SharedTrackBuffer>,
    pub(crate) _handle: Option<JoinHandle<()>>,
}

impl Drop for PreloadSession {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
        self.buffer.cancel();
    }
}

/// Упаковывает `(generation_low32, buffered_samples_u32)` в один `AtomicU64`.
/// Гарантирует lock-free изоляцию счётчика буфера между поколениями без Mutex в RT-колбэке.
#[inline]
pub(super) fn pack_buffered(generation: u64, samples: u32) -> u64 {
    ((generation as u32 as u64) << 32) | u64::from(samples)
}

#[inline]
pub(super) fn load_buffered_for_gen(atom: &AtomicU64, generation: u64) -> u64 {
    let packed = atom.load(Ordering::Acquire);
    if (packed >> 32) == (generation as u32 as u64) {
        packed & 0xFFFF_FFFF
    } else {
        0
    }
}

#[inline]
pub(super) fn add_buffered_for_gen(atom: &AtomicU64, generation: u64, delta: u64) -> bool {
    let expected_tag = generation as u32 as u64;
    let delta_u32 = delta.min(u64::from(u32::MAX)) as u32;
    atom.try_update(Ordering::AcqRel, Ordering::Acquire, |cur| {
        if (cur >> 32) != expected_tag {
            return None;
        }
        let next = (cur as u32).saturating_add(delta_u32);
        Some(pack_buffered(generation, next))
    })
    .is_ok()
}

#[inline]
pub(super) fn sub_buffered_for_gen(atom: &AtomicU64, generation: u64, delta: u64) {
    let expected_tag = generation as u32 as u64;
    let delta_u32 = delta.min(u64::from(u32::MAX)) as u32;
    let _ = atom.try_update(Ordering::AcqRel, Ordering::Relaxed, |cur| {
        if (cur >> 32) != expected_tag {
            return None;
        }
        let next = (cur as u32).saturating_sub(delta_u32);
        Some(pack_buffered(generation, next))
    });
}

pub struct AudioEngine {
    _stream: Stream,
    source: Arc<Mutex<Option<PlaybackSource>>>,
    active_session: Arc<Mutex<Option<PreloadSession>>>,
    active_decoder_cancel: Arc<Mutex<Option<Arc<AtomicBool>>>>,
    decode_queue: Arc<(Mutex<DecodeWorkerState>, Condvar)>,
    _decode_worker: Option<JoinHandle<()>>,
    _chunks: Sender<AudioChunk>,
    recycle_rx: Receiver<Vec<f32>>,
    events: Receiver<super::output::StampedAudioEvent>,
    event_tx: Sender<super::output::StampedAudioEvent>,
    terminal_events: Receiver<super::output::StampedAudioEvent>,
    terminal_event_tx: Sender<super::output::StampedAudioEvent>,
    generation: Arc<AtomicU64>,
    playback_generation: Arc<AtomicU64>,
    rt_generation: Arc<AtomicU64>,
    start_samples: Arc<AtomicU64>,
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
    preamp_mul: Arc<AtomicU32>,
    speed_rate: Arc<AtomicU32>,
    output_rate: u32,
    output_channels: usize,
    output_name: String,
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.cancel_active_decoder();
        self.generation.fetch_add(1, Ordering::AcqRel);
        if let Ok(mut guard) = self.decode_queue.0.lock() {
            guard.shutdown = true;
            guard.pending = None;
            self.decode_queue.1.notify_all();
        }
        if let Ok(mut guard) = self.active_session.lock()
            && let Some(prev) = guard.take()
        {
            prev.cancel.store(true, Ordering::Release);
            prev.buffer.cancel();
        }
    }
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
        let output_channels = usize::from(config.channels).max(1);
        let (chunk_tx, chunk_rx) = bounded(AUDIO_CHUNKS);
        let (recycle_tx, recycle_rx) = bounded::<Vec<f32>>(RECYCLE_POOL_CAP);
        let (event_tx, event_rx) = bounded(AUDIO_EVENTS);
        let (terminal_event_tx, terminal_event_rx) = bounded(AUDIO_EVENTS);
        let generation = Arc::new(AtomicU64::new(0));
        let playback_generation = Arc::new(AtomicU64::new(0));
        let rt_generation = Arc::new(AtomicU64::new(0));
        let start_samples = Arc::new(AtomicU64::new(0));
        let paused = Arc::new(AtomicBool::new(false));
        let volume = Arc::new(AtomicU32::new(volume_percent.min(100) as u32));
        let played_samples = Arc::new(AtomicU64::new(0));
        let buffered_samples = Arc::new(AtomicU64::new(0));
        let duration_ms = Arc::new(AtomicU64::new(0));
        let crossfade_ms = Arc::new(AtomicU32::new(0));
        let agc_enabled = Arc::new(AtomicBool::new(false));
        let equalizer =
            crate::audio::equalizer::SharedEqualizer::new_for_rate(output_rate as f32);
        let preamp_db = Arc::new(AtomicU32::new(0.0f32.to_bits()));
        let preamp_mul = Arc::new(AtomicU32::new(1.0f32.to_bits()));
        let speed_rate = Arc::new(AtomicU32::new(1.0f32.to_bits()));

        // В колбэке нельзя устраивать сходку с мьютексами, аудиодрайвер за такое этапирует звук в лагерь 🫩
        let stream = build_stream(
            &device,
            &config,
            sample_format,
            chunk_rx,
            recycle_tx,
            event_tx.clone(),
            terminal_event_tx.clone(),
            Arc::clone(&generation),
            Arc::clone(&playback_generation),
            Arc::clone(&rt_generation),
            Arc::clone(&start_samples),
            Arc::clone(&paused),
            Arc::clone(&volume),
            Arc::clone(&played_samples),
            Arc::clone(&buffered_samples),
            Arc::clone(&duration_ms),
            Arc::clone(&crossfade_ms),
            Arc::clone(&agc_enabled),
            Arc::clone(&equalizer),
            Arc::clone(&preamp_mul),
            Arc::clone(&speed_rate),
        )?;
        stream.play().context("не удалось запустить аудиовыход")?;

        // Единственный управляемый поток-декодер (схема latest-wins):
        // исключает спавн неконтролируемых detached OS-потоков при быстрых seek/переключениях.
        let decode_queue = Arc::new((
            Mutex::new(DecodeWorkerState {
                pending: None,
                shutdown: false,
            }),
            Condvar::new(),
        ));
        let worker_queue = Arc::clone(&decode_queue);
        let worker_chunks = chunk_tx.clone();
        let worker_recycle_rx = recycle_rx.clone();
        let worker_terminal_events = terminal_event_tx.clone();
        let worker_gen = Arc::clone(&generation);
        let worker_start_samples = Arc::clone(&start_samples);
        let worker_played = Arc::clone(&played_samples);
        let worker_buffered = Arc::clone(&buffered_samples);
        let worker_duration = Arc::clone(&duration_ms);
        let decode_worker = thread::Builder::new()
            .name("vessel-audio-decoder".into())
            .spawn(move || {
                loop {
                    let job = {
                        let mut guard = worker_queue.0.lock().unwrap_or_else(|p| p.into_inner());
                        while guard.pending.is_none() && !guard.shutdown {
                            guard = worker_queue
                                .1
                                .wait(guard)
                                .unwrap_or_else(|p| p.into_inner());
                        }
                        if guard.shutdown {
                            break;
                        }
                        guard.pending.take()
                    };
                    let Some(job) = job else {
                        continue;
                    };
                    if worker_gen.load(Ordering::Acquire) != job.generation
                        || job.decoder_cancel.load(Ordering::Acquire)
                    {
                        continue;
                    }
                    let is_file_source = job.source.url.scheme() == "file";
                    let result = decode_source(
                        job.source,
                        job.position_ms,
                        job.generation,
                        &worker_gen,
                        Arc::clone(&job.decoder_cancel),
                        output_rate,
                        output_channels,
                        &worker_chunks,
                        &worker_recycle_rx,
                        &worker_start_samples,
                        &worker_played,
                        &worker_buffered,
                        &worker_duration,
                        job.shared_buffer,
                    );
                    if worker_gen.load(Ordering::Acquire) != job.generation
                        || job.decoder_cancel.load(Ordering::Acquire)
                    {
                        continue;
                    }
                    match result {
                        Ok(()) => {
                            let mut end_chunk = AudioChunk {
                                generation: job.generation,
                                samples: Vec::new(),
                                end: true,
                                reset_played_samples: false,
                            };
                            loop {
                                if worker_gen.load(Ordering::Acquire) != job.generation
                                    || job.decoder_cancel.load(Ordering::Acquire)
                                {
                                    break;
                                }
                                match worker_chunks
                                    .send_timeout(end_chunk, std::time::Duration::from_millis(50))
                                {
                                    Ok(())
                                    | Err(crossbeam_channel::SendTimeoutError::Disconnected(_)) => {
                                        break;
                                    }
                                    Err(crossbeam_channel::SendTimeoutError::Timeout(returned)) => {
                                        end_chunk = returned;
                                    }
                                }
                            }
                        }
                        Err(error) => {
                            let audio_err =
                                crate::audio::AudioError::from_anyhow(&error, is_file_source);
                            let mut failed_ev = (
                                job.generation,
                                job.playback_gen,
                                AudioEvent::Failed(audio_err),
                            );
                            // Гарантированная доставка терминального `AudioEvent::Failed`
                            // (не теряем ошибку из-за `try_send` при заполненном канале).
                            loop {
                                if worker_gen.load(Ordering::Acquire) != job.generation
                                    || job.decoder_cancel.load(Ordering::Acquire)
                                {
                                    break;
                                }
                                match worker_terminal_events
                                    .send_timeout(failed_ev, std::time::Duration::from_millis(50))
                                {
                                    Ok(())
                                    | Err(crossbeam_channel::SendTimeoutError::Disconnected(_)) => {
                                        break;
                                    }
                                    Err(crossbeam_channel::SendTimeoutError::Timeout(returned)) => {
                                        failed_ev = returned;
                                    }
                                }
                            }
                        }
                    }
                }
            })
            .context("не удалось запустить поток декодера аудио")?;

        Ok(Self {
            _stream: stream,
            source: Arc::new(Mutex::new(None)),
            active_session: Arc::new(Mutex::new(None)),
            active_decoder_cancel: Arc::new(Mutex::new(None)),
            decode_queue,
            _decode_worker: Some(decode_worker),
            _chunks: chunk_tx,
            recycle_rx,
            events: event_rx,
            event_tx,
            terminal_events: terminal_event_rx,
            terminal_event_tx,
            generation,
            playback_generation,
            rt_generation,
            start_samples,
            paused,
            volume,
            played_samples,
            buffered_samples,
            duration_ms,
            crossfade_ms,
            agc_enabled,
            equalizer,
            preamp_db,
            preamp_mul,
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

    #[allow(dead_code)]
    pub(crate) fn copy_effects_from(&self, previous: &AudioEngine) {
        self.equalizer.copy_from(&previous.equalizer);
        self.preamp_db
            .store(previous.preamp_db.load(Ordering::Acquire), Ordering::Release);
        self.preamp_mul
            .store(previous.preamp_mul.load(Ordering::Acquire), Ordering::Release);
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
        let mul = if clamped > 0.01 {
            10.0f32.powf(clamped / 20.0)
        } else {
            1.0
        };
        self.preamp_db.store(clamped.to_bits(), Ordering::Release);
        self.preamp_mul.store(mul.to_bits(), Ordering::Release);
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
        let pb_gen = self.playback_generation.load(Ordering::Acquire);
        self.play_at_for_generation(pb_gen, source, 0);
    }

    pub fn play_for_generation(&self, playback_gen: u64, source: PlaybackSource) {
        self.play_at_for_generation(playback_gen, source, 0);
    }

    pub fn play_at(&self, source: PlaybackSource, start_position_ms: u64) {
        let pb_gen = self.playback_generation.load(Ordering::Acquire);
        self.play_at_for_generation(pb_gen, source, start_position_ms);
    }

    pub fn play_at_for_generation(
        &self,
        playback_gen: u64,
        source: PlaybackSource,
        start_position_ms: u64,
    ) {
        const MAX_START_POSITION_MS: u64 = 24 * 3600 * 1000;
        let start_position_ms = start_position_ms.min(MAX_START_POSITION_MS);
        let initial_duration_ms = source.duration_ms.unwrap_or(0);
        if let Ok(mut current) = self.source.lock() {
            *current = Some(source.clone());
        }
        self.playback_generation.store(playback_gen, Ordering::Release);

        // Единый критический участок под `active_session` (без TOCTOU двойного захвата лока).
        let shared_buffer = if let Ok(mut session_guard) = self.active_session.lock() {
            let is_same_track = session_guard.as_ref().is_some_and(|s| {
                s.buffer.url() == source.url.as_str()
                    && s.buffer.headers_match(&source.headers)
                    && !s.buffer.is_blocked()
                    && !s.buffer.is_cancelled()
            });
            if is_same_track {
                session_guard.as_ref().map(|s| Arc::clone(&s.buffer))
            } else {
                if let Some(old_session) = session_guard.take() {
                    old_session.cancel.store(true, Ordering::Release);
                    old_session.buffer.cancel();
                }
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
                            *session_guard = Some(PreloadSession {
                                cancel,
                                buffer: Arc::clone(&buffer),
                                _handle: handle,
                            });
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
            }
        } else {
            None
        };

        self.start_decoder(
            source,
            start_position_ms,
            Some(initial_duration_ms),
            playback_gen,
            shared_buffer,
            false,
        );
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
            .ok_or_else(|| {
                super::types::AudioError::new(
                    super::types::AudioErrorKind::NotPlaying,
                    "сейчас ничего не воспроизводится",
                )
            })?;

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
        let pb_gen = self.playback_generation.load(Ordering::Acquire);
        self.start_decoder(source, position_ms, None, pb_gen, shared_buffer, preserve_pause);
        Ok(())
    }

    pub fn pause(&self) {
        self.paused.store(true, Ordering::Release);
        let event_gen = self.generation.load(Ordering::Acquire);
        let pb_gen = self.playback_generation.load(Ordering::Acquire);
        let _ = self.event_tx.try_send((event_gen, pb_gen, AudioEvent::Paused));
    }

    pub fn resume(&self) {
        self.paused.store(false, Ordering::Release);
        let event_gen = self.generation.load(Ordering::Acquire);
        let pb_gen = self.playback_generation.load(Ordering::Acquire);
        // Не шлём `Playing` на пустом буфере — RT-колбэк сам отправит `Playing`
        // на первом реально отрендеренном кадре (иначе телеметрия считает тишину).
        let ev = if load_buffered_for_gen(&self.buffered_samples, event_gen) > 0 {
            AudioEvent::Playing
        } else {
            AudioEvent::Buffering
        };
        let _ = self.event_tx.try_send((event_gen, pb_gen, ev));
    }

    pub fn toggle_pause(&self) {
        if self.paused.load(Ordering::Acquire) {
            self.resume();
        } else {
            self.pause();
        }
    }

    fn cancel_active_decoder(&self) {
        if let Ok(mut guard) = self.active_decoder_cancel.lock()
            && let Some(prev) = guard.take()
        {
            prev.store(true, Ordering::Release);
        }
    }

    fn drain_stale_events(&self) {
        while self.events.try_recv().is_ok() {}
        let mut preserved_global = Vec::new();
        while let Ok(stamped) = self.terminal_events.try_recv() {
            if stamped.0 == super::output::GLOBAL_EVENT_GEN {
                preserved_global.push(stamped);
            }
        }
        for global in preserved_global {
            let _ = self.terminal_event_tx.try_send(global);
        }
    }

    /// Утилизирует избыточные буферы в recycle-канале на не-RT потоке,
    /// чтобы у RT-колбэка всегда были свободные слоты.
    fn trim_recycle_pool(&self) {
        while self.recycle_rx.len() > AUDIO_CHUNKS {
            if self.recycle_rx.try_recv().is_err() {
                break;
            }
        }
    }

    pub fn stop(&self) {
        let pb_gen = self.playback_generation.load(Ordering::Acquire);
        self.stop_for_generation(pb_gen);
    }

    pub fn stop_for_generation(&self, playback_gen: u64) {
        self.cancel_active_decoder();
        // Очищаем `source` и обновляем `playback_generation`, чтобы seek/previous после Stop
        // никогда не запускал «призрачный» звук с устаревшим поколением.
        if let Ok(mut current) = self.source.lock() {
            *current = None;
        }
        self.playback_generation.store(playback_gen, Ordering::Release);
        self.start_samples.store(0, Ordering::Release);
        let event_gen = self.generation.fetch_add(1, Ordering::AcqRel) + 1;
        self.played_samples.store(0, Ordering::Release);
        self.buffered_samples
            .store(pack_buffered(event_gen, 0), Ordering::Release);
        self.paused.store(false, Ordering::Release);
        self.drain_stale_events();
        self.trim_recycle_pool();
        // Важно: Stop НЕ отменяет буферизацию текущего трека — фоновая загрузка продолжается до конца!
        let _ = self
            .event_tx
            .try_send((event_gen, playback_gen, AudioEvent::Stopped));
    }

    pub fn reset(&self) {
        let pb_gen = self.playback_generation.load(Ordering::Acquire);
        self.reset_for_generation(pb_gen);
    }

    pub fn reset_for_generation(&self, playback_gen: u64) {
        self.cancel_active_decoder();
        self.start_samples.store(0, Ordering::Release);
        self.playback_generation.store(playback_gen, Ordering::Release);
        let new_gen = self.generation.fetch_add(1, Ordering::AcqRel) + 1;
        self.played_samples.store(0, Ordering::Release);
        self.buffered_samples
            .store(pack_buffered(new_gen, 0), Ordering::Release);
        self.duration_ms.store(0, Ordering::Release);
        self.paused.store(false, Ordering::Release);
        self.drain_stale_events();
        self.trim_recycle_pool();
        if let Ok(mut current) = self.source.lock() {
            *current = None;
        }
        // При reset() (сбой трека, PlayWithoutCache, очистка) сбрасываем active_session,
        // чтобы повторный запуск с тем же URL не переиспользовал отравленный буфер.
        if let Ok(mut guard) = self.active_session.lock() {
            if let Some(prev) = guard.take() {
                prev.cancel.store(true, Ordering::Release);
                prev.buffer.cancel();
            }
        }
    }

    pub fn set_volume(&self, volume_percent: u8) {
        self.volume
            .store(volume_percent.min(100) as u32, Ordering::Release);
    }

    pub fn status(&self) -> AudioStatus {
        let samples_per_second = u64::from(self.output_rate) * self.output_channels as u64;
        let cur_gen = self.generation.load(Ordering::Acquire);
        let rt_gen = self.rt_generation.load(Ordering::Acquire);
        let played = if rt_gen == cur_gen {
            self.played_samples.load(Ordering::Acquire)
        } else {
            self.start_samples.load(Ordering::Acquire)
        };
        AudioStatus {
            generation: cur_gen,
            playback_generation: self.playback_generation.load(Ordering::Acquire),
            position_ms: samples_to_ms(played, samples_per_second),
            buffered_ms: samples_to_ms(
                load_buffered_for_gen(&self.buffered_samples, cur_gen),
                samples_per_second,
            ),
            duration_ms: self.duration_ms.load(Ordering::Acquire),
            paused: self.paused.load(Ordering::Acquire),
            volume_percent: self.volume.load(Ordering::Acquire) as u8,
            output_name: self.output_name.clone(),
        }
    }

    pub fn try_event(&self) -> Option<AudioEvent> {
        self.try_event_with_playback_gen().map(|(_, ev)| ev)
    }

    pub fn try_event_with_playback_gen(&self) -> Option<(u64, AudioEvent)> {
        let active_gen = self.generation.load(Ordering::Acquire);
        while let Ok((event_gen, pb_gen, event)) = self.events.try_recv() {
            if event_gen == active_gen || event_gen == super::output::GLOBAL_EVENT_GEN {
                return Some((pb_gen, event));
            }
        }
        while let Ok((event_gen, pb_gen, event)) = self.terminal_events.try_recv() {
            if event_gen == active_gen || event_gen == super::output::GLOBAL_EVENT_GEN {
                return Some((pb_gen, event));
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
        new_duration_ms: Option<u64>,
        playback_gen: u64,
        shared_buffer: Option<Arc<SharedTrackBuffer>>,
        preserve_pause: bool,
    ) {
        self.cancel_active_decoder();
        let decoder_cancel = Arc::new(AtomicBool::new(false));
        if let Ok(mut guard) = self.active_decoder_cancel.lock() {
            *guard = Some(Arc::clone(&decoder_cancel));
        }
        let initial_samples = ((u128::from(position_ms)
            * u128::from(self.output_rate)
            * u128::from(self.output_channels as u64))
            / 1000)
            .min(u128::from(u64::MAX)) as u64;
        // Сначала публикуем `start_samples`, затем инкрементируем `generation`:
        // RT-колбэк при наблюдении нового `generation` гарантированно увидит верное `start_samples`.
        self.start_samples.store(initial_samples, Ordering::Release);
        let generation = self.generation.fetch_add(1, Ordering::AcqRel) + 1;
        if let Some(dur_ms) = new_duration_ms {
            self.duration_ms.store(dur_ms, Ordering::Release);
        }
        self.played_samples.store(initial_samples, Ordering::Release);
        self.buffered_samples
            .store(pack_buffered(generation, 0), Ordering::Release);
        self.paused.store(preserve_pause, Ordering::Release);
        self.drain_stale_events();
        self.trim_recycle_pool();
        if !preserve_pause {
            let _ = self
                .event_tx
                .try_send((generation, playback_gen, AudioEvent::Buffering));
        }

        // Кладём новую задачу в single-worker очередь (latest-wins), не плодя detached-потоки.
        let mut guard = self
            .decode_queue
            .0
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        guard.pending = Some(DecodeJob {
            source,
            position_ms,
            generation,
            playback_gen,
            decoder_cancel,
            shared_buffer,
        });
        self.decode_queue.1.notify_one();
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
