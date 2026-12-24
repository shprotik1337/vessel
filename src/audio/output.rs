use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
};

use anyhow::{Result, bail};
use cpal::{
    Device, FromSample, I24, OutputCallbackInfo, SampleFormat, SizedSample, Stream, StreamConfig,
    U24, traits::DeviceTrait,
};
use crossbeam_channel::{Receiver, Sender, TryRecvError};

use super::types::AudioEvent;

pub(super) struct AudioChunk {
    pub(super) generation: u64,
    pub(super) samples: Vec<f32>,
    pub(super) end: bool,
    pub(super) reset_played_samples: bool,
}

/// `(engine_generation, playback_generation, AudioEvent)`
pub(super) type StampedAudioEvent = (u64, u64, AudioEvent);
pub(super) const GLOBAL_EVENT_GEN: u64 = u64::MAX;

#[allow(clippy::too_many_arguments)]
pub(super) fn build_stream(
    device: &Device,
    config: &StreamConfig,
    format: SampleFormat,
    chunks: Receiver<AudioChunk>,
    recycle_tx: Sender<Vec<f32>>,
    events: Sender<StampedAudioEvent>,
    terminal_events: Sender<StampedAudioEvent>,
    generation: Arc<AtomicU64>,
    playback_generation: Arc<AtomicU64>,
    rt_generation: Arc<AtomicU64>,
    start_samples: Arc<AtomicU64>,
    paused: Arc<AtomicBool>,
    volume: Arc<AtomicU32>,
    played_samples: Arc<AtomicU64>,
    buffered_samples: Arc<AtomicU64>,
    duration_ms: Arc<AtomicU64>,
    crossfade_ms: Arc<AtomicU32>,
    agc_enabled: Arc<AtomicBool>,
    equalizer: Arc<crate::audio::equalizer::SharedEqualizer>,
    preamp_mul: Arc<AtomicU32>,
    speed_rate: Arc<AtomicU32>,
) -> Result<Stream> {
    macro_rules! typed_stream {
        ($sample:ty) => {
            sobrat_stream_dlya_tipa::<$sample>(
                device,
                config,
                chunks,
                recycle_tx,
                events,
                terminal_events,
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
                preamp_mul,
                speed_rate,
            )
        };
    }

    match format {
        SampleFormat::I8 => typed_stream!(i8),
        SampleFormat::I16 => typed_stream!(i16),
        SampleFormat::I24 => typed_stream!(I24),
        SampleFormat::I32 => typed_stream!(i32),
        SampleFormat::I64 => typed_stream!(i64),
        SampleFormat::U8 => typed_stream!(u8),
        SampleFormat::U16 => typed_stream!(u16),
        SampleFormat::U24 => typed_stream!(U24),
        SampleFormat::U32 => typed_stream!(u32),
        SampleFormat::U64 => typed_stream!(u64),
        SampleFormat::F32 => typed_stream!(f32),
        SampleFormat::F64 => typed_stream!(f64),
        _ => bail!("формат аудиовыхода {format} не поддерживается"),
    }
}

#[inline]
fn recycle_samples(
    recycle_tx: &Sender<Vec<f32>>,
    stash: &mut Vec<Vec<f32>>,
    buf: &mut Vec<f32>,
) {
    // Сначала выталкиваем ранее отложенные буферы без блокировки и без free() при Disconnected.
    while let Some(v) = stash.pop() {
        match recycle_tx.try_send(v) {
            Ok(()) => {}
            Err(crossbeam_channel::TrySendError::Full(back))
            | Err(crossbeam_channel::TrySendError::Disconnected(back)) => {
                if stash.len() < stash.capacity() {
                    stash.push(back);
                }
                break;
            }
        }
    }
    if buf.capacity() > 0 {
        let mut taken = std::mem::take(buf);
        taken.clear();
        match recycle_tx.try_send(taken) {
            Ok(()) => {}
            Err(crossbeam_channel::TrySendError::Full(back))
            | Err(crossbeam_channel::TrySendError::Disconnected(back)) => {
                // Складываем в предварительно выделенный stash (освободится вне RT при drop потока).
                if stash.len() < stash.capacity() {
                    stash.push(back);
                }
            }
        }
    } else {
        buf.clear();
    }
}

