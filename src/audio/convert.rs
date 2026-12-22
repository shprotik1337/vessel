const MIN_AUDIO_RATE_HZ: u32 = 4_000;
const MAX_AUDIO_RATE_HZ: u32 = 384_000;
const MAX_OUTPUT_FRAMES: usize = 4 * 1024 * 1024;

/// Потоковый линейный ресемплер с сохранением дробной фазы и последнего кадра
/// между последовательными пакетами декодера (убирает фазовые щелчки на стыках
/// пакетов при конвертации 44.1 kHz -> 48 kHz и т.п.).
pub(super) struct LinearResampler {
    input_channels: usize,
    input_rate: u32,
    output_channels: usize,
    output_rate: u32,
    phase: f64,
    prev_frame: Vec<f32>,
    has_prev: bool,
}

impl LinearResampler {
    pub(super) fn new(output_channels: usize, output_rate: u32) -> Self {
        Self {
            input_channels: 0,
            input_rate: 0,
            output_channels,
            output_rate,
            phase: 0.0,
            prev_frame: Vec::new(),
            has_prev: false,
        }
    }

    pub(super) fn reset(&mut self) {
        self.phase = 0.0;
        self.prev_frame.clear();
        self.has_prev = false;
    }

    pub(super) fn process_into(
        &mut self,
        input: &[f32],
        input_channels: usize,
        input_rate: u32,
        output: &mut Vec<f32>,
    ) {
        output.clear();
        if input.is_empty()
            || input_channels == 0
            || self.output_channels == 0
            || !(MIN_AUDIO_RATE_HZ..=MAX_AUDIO_RATE_HZ).contains(&input_rate)
            || !(MIN_AUDIO_RATE_HZ..=MAX_AUDIO_RATE_HZ).contains(&self.output_rate)
        {
            return;
        }
        let input_frames = input.len() / input_channels;
        if input_frames == 0 {
            return;
        }

        if self.input_channels != input_channels || self.input_rate != input_rate {
            self.input_channels = input_channels;
            self.input_rate = input_rate;
            self.phase = 0.0;
            self.prev_frame.clear();
            self.prev_frame.resize(input_channels, 0.0);
            self.has_prev = false;
        }

        // Быстрый путь 1:1 по частоте без ресемплинга
        if input_rate == self.output_rate && self.phase == 0.0 {
            let frames = input_frames.min(MAX_OUTPUT_FRAMES);
            if let Some(cap) = frames.checked_mul(self.output_channels) {
                output.reserve(cap);
            } else {
                return;
            }
            if input_channels == self.output_channels {
                output.extend_from_slice(&input[..frames * input_channels]);
            } else {
                for frame in 0..frames {
                    for out_ch in 0..self.output_channels {
                        let sample = sample_at_channel(input, frame, input_channels, out_ch, self.output_channels);
                        output.push(sample);
                    }
                }
            }
            let last_start = (frames - 1) * input_channels;
            self.prev_frame.copy_from_slice(&input[last_start..last_start + input_channels]);
            self.has_prev = true;
            return;
        }

        let step = input_rate as f64 / self.output_rate as f64;
        let est_frames =
            ((u128::from(input_frames as u64) * u128::from(self.output_rate)) / u128::from(input_rate)) + 2;
        let reserve_frames = usize::try_from(est_frames)
            .unwrap_or(MAX_OUTPUT_FRAMES)
            .clamp(1, MAX_OUTPUT_FRAMES);
        if let Some(cap) = reserve_frames.checked_mul(self.output_channels) {
            output.reserve(cap);
        } else {
            return;
        }

        let max_pos = (input_frames - 1) as f64;
        let mut produced_frames = 0usize;
        while self.phase <= max_pos && produced_frames < MAX_OUTPUT_FRAMES {
            if self.phase < 0.0 {
                let frac = (self.phase + 1.0).clamp(0.0, 1.0) as f32;
                for out_ch in 0..self.output_channels {
                    let s0 = if self.has_prev {
                        sample_at_channel(&self.prev_frame, 0, input_channels, out_ch, self.output_channels)
                    } else {
                        sample_at_channel(input, 0, input_channels, out_ch, self.output_channels)
                    };
                    let s1 = sample_at_channel(input, 0, input_channels, out_ch, self.output_channels);
                    output.push(s0 + (s1 - s0) * frac);
                }
            } else {
                let left = (self.phase.floor() as usize).min(input_frames - 1);
                let right = (left + 1).min(input_frames - 1);
                let frac = (self.phase - left as f64) as f32;
                for out_ch in 0..self.output_channels {
                    let s0 = sample_at_channel(input, left, input_channels, out_ch, self.output_channels);
                    let s1 = sample_at_channel(input, right, input_channels, out_ch, self.output_channels);
                    output.push(s0 + (s1 - s0) * frac);
                }
            }
            self.phase += step;
            produced_frames += 1;
        }

        let last_start = (input_frames - 1) * input_channels;
        self.prev_frame
            .copy_from_slice(&input[last_start..last_start + input_channels]);
        self.has_prev = true;
        // Переносим дробную фазу в систему координат следующего пакета (строго в [-1.0, ..),
        // чтобы при ранней остановке по MAX_OUTPUT_FRAMES фаза не улетала в -6000).
        self.phase = (self.phase - input_frames as f64).max(-1.0);
    }

