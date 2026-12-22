use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

use anyhow::{Context, Result};
use crossbeam_channel::{Receiver, Sender};
use symphonia::core::{
    codecs::audio::AudioDecoderOptions,
    errors::{Error as SymphoniaError, SeekErrorKind},
    formats::{FormatOptions, SeekMode, SeekTo, TrackType, probe::Hint},
    io::{MediaSourceStream, MediaSourceStreamOptions},
    meta::MetadataOptions,
    units::Time,
};

use crate::model::PlaybackSource;

use super::{
    convert::LinearResampler, http_source::SharedTrackBuffer, media::open_media, output::AudioChunk,
};

const MAX_CONSECUTIVE_DECODE_ERRORS: usize = 64;

#[allow(clippy::too_many_arguments)]
pub(super) fn decode_source(
    source: PlaybackSource,
    position_ms: u64,
    generation: u64,
    current_generation: &AtomicU64,
    cancel: Arc<AtomicBool>,
    output_rate: u32,
    output_channels: usize,
    chunks: &Sender<AudioChunk>,
    recycle_rx: &Receiver<Vec<f32>>,
    start_samples: &AtomicU64,
    played_samples: &AtomicU64,
    buffered_samples: &AtomicU64,
    duration_ms: &AtomicU64,
    shared_buffer: Option<Arc<SharedTrackBuffer>>,
) -> Result<()> {
    if current_generation.load(Ordering::Acquire) != generation || cancel.load(Ordering::Acquire) {
        return Ok(());
    }
    crate::dlog!("[decode][gen{generation}] opening media (pos={position_ms})");
    let media = open_media(&source, position_ms, shared_buffer, Arc::clone(&cancel))?;
    if current_generation.load(Ordering::Acquire) != generation || cancel.load(Ordering::Acquire) {
        return Ok(());
    }
    crate::dlog!("[decode][gen{generation}] media opened");
    let stream = MediaSourceStream::new(
        media.source,
        MediaSourceStreamOptions {
            buffer_len: 64 * 1024,
        },
    );
    let mut hint = Hint::new();
    if let Some(extension) = media.extension.as_deref() {
        hint.with_extension(extension);
    }
    if let Some(mime) = media.mime_type.as_deref() {
        hint.mime_type(mime);
    }
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            stream,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .context("формат аудиопотока не распознан")?;
    if current_generation.load(Ordering::Acquire) != generation {
        return Ok(());
    }
    crate::dlog!("[decode][gen{generation}] probe done");
    let track = format
        .default_track(TrackType::Audio)
        .context("в источнике нет аудиодорожки")?
        .clone();
    let codec = track
        .codec_params
        .as_ref()
        .and_then(|params| params.audio())
        .context("у аудиодорожки нет параметров кодека")?;

    // Длительность от декодера: треки без duration_ms в метаданных (например,
    // импортированные плейлисты) иначе теряют ползунок.
    // Duration хранится в timebase-единицах — конвертируем через time_base в u128 без переполнения.
    let track_duration_ms = match (&track.duration, &track.time_base) {
        (Some(dur), Some(tb)) => {
            duration_ms_from_timebase(dur.get(), tb.numer.get(), tb.denom.get()).unwrap_or(0)
        }
        _ => 0,
    };
    let current_dur = duration_ms.load(Ordering::Acquire);
    let is_file = source.url.scheme() == "file";
    if current_dur == 0 {
        if track_duration_ms > 0 {
            duration_ms.store(track_duration_ms, Ordering::Release);
        }
    } else if is_file && track_duration_ms > current_dur / 2 {
        duration_ms.store(track_duration_ms, Ordering::Release);
    }

    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(codec, &AudioDecoderOptions::default())
        .context("аудиокодек не поддерживается")?;

    let mut pending_reset_played_samples = false;
    if media.seek_in_format {
        if current_generation.load(Ordering::Acquire) != generation {
            return Ok(());
        }
        // Не клэмпим position_ms заранее к track_duration_ms: во фрагментированных
        // fMP4 (SoundCloud) moov содержит длительность только первого фрагмента (~10с),
        // тогда как Symphonia корректно перематывает по всему потоку.
        // Если же запрошенная позиция реально за концом контейнера (как бывает у
        // коротких альтернативных релизов на YouTube), обрабатываем OutOfRange штатно.
        let seconds = (position_ms / 1000) as i64;
        let nanos = ((position_ms % 1000) * 1_000_000) as u32;
        let time = Time::try_new(seconds, nanos).context("позиция перемотки слишком большая")?;
        match format.seek(
            SeekMode::Accurate,
            SeekTo::Time {
                time,
                track_id: Some(track.id),
            },
        ) {
            Ok(_) => {}
            Err(SymphoniaError::SeekError(SeekErrorKind::OutOfRange)) => {
                crate::dlog!(
                    "[decode][gen{generation}] seek {}ms out of range (track_duration={}ms), finishing track cleanly",
                    position_ms,
                    track_duration_ms
                );
                if track_duration_ms > 0 && track_duration_ms > current_dur / 2 {
                    duration_ms.store(track_duration_ms, Ordering::Release);
                    let end_samples = ((u128::from(track_duration_ms)
                        * u128::from(output_rate)
                        * u128::from(output_channels as u64))
                        / 1000)
                        .min(u128::from(u64::MAX)) as u64;
                    played_samples.store(end_samples, Ordering::Release);
                }
                return Ok(());
            }
            Err(SymphoniaError::Unsupported(_)) => {
                return Err(anyhow::anyhow!("источник не поддерживает перемотку"));
            }
            Err(SymphoniaError::IoError(io_err)) => {
                return Err(anyhow::Error::new(io_err).context("ошибка загрузки при перемотке"));
            }
            Err(other) => {
                return Err(anyhow::anyhow!("не удалось перемотать трек: {other}"));
            }
        }
        decoder.reset();
    } else if media.seek_rejected {
        crate::dlog!(
            "[audio] seek {}ms отклонён: источник не seekable, сбрасываю позицию на 0 и играю с начала",
            position_ms
        );
        start_samples.store(0, Ordering::Release);
        played_samples.store(0, Ordering::Release);
        pending_reset_played_samples = true;
    }

    let mut chunk_count: u64 = 0;
    let mut consecutive_decode_errors: usize = 0;
    let mut resampler = LinearResampler::new(output_channels, output_rate);
    let mut scratch_interleaved: Vec<f32> = Vec::new();
    // Выравниваем discard строго по целым кадрам (кратно `output_channels`),
    // чтобы на 44.1 kHz и 5.1/7.1 никогда не происходила инверсия/сдвиг каналов L/R.
    let mut discard_samples = aligned_discard_samples(media.discard_ms, output_rate, output_channels);
    while current_generation.load(Ordering::Acquire) == generation && !cancel.load(Ordering::Acquire)
    {
        let Some(packet) = format
            .next_packet()
            .context("не удалось прочитать аудиопакет")?
        else {
            break;
        };
        if chunk_count == 0 {
            crate::dlog!(
                "[decode][gen{generation}] packet track_id={} (аудио={})",
                packet.track_id,
                packet.track_id == track.id
            );
        }
        if packet.track_id != track.id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(decoded) => {
                consecutive_decode_errors = 0;
                decoded
            }
            Err(SymphoniaError::DecodeError(msg)) => {
                consecutive_decode_errors += 1;
                if consecutive_decode_errors >= MAX_CONSECUTIVE_DECODE_ERRORS {
                    return Err(anyhow::anyhow!(
                        "слишком много подряд ошибок декодирования аудиопакета: {msg}"
                    ));
                }
                continue;
            }
            Err(SymphoniaError::ResetRequired) => {
                decoder.reset();
                resampler.reset();
                continue;
            }
            Err(error) => return Err(error).context("не удалось декодировать аудиопакет"),
        };
        let input_channels = decoded.spec().channels().count();
        let input_rate = decoded.spec().rate();
        let needed = decoded.samples_interleaved();
        if scratch_interleaved.len() != needed {
            scratch_interleaved.resize(needed, 0.0);
        }
        decoded.copy_to_slice_interleaved(&mut scratch_interleaved);
        let mut samples = recycle_rx.try_recv().unwrap_or_default();
        resampler.process_into(
            &scratch_interleaved,
            input_channels,
            input_rate,
            &mut samples,
        );
        if discard_samples > 0 {
            let ch = output_channels.max(1);
            let max_aligned = (samples.len() / ch) * ch;
            let discard = ((discard_samples as usize).min(max_aligned) / ch) * ch;
            if discard > 0 {
                samples.drain(..discard);
                discard_samples = discard_samples.saturating_sub(discard as u64);
            }
            if samples.is_empty() {
                continue;
            }
        }
        let sample_count = samples.len() as u64;
        if chunk_count == 0 {
            crate::dlog!(
                "[decode][gen{generation}] sending FIRST chunk ({} samples)",
                sample_count
            );
        }
        let mut pending = AudioChunk {
            generation,
            samples,
            end: false,
            reset_played_samples: pending_reset_played_samples,
        };
        pending_reset_played_samples = false;
        // Атомарно увеличиваем buffered_samples строго для своего поколения (CAS по тегу поколения)
        // ДО публикации в канал, с откатом при отмене/отключении.
        let added_buf = super::engine::add_buffered_for_gen(
            buffered_samples,
            generation,
            sample_count,
        );
        if !added_buf {
            break;
        }
        let mut sent = false;
        loop {
            if current_generation.load(Ordering::Acquire) != generation
                || cancel.load(Ordering::Acquire)
            {
                break;
            }
            match chunks.send_timeout(pending, std::time::Duration::from_millis(50)) {
                Ok(()) => {
                    sent = true;
                    break;
                }
                Err(crossbeam_channel::SendTimeoutError::Timeout(returned)) => {
                    pending = returned;
                }
                Err(crossbeam_channel::SendTimeoutError::Disconnected(_)) => {
                    break;
                }
            }
        }
        if !sent {
            super::engine::sub_buffered_for_gen(buffered_samples, generation, sample_count);
            break;
        }
        if chunk_count == 0 {
            crate::dlog!("[decode][gen{generation}] FIRST CHUNK SENT");
        }
        chunk_count += 1;
    }

    // Довыводим финальный дробный кадр ресемплера в конце потока (EOF).
    if current_generation.load(Ordering::Acquire) == generation && !cancel.load(Ordering::Acquire) {
        let mut tail = recycle_rx.try_recv().unwrap_or_default();
        tail.clear();
        resampler.flush_into(&mut tail);
        if discard_samples > 0 && !tail.is_empty() {
            let discard = (discard_samples as usize).min(tail.len());
            tail.drain(..discard);
        }
        if !tail.is_empty() {
            let tail_count = tail.len() as u64;
            let mut pending = AudioChunk {
                generation,
                samples: tail,
                end: false,
                reset_played_samples: pending_reset_played_samples,
            };
            let added_tail = super::engine::add_buffered_for_gen(
                buffered_samples,
                generation,
                tail_count,
            );
            if added_tail {
                let mut tail_sent = false;
                loop {
                    if current_generation.load(Ordering::Acquire) != generation
                        || cancel.load(Ordering::Acquire)
                    {
                        break;
                    }
                    match chunks.send_timeout(pending, std::time::Duration::from_millis(50)) {
                        Ok(()) => {
                            tail_sent = true;
                            break;
                        }
                        Err(crossbeam_channel::SendTimeoutError::Timeout(returned)) => {
                            pending = returned;
                        }
                        Err(crossbeam_channel::SendTimeoutError::Disconnected(_)) => {
                            break;
                        }
                    }
                }
                if !tail_sent {
                    super::engine::sub_buffered_for_gen(buffered_samples, generation, tail_count);
                }
            }
        }
    }
    Ok(())
}

