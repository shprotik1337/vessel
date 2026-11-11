use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use anyhow::{Context, Result};
use crossbeam_channel::Sender;
use symphonia::core::{
    codecs::audio::AudioDecoderOptions,
    errors::Error as SymphoniaError,
    formats::{FormatOptions, SeekMode, SeekTo, TrackType, probe::Hint},
    io::{MediaSourceStream, MediaSourceStreamOptions},
    meta::MetadataOptions,
    units::Time,
};

use crate::model::PlaybackSource;

use super::{
    convert::convert_audio, media::open_media, output::AudioChunk, session::TrackStreamingSession,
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
    buffered_samples: &AtomicU64,
    duration_ms: &AtomicU64,
    session: Option<Arc<TrackStreamingSession>>,
) -> Result<()> {
    if current_generation.load(Ordering::Acquire) != generation {
        return Ok(());
    }
    crate::dlog!("[decode][gen{generation}] opening media (pos={position_ms})");
    let media = open_media(&source, position_ms, session.as_deref())?;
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
    // Duration хранится в timebase-единицах — конвертируем через time_base.
    let track_duration_ms = match (&track.duration, &track.time_base) {
        (Some(dur), Some(tb)) if tb.denom.get() > 0 => {
            (dur.get() as u64 * u64::from(tb.numer.get()) * 1000) / u64::from(tb.denom.get())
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
        let seconds = (position_ms / 1000) as i64;
        let nanos = ((position_ms % 1000) * 1_000_000) as u32;
        if let Some(time) = Time::try_new(seconds, nanos) {
            // Двухуровневый seek:
            // 1. Сначала пробуем точный покадровый Accurate seek.
            // 2. Если у потока нет Xing/TOC таблицы (характерно для сетевых MP3) — мягкий фоллбек на Coarse (по битрейту).
            let seek_res = format
                .seek(
                    SeekMode::Accurate,
                    SeekTo::Time {
                        time,
                        track_id: Some(track.id),
                    },
                )
                .or_else(|err| {
                    crate::dlog!("[audio] accurate seek failed ({err:?}), fallback to coarse");
                    format.seek(
                        SeekMode::Coarse,
                        SeekTo::Time {
                            time,
                            track_id: Some(track.id),
                        },
                    )
                });
            if seek_res.is_ok() {
                decoder.reset();
            } else {
                crate::dlog!(
                    "[audio] перемотка не поддержана форматом, продолжаем воспроизведение"
                );
            }
        }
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
        if current_generation.load(Ordering::Acquire) != generation {
            break;
        }
        if let Some(ref sess) = session {
            if sess.cancel_token.is_cancelled() {
                break;
            }
        }

        let sample_count = samples.len() as u64;
        if chunk_count == 0 {
            crate::dlog!(
                "[decode][gen{generation}] sending FIRST chunk ({} samples)",
                sample_count
            );
        }

        let mut chunk_to_send = Some(AudioChunk {
            generation,
            samples,
            end: false,
        });

        let mut sent = false;
        while let Some(chunk) = chunk_to_send.take() {
            if current_generation.load(Ordering::Acquire) != generation {
                break;
            }
            if let Some(ref sess) = session {
                if sess.cancel_token.is_cancelled() {
                    break;
                }
            }

            match chunks.send_timeout(chunk, Duration::from_millis(50)) {
                Ok(()) => {
                    sent = true;
                    break;
                }
                Err(crossbeam_channel::SendTimeoutError::Timeout(unsent)) => {
                    chunk_to_send = Some(unsent);
                }
                Err(crossbeam_channel::SendTimeoutError::Disconnected(_)) => {
                    break;
                }
            }
        }

        if !sent {
            break;
        }

        // Защита Task D: увеличиваем buffered_samples ТОЛЬКО после успешной отправки чанка
        // и только если поколение остаётся актуальным
        if current_generation.load(Ordering::Acquire) == generation {
            buffered_samples.fetch_add(sample_count, Ordering::AcqRel);
        }

        if chunk_count == 0 {
            crate::dlog!("[decode][gen{generation}] FIRST CHUNK SENT");
        }
        chunk_count += 1;
    }
    Ok(())
}