    /// Довыводит финальный дробный кадр в конце потока (когда следующего пакета уже не будет).
    pub(super) fn flush_into(&mut self, output: &mut Vec<f32>) {
        if !self.has_prev
            || self.input_channels == 0
            || self.output_channels == 0
            || self.input_rate == 0
            || self.output_rate == 0
            || self.input_rate == self.output_rate
        {
            return;
        }
        let step = self.input_rate as f64 / self.output_rate as f64;
        let mut produced = 0usize;
        while self.phase < 0.0 && produced < MAX_OUTPUT_FRAMES {
            for out_ch in 0..self.output_channels {
                let s = sample_at_channel(
                    &self.prev_frame,
                    0,
                    self.input_channels,
                    out_ch,
                    self.output_channels,
                );
                output.push(s);
            }
            self.phase += step;
            produced += 1;
        }
    }
}

#[inline]
fn sample_at_channel(
    input: &[f32],
    frame: usize,
    input_channels: usize,
    output_channel: usize,
    output_channels: usize,
) -> f32 {
    if input_channels == 1 {
        if output_channels <= 2 || output_channel < 2 {
            return input[frame];
        }
        return 0.0;
    }
    if output_channels == 1 {
        return average_frame(input, frame, input_channels);
    }
    let base = frame * input_channels;
    if input_channels >= 6 && output_channels == 2 {
        // ITU-R BS.775 downmix 5.1/7.1 (SMPTE: FL, FR, FC, LFE, BL, BR[, SL, SR]) -> stereo.
        const SQRT_HALF: f32 = std::f32::consts::FRAC_1_SQRT_2;
        let center = input[base + 2];
        let mixed = match output_channel {
            0 => {
                let side = if input_channels >= 8 { input[base + 6] } else { 0.0 };
                (input[base] + SQRT_HALF * center + SQRT_HALF * (input[base + 4] + side))
                    * SQRT_HALF
            }
            1 => {
                let side = if input_channels >= 8 { input[base + 7] } else { 0.0 };
                (input[base + 1] + SQRT_HALF * center + SQRT_HALF * (input[base + 5] + side))
                    * SQRT_HALF
            }
            _ => 0.0,
        };
        return mixed.clamp(-1.0, 1.0);
    }
    if output_channel < input_channels {
        input[base + output_channel]
    } else {
        // Не дублируем правый канал в Center/LFE/Surround при upmix 2.0 -> 5.1/7.1.
        0.0
    }
}

