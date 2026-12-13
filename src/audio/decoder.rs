use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

use anyhow::{Context, Result};
use crossbeam_channel::Sender;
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
    convert::convert_audio, http_source::SharedTrackBuffer, media::open_media, output::AudioChunk,
};

#[allow(clippy::too_many_arguments)]
pub(super) fn decode_source(
    source: PlaybackSource,
    position_ms: u64,
    generation: u64,
    current_generation: &AtomicU64,
    output_rate: u32,
    output_channels: usize,
    chunks: &Sender<AudioChunk>,
    played_samples: &AtomicU64,
    buffered_samples: &AtomicU64,
    duration_ms: &AtomicU64,
    shared_buffer: Option<Arc<SharedTrackBuffer>>,
) -> Result<()> {
    if current_generation.load(Ordering::Acquire) != generation {
        return Ok(());
    }
    crate::dlog!("[decode][gen{generation}] opening media (pos={position_ms})");
    let media = open_media(&source, position_ms, shared_buffer)?;
    if current_generation.load(Ordering::Acquire) != generation {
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
                return Err(anyhow::anyhow!("ошибка загрузки при перемотке: {io_err}"));
            }
            Err(other) => {
                return Err(anyhow::anyhow!("не удалось перемотать трек: {other}"));
            }
        }
        decoder.reset();
    } else if position_ms > 0 {
        crate::dlog!(
            "[audio] seek {}ms отклонён: источник не seekable, играю с начала",
            position_ms
        );
    }

    let mut chunk_count: u64 = 0;
    let mut discard_samples = media
        .discard_ms
        .saturating_mul(output_rate as u64)
        .saturating_mul(output_channels as u64)
        / 1000;
    while current_generation.load(Ordering::Acquire) == generation {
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
            Ok(decoded) => decoded,
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(SymphoniaError::ResetRequired) => {
                decoder.reset();
                continue;
            }
            Err(error) => return Err(error).context("не удалось декодировать аудиопакет"),
        };
        let input_channels = decoded.spec().channels().count();
        let input_rate = decoded.spec().rate();
        let mut samples = vec![0.0; decoded.samples_interleaved()];
        decoded.copy_to_slice_interleaved(&mut samples);
        let mut samples = convert_audio(
            &samples,
            input_channels,
            input_rate,
            output_channels,
            output_rate,
        );
        if discard_samples > 0 {
            let discard = (discard_samples as usize).min(samples.len());
            samples.drain(..discard);
            discard_samples -= discard as u64;
            if samples.is_empty() {
                continue;
            }
        }
        let sample_count = samples.len() as u64;
        buffered_samples.fetch_add(sample_count, Ordering::AcqRel);
        if chunk_count == 0 {
            crate::dlog!(
                "[decode][gen{generation}] sending FIRST chunk ({} samples)",
                sample_count
            );
        }
        if chunks
            .send(AudioChunk {
                generation,
                samples,
                end: false,
            })
            .is_err()
        {
            break;
        }
        if chunk_count == 0 {
            crate::dlog!("[decode][gen{generation}] FIRST CHUNK SENT");
        }
        chunk_count += 1;
    }
    Ok(())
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
}