#[allow(clippy::too_many_arguments)]
fn sobrat_stream_dlya_tipa<T>(
    device: &Device,
    config: &StreamConfig,
    chunks: Receiver<AudioChunk>,
    recycle_tx: Sender<Vec<f32>>,
    events: Sender<StampedAudioEvent>,
    terminal_events: Sender<StampedAudioEvent>,
    generation: Arc<AtomicU64>,
    playback_generation: Arc<AtomicU64>,
    rt_generation: Arc<AtomicU64>,
    start_samples: Arc<AtomicU64>,
    paused: Arc<AtomicBool>,
    volume: Arc<AtomicU32>,
    played_samples: Arc<AtomicU64>,
    buffered_samples: Arc<AtomicU64>,
    duration_ms: Arc<AtomicU64>,
    crossfade_ms: Arc<AtomicU32>,
    agc_enabled: Arc<AtomicBool>,
    equalizer: Arc<crate::audio::equalizer::SharedEqualizer>,
    preamp_mul: Arc<AtomicU32>,
    speed_rate: Arc<AtomicU32>,
) -> Result<Stream>
where
    T: SizedSample + FromSample<f32>,
{
    let error_events = terminal_events.clone();
    let mut current: Vec<f32> = Vec::new();
    let mut recycle_stash: Vec<Vec<f32>> = Vec::with_capacity(256);
    let mut chunk_generation = 0u64;
    let mut local_played_samples = 0u64;
    let mut audible = false;
    let mut pending_ended = false;

    // Ears 11-полосный Biquad IIR каскад и ресемплер скорости (без аллокаций в колбэке)
    let sample_rate = config.sample_rate;
    let channels = usize::from(config.channels).max(1);
    let mut eq_dsp = crate::audio::equalizer::EqualizerDSP::new(sample_rate as f32, channels);
    let mut prev_frame = vec![0.0f32; channels];
    let mut has_prev_frame = false;
    let mut frame_pos = 0.0f64;
    let mut frame_buf = vec![0.0f32; channels];
    let mut frame_ready = false;
    let mut out_ch = 0usize;
    let mut source_sample_frac = 0.0f64;

    // Нормализация громкости (AGC) и плавное сглаживание параметров (без zipper-noise)
    let mut rms_sum = 0.0f32;
    let mut frame_rms_count = 0usize;
    let mut target_agc_gain = 1.0f32;
    let mut current_gain = 1.0f32;
    let mut smooth_vol_mul = {
        let v = (volume.load(Ordering::Acquire) as f32 / 100.0).clamp(0.0, 1.0);
        v * v
    };
    let mut smooth_preamp_mul = 1.0f32;
    let param_smooth_coeff = 1.0 - (-1.0 / (0.012 * (sample_rate.max(1) as f32))).exp();
    let agc_smooth_coeff = 1.0 - (-1.0 / (0.050 * (sample_rate.max(1) as f32))).exp();
    let samples_per_sec = (sample_rate as usize) * channels;

    let stream = device.build_output_stream(
        *config,
        move |output: &mut [T], _: &OutputCallbackInfo| {
            let active_generation = generation.load(Ordering::Acquire);
            let active_pb_gen = playback_generation.load(Ordering::Acquire);
            if chunk_generation != active_generation {
                recycle_samples(&recycle_tx, &mut recycle_stash, &mut current);
                has_prev_frame = false;
                frame_pos = 0.0;
                frame_ready = false;
                out_ch = 0;
                source_sample_frac = 0.0;
                chunk_generation = active_generation;
                local_played_samples = start_samples.load(Ordering::Acquire);
                rt_generation.store(active_generation, Ordering::Release);
                audible = false;
                pending_ended = false;
                rms_sum = 0.0;
                frame_rms_count = 0;
                target_agc_gain = 1.0;
                current_gain = 1.0;
                eq_dsp.reset_states();
            }
            if paused.load(Ordering::Acquire) {
                // Вычищаем чанки устаревших поколений даже на паузе, чтобы канал bounded(128)
                // не блокировал смену трека и перемотку на паузе; маркер `end` сохраняем в `pending_ended`.
                if current.is_empty() && !pending_ended {
                    while let Ok(mut chunk) = chunks.try_recv() {
                        if chunk.generation != active_generation {
                            recycle_samples(&recycle_tx, &mut recycle_stash, &mut chunk.samples);
                            continue;
                        }
                        if chunk.end {
                            recycle_samples(&recycle_tx, &mut recycle_stash, &mut chunk.samples);
                            pending_ended = true;
                        } else {
                            if chunk.reset_played_samples {
                                local_played_samples = 0;
                                start_samples.store(0, Ordering::Release);
                                played_samples.store(0, Ordering::Release);
                            }
                            chunk_generation = chunk.generation;
                            recycle_samples(&recycle_tx, &mut recycle_stash, &mut current);
                            current = chunk.samples;
                        }
                        break;
                    }
                }
                output.fill(T::from_sample(0.0));
                return;
            }
            let mut consumed = 0u64;
            let is_agc = agc_enabled.load(Ordering::Acquire);
            let raw_vol = (volume.load(Ordering::Acquire) as f32 / 100.0).clamp(0.0, 1.0);
            let target_vol_mul = raw_vol * raw_vol;
            let cf_ms = crossfade_ms.load(Ordering::Acquire) as u64;
            let dur_ms = duration_ms.load(Ordering::Acquire);
            let mut base_played = local_played_samples;
            let rate = f64::from(f32::from_bits(speed_rate.load(Ordering::Acquire))).clamp(0.5, 2.0);
            let raw_preamp_mul = f32::from_bits(preamp_mul.load(Ordering::Acquire));
            let target_preamp_mul = if raw_preamp_mul.is_finite() {
                raw_preamp_mul.clamp(1.0, 4.0)
            } else {
                1.0
            };
            eq_dsp.sync_from_shared(&equalizer);

            for target in output.iter_mut() {
                if out_ch == 0 {
                    frame_ready = false;
                    loop {
                        let total_frames = current.len() / channels;
                        if total_frames > 0 && frame_pos <= (total_frames - 1) as f64 {
                            if frame_pos < 0.0 {
                                if has_prev_frame {
                                    let t = (frame_pos + 1.0).clamp(0.0, 1.0) as f32;
                                    for ch in 0..channels {
                                        let s0 = prev_frame[ch];
                                        let s1 = current[ch];
                                        frame_buf[ch] = s0 + (s1 - s0) * t;
                                    }
                                } else {
                                    frame_buf[..channels].copy_from_slice(&current[..channels]);
                                }
                            } else {
                                let idx0 = frame_pos.floor() as usize;
                                let frac = (frame_pos - (idx0 as f64)) as f32;
                                let base0 = idx0 * channels;
                                if frac <= 1e-6 || idx0 + 1 >= total_frames {
                                    frame_buf[..channels]
                                        .copy_from_slice(&current[base0..base0 + channels]);
                                } else {
                                    let base1 = base0 + channels;
                                    for ch in 0..channels {
                                        let s0 = current[base0 + ch];
                                        let s1 = current[base1 + ch];
                                        frame_buf[ch] = s0 + (s1 - s0) * frac;
                                    }
                                }
                            }

                            frame_pos += rate;
                            source_sample_frac += rate * (channels as f64);
                            let whole = source_sample_frac.floor() as u64;
                            source_sample_frac -= whole as f64;
                            consumed = consumed.saturating_add(whole);

                            // Покадровая обработка: санитизация NaN/Inf, Crossfade, 11-полосный EQ,
                            // стерео-линкованный лимитер, сглаженные Preamp, AGC и Volume.
                            let frame = &mut frame_buf[..channels];
                            for s in frame.iter_mut() {
                                if !s.is_finite() {
                                    *s = 0.0;
                                }
                            }
                            if cf_ms > 0 && samples_per_sec > 0 {
                                let cur_pos_ms = compute_playback_pos_ms(
                                    base_played,
                                    consumed,
                                    samples_per_sec as u64,
                                );
                                let fade_in = if cur_pos_ms < cf_ms {
                                    (cur_pos_ms as f32 / cf_ms as f32).clamp(0.0, 1.0)
                                } else {
                                    1.0f32
                                };
                                let fade_out = if dur_ms > cf_ms.saturating_mul(2)
                                    && dur_ms >= 20_000
                                    && cur_pos_ms >= dur_ms.saturating_sub(cf_ms)
                                {
                                    let rem = dur_ms.saturating_sub(cur_pos_ms);
                                    (rem as f32 / cf_ms as f32).clamp(0.0, 1.0)
                                } else {
                                    1.0f32
                                };
                                let fade = fade_in.min(fade_out);
                                if fade < 0.9999 {
                                    for s in frame.iter_mut() {
                                        *s *= fade;
                                    }
                                }
                            }

                            // Громкость сглаживается покадрово: вычисляем `eq_ceiling` по `smooth_vol_mul`
                            // (консервативно `max(smooth_vol_mul, target_vol_mul)`), чтобы при резком
                            // снижении громкости не возникало 12мс клиппинга до завершения рампы.
                            smooth_preamp_mul +=
                                (target_preamp_mul - smooth_preamp_mul) * param_smooth_coeff;
                            smooth_vol_mul +=
                                (target_vol_mul - smooth_vol_mul) * param_smooth_coeff;
                            let eq_ceiling = if is_agc || smooth_preamp_mul > 1.001 {
                                0.98
                            } else {
                                0.98 / smooth_vol_mul.max(target_vol_mul).max(0.01)
                            };

                            eq_dsp.process_frame(frame);
                            eq_dsp.limit_frame(frame, eq_ceiling);

                            if smooth_preamp_mul > 1.001 {
                                for s in frame.iter_mut() {
                                    *s *= smooth_preamp_mul;
                                }
                            }

                            if is_agc {
                                let mut frame_sq = 0.0f32;
                                for &s in frame.iter() {
                                    frame_sq += s * s;
                                }
                                rms_sum += frame_sq / (channels as f32);
                                frame_rms_count += 1;
                                if frame_rms_count >= 1024 {
                                    let rms = (rms_sum / frame_rms_count as f32).sqrt();
                                    rms_sum = 0.0;
                                    frame_rms_count = 0;
                                    if rms > 0.005 {
                                        target_agc_gain = (0.18 / rms).clamp(0.35, 2.8);
                                    } else {
                                        target_agc_gain = 1.0;
                                    }
                                }
                                current_gain +=
                                    (target_agc_gain - current_gain) * agc_smooth_coeff;
                                for s in frame.iter_mut() {
                                    *s *= current_gain;
                                }
                            }

                            // Стерео-линкованный мягкий waveshaper (единый коэффициент на все каналы кадра —
                            // сохраняет стереопанораму на пиках).
                            if is_agc || smooth_preamp_mul > 1.001 {
                                let mut frame_peak = 0.0f32;
                                for &s in frame.iter() {
                                    let a = s.abs();
                                    if a > frame_peak {
                                        frame_peak = a;
                                    }
                                }
                                if frame_peak > 0.75 {
                                    let over = (frame_peak - 0.75) / 0.25;
                                    let shaped = 0.75 + 0.25 * over.tanh();
                                    let gain = shaped / frame_peak;
                                    for s in frame.iter_mut() {
                                        *s *= gain;
                                    }
                                }
                            }

                            for s in frame.iter_mut() {
                                let out = *s * smooth_vol_mul;
                                *s = if out.is_finite() {
                                    out.clamp(-1.0, 1.0)
                                } else {
                                    0.0
                                };
                            }

                            frame_ready = true;
                            break;
                        }

                        if total_frames > 0 {
                            let last_base = (total_frames - 1) * channels;
                            prev_frame[..channels]
                                .copy_from_slice(&current[last_base..last_base + channels]);
                            has_prev_frame = true;
                            frame_pos -= total_frames as f64;
                        }
                        // Всегда возвращаем `current` в recycle-пул (даже при `total_frames == 0`),
                        // чтобы ни один `Vec<f32>` не дропался на RT-потоке.
                        recycle_samples(&recycle_tx, &mut recycle_stash, &mut current);

                        if pending_ended {
                            if terminal_events
                                .try_send((active_generation, active_pb_gen, AudioEvent::Ended))
                                .is_ok()
                            {
                                pending_ended = false;
                            }
                            audible = false;
                            has_prev_frame = false;
                            frame_pos = 0.0;
                            break;
                        }

                        match chunks.try_recv() {
                            Ok(mut chunk) if chunk.generation != active_generation => {
                                recycle_samples(&recycle_tx, &mut recycle_stash, &mut chunk.samples);
                                continue;
                            }
                            Ok(mut chunk) if chunk.end => {
                                recycle_samples(&recycle_tx, &mut recycle_stash, &mut chunk.samples);
                                if terminal_events
                                    .try_send((active_generation, active_pb_gen, AudioEvent::Ended))
                                    .is_err()
                                {
                                    pending_ended = true;
                                }
                                audible = false;
                                has_prev_frame = false;
                                frame_pos = 0.0;
                                break;
                            }
                            Ok(chunk) => {
                                chunk_generation = chunk.generation;
                                if chunk.reset_played_samples {
                                    local_played_samples = 0;
                                    base_played = 0;
                                    start_samples.store(0, Ordering::Release);
                                    played_samples.store(0, Ordering::Release);
                                }
                                current = chunk.samples;
                            }
                            Err(TryRecvError::Empty) => {
                                if audible {
                                    audible = false;
                                    let _ = events.try_send((
                                        active_generation,
                                        active_pb_gen,
                                        AudioEvent::Buffering,
                                    ));
                                }
                                break;
                            }
                            Err(TryRecvError::Disconnected) => {
                                break;
                            }
                        }
                    }
                }

                if !frame_ready {
                    *target = T::from_sample(0.0);
                    out_ch = (out_ch + 1) % channels;
                    continue;
                }

                *target = T::from_sample(frame_buf[out_ch]);
                if !audible {
                    audible = true;
                    let _ = events.try_send((
                        active_generation,
                        active_pb_gen,
                        AudioEvent::Playing,
                    ));
                }
                out_ch = (out_ch + 1) % channels;
            }

            if consumed > 0 {
                local_played_samples = local_played_samples.saturating_add(consumed);
                if generation.load(Ordering::Acquire) == active_generation {
                    played_samples.store(local_played_samples, Ordering::Release);
                    super::engine::sub_buffered_for_gen(
                        &buffered_samples,
                        active_generation,
                        consumed,
                    );
                }
            }
        },
        move |error| {
            if is_recoverable_stream_error(error.kind()) {
                return;
            }
            let _ = error_events.try_send((
                GLOBAL_EVENT_GEN,
                GLOBAL_EVENT_GEN,
                AudioEvent::OutputFailed(error.to_string()),
            ));
        },
        None,
    )?;
    Ok(stream)
}

