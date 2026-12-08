const MIN_AUDIO_RATE_HZ: u32 = 4_000;
const MAX_AUDIO_RATE_HZ: u32 = 384_000;
const MAX_OUTPUT_FRAMES: usize = 4 * 1024 * 1024;

pub(super) fn convert_audio(
    input: &[f32],
    input_channels: usize,
    input_rate: u32,
    output_channels: usize,
    output_rate: u32,
) -> Vec<f32> {
    if input.is_empty()
        || input_channels == 0
        || output_channels == 0
        || !(MIN_AUDIO_RATE_HZ..=MAX_AUDIO_RATE_HZ).contains(&input_rate)
        || !(MIN_AUDIO_RATE_HZ..=MAX_AUDIO_RATE_HZ).contains(&output_rate)
    {
        return Vec::new();
    }
    let input_frames = input.len() / input_channels;
    if input_frames == 0 {
        return Vec::new();
    }
    let scaled_frames =
        (u128::from(input_frames as u64) * u128::from(output_rate)) / u128::from(input_rate);
    let output_frames = usize::try_from(scaled_frames)
        .unwrap_or(MAX_OUTPUT_FRAMES)
        .clamp(1, MAX_OUTPUT_FRAMES);
    let Some(capacity) = output_frames.checked_mul(output_channels) else {
        return Vec::new();
    };
    let mut output = Vec::with_capacity(capacity);

    // Линейная интерполяция тут не Нобелевка, зато не тащит DSP-комбайн весом с тюремный барак 🤡
    for output_frame in 0..output_frames {
        let position = output_frame as f64 * input_rate as f64 / output_rate as f64;
        let left = (position.floor() as usize).min(input_frames - 1);
        let right = (left + 1).min(input_frames - 1);
        let fraction = (position - left as f64) as f32;
        for output_channel in 0..output_channels {
            let sample = if input_channels == 1 {
                input[left] * (1.0 - fraction) + input[right] * fraction
            } else if output_channels == 1 {
                let left_average = average_frame(input, left, input_channels);
                let right_average = average_frame(input, right, input_channels);
                left_average * (1.0 - fraction) + right_average * fraction
            } else {
                let input_channel = output_channel.min(input_channels - 1);
                let left_sample = input[left * input_channels + input_channel];
                let right_sample = input[right * input_channels + input_channel];
                left_sample * (1.0 - fraction) + right_sample * fraction
            };
            output.push(sample);
        }
    }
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
}