pub(crate) fn aligned_discard_samples(
    discard_ms: u64,
    output_rate: u32,
    output_channels: usize,
) -> u64 {
    let ch = output_channels.max(1) as u64;
    let discard_frames = discard_ms.saturating_mul(output_rate as u64) / 1000;
    discard_frames.saturating_mul(ch)
}

pub(crate) fn duration_ms_from_timebase(duration: u64, numer: u32, denom: u32) -> Option<u64> {
    if denom == 0 {
        return None;
    }
    let ms = (u128::from(duration) * u128::from(numer) * 1000) / u128::from(denom);
    u64::try_from(ms).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duration_ms_from_timebase_handles_overflow_safely() {
        assert_eq!(duration_ms_from_timebase(48_000 * 180, 1, 48_000), Some(180_000));
        assert_eq!(duration_ms_from_timebase(u64::MAX, u32::MAX, 1), None);
        assert_eq!(duration_ms_from_timebase(u64::MAX, 1, 1000), Some(u64::MAX));
        assert_eq!(duration_ms_from_timebase(1000, 1, 0), None);
    }

    #[test]
    fn d2_discard_samples_always_aligned_to_channel_frames() {
        for &rate in &[44_100u32, 48_000, 96_000] {
            for &ch in &[1usize, 2, 6, 8] {
                for &ms in &[0u64, 1, 3, 7, 13, 333, 1234, 9999] {
                    let s = aligned_discard_samples(ms, rate, ch);
                    assert_eq!(
                        s % (ch as u64),
                        0,
                        "discard_samples={s} not aligned to {ch}ch at {rate}Hz for {ms}ms"
                    );
                }
            }
        }
    }
}