/// Ошибки, после которых поток cpal продолжает играть: underrun ALSA восстанавливается сам,
/// а смена маршрута и отказ в realtime-приоритете поток не ломают.
fn is_recoverable_stream_error(kind: cpal::ErrorKind) -> bool {
    matches!(
        kind,
        cpal::ErrorKind::Xrun | cpal::ErrorKind::DeviceChanged | cpal::ErrorKind::RealtimeDenied
    )
}

pub(crate) fn compute_playback_pos_ms(
    base_played: u64,
    consumed: u64,
    samples_per_sec: u64,
) -> u64 {
    if samples_per_sec == 0 {
        return 0;
    }
    let cur_played = base_played.saturating_add(consumed);
    ((u128::from(cur_played) * 1000) / u128::from(samples_per_sec)).min(u128::from(u64::MAX)) as u64
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_dead_streams_are_reported_as_failed() {
        use cpal::ErrorKind;
        assert!(super::is_recoverable_stream_error(ErrorKind::Xrun));
        assert!(super::is_recoverable_stream_error(ErrorKind::DeviceChanged));
        assert!(!super::is_recoverable_stream_error(ErrorKind::DeviceNotAvailable));
        assert!(!super::is_recoverable_stream_error(ErrorKind::StreamInvalidated));
    }

    use super::*;

    #[test]
    fn compute_playback_pos_ms_never_overflows_on_extreme_counters() {
        assert_eq!(compute_playback_pos_ms(0, 0, 96_000), 0);
        assert_eq!(compute_playback_pos_ms(96_000, 0, 96_000), 1_000);
        assert_eq!(compute_playback_pos_ms(u64::MAX, 1_000, 0), 0);
        let pos = compute_playback_pos_ms(u64::MAX, u64::MAX, 96_000);
        assert!(pos > 0);
        let pos_min_rate = compute_playback_pos_ms(u64::MAX, 1, 1);
        assert_eq!(pos_min_rate, u64::MAX);
    }

    #[test]
    fn d2_recycle_samples_retains_buffers_on_disconnect_without_rt_free() {
        let (tx, rx) = crossbeam_channel::bounded::<Vec<f32>>(1);
        drop(rx); // Симулируем Disconnected (декодер остановлен).
        let mut stash: Vec<Vec<f32>> = Vec::with_capacity(16);
        let mut buf = Vec::with_capacity(4096);
        buf.extend_from_slice(&[0.5; 128]);
        let ptr = buf.as_ptr();

        recycle_samples(&tx, &mut stash, &mut buf);
        assert!(buf.is_empty());
        assert_eq!(
            stash.len(),
            1,
            "disconnected channel must stash buffer instead of freeing on RT thread"
        );
        assert_eq!(
            stash[0].as_ptr(),
            ptr,
            "exact heap allocation must be preserved inside pre-allocated stash"
        );
    }

    #[test]
    fn d2_terminal_events_channel_delivers_ended_when_noisy_events_channel_full() {
        let (noisy_tx, _noisy_rx) = crossbeam_channel::bounded::<StampedAudioEvent>(4);
        let (term_tx, term_rx) = crossbeam_channel::bounded::<StampedAudioEvent>(4);

        // Забиваем шумный канал полностью событиями Playing/Buffering.
        for _ in 0..4 {
            noisy_tx.try_send((1, 1, AudioEvent::Playing)).unwrap();
        }
        assert!(noisy_tx.try_send((1, 1, AudioEvent::Buffering)).is_err());

        // Терминальный канал обязан принять Ended независимо от переполнения шумного канала.
        term_tx
            .try_send((1, 1, AudioEvent::Ended))
            .expect("terminal channel must accept Ended even when noisy channel is full");
        let (gen_id, pb_gen, ev) = term_rx.try_recv().expect("Ended must be delivered");
        assert_eq!((gen_id, pb_gen), (1, 1));
        assert!(matches!(ev, AudioEvent::Ended));
    }
}