#[cfg_attr(not(test), allow(dead_code))]
pub(super) fn convert_audio(
    input: &[f32],
    input_channels: usize,
    input_rate: u32,
    output_channels: usize,
    output_rate: u32,
) -> Vec<f32> {
    let mut resampler = LinearResampler::new(output_channels, output_rate);
    let mut output = Vec::new();
    resampler.process_into(input, input_channels, input_rate, &mut output);
    resampler.flush_into(&mut output);
    output
}

fn average_frame(input: &[f32], frame: usize, channels: usize) -> f32 {
    let start = frame * channels;
    input[start..start + channels].iter().sum::<f32>() / channels as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convert_audio_rejects_malformed_rates_without_oom_or_panic() {
        let samples = vec![0.5f32; 2048];
        assert!(convert_audio(&samples, 2, 1, 2, 192_000).is_empty());
        assert!(convert_audio(&samples, 2, 0, 2, 48_000).is_empty());
        assert!(convert_audio(&samples, 2, 48_000, 2, 1).is_empty());
        assert!(convert_audio(&samples, 2, 1_000_000, 2, 48_000).is_empty());
        assert!(!convert_audio(&samples, 2, 44_100, 2, 48_000).is_empty());
    }

    #[test]
    fn stateful_resampler_preserves_phase_continuity_across_packet_boundaries() {
        // Генерируем непрерывный синус 440 Гц на 44.1 kHz и ресемплим в 48 kHz:
        // 1) одним куском; 2) нарезкой по 1152 кадра (размер MP3 фрейма).
        let in_rate = 44_100u32;
        let out_rate = 48_000u32;
        let total_in_frames = 1152 * 4;
        let mono: Vec<f32> = (0..total_in_frames)
            .map(|n| (2.0 * std::f32::consts::PI * 440.0 * n as f32 / in_rate as f32).sin())
            .collect();

        let mut whole_resampler = LinearResampler::new(1, out_rate);
        let mut whole_out = Vec::new();
        whole_resampler.process_into(&mono, 1, in_rate, &mut whole_out);

        let mut chunked_resampler = LinearResampler::new(1, out_rate);
        let mut chunked_out = Vec::new();
        let mut scratch = Vec::new();
        for chunk in mono.chunks(1152) {
            chunked_resampler.process_into(chunk, 1, in_rate, &mut scratch);
            chunked_out.extend_from_slice(&scratch);
        }

        assert_eq!(whole_out.len(), chunked_out.len());
        let max_diff = whole_out
            .iter()
            .zip(chunked_out.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(
            max_diff < 1e-4,
            "stateful resampler diverged across packet boundaries: max_diff={max_diff}"
        );
    }

    #[test]
    fn b2_multichannel_downmix_preserves_center_and_upmix_zeroes_extra_channels() {
        // 5.1 -> 2.0: вокал только в центральном канале (FC=0.8), FL=FR=BL=BR=0.0.
        let frame_5_1 = [0.0f32, 0.0, 0.8, 0.9, 0.0, 0.0];
        let stereo = convert_audio(&frame_5_1, 6, 48_000, 2, 48_000);
        assert_eq!(stereo.len(), 2);
        // (0 + 0.7071 * 0.8) * 0.7071 == 0.4
        assert!((stereo[0] - 0.4).abs() < 1e-4, "left={}", stereo[0]);
        assert!((stereo[1] - 0.4).abs() < 1e-4, "right={}", stereo[1]);

        // 2.0 -> 5.1: L и R сохраняются, а Center/LFE/Rear строго 0.0 (не дубль R!).
        let frame_2_0 = [0.4f32, -0.7];
        let upmixed = convert_audio(&frame_2_0, 2, 48_000, 6, 48_000);
        assert_eq!(upmixed, vec![0.4, -0.7, 0.0, 0.0, 0.0, 0.0]);
    }
}
