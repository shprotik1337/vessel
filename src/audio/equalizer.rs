use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

/// 10-band UI center frequencies (preserved for UI compatibility).
pub const EQ_BANDS: [f32; 10] = [
    32.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];
pub const EQ_BAND_Q: f32 = 0.7071;

/// Ears Audio Toolkit 11-band equalizer configuration.
pub const EARS_BAND_COUNT: usize = 11;
pub const EARS_BANDS: [f32; EARS_BAND_COUNT] = [
    20.0, 40.0, 80.0, 160.0, 320.0, 640.0, 1280.0, 2560.0, 5120.0, 10240.0, 20480.0,
];
pub const EARS_DEFAULT_Q: f32 = 0.7071;
pub const EARS_MIN_DB: f32 = -30.0;
pub const EARS_MAX_DB: f32 = 30.0;
pub const EARS_MIN_FREQ: f32 = 5.0;
pub const EARS_MAX_FREQ: f32 = 20480.0;
pub const EARS_MIN_Q: f32 = 0.2;
pub const EARS_MAX_Q: f32 = 11.0;
pub const EARS_MIN_MASTER_GAIN: f32 = 0.00316;
pub const EARS_MAX_MASTER_GAIN: f32 = 10.0;
pub const EARS_BASS_BOOST_FREQ: f32 = 340.0;
pub const EARS_BASS_BOOST_GAIN_DB: f32 = 5.0;

const UI_BASS_ACCENT_GAINS: [f32; 10] = [6.0, 5.0, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
const UI_DEEP_BASS_ACCENT_GAINS: [f32; 10] = [9.0, 8.0, 5.0, 1.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
const UI_LESS_BASS_ACCENT_GAINS: [f32; 10] = [-6.0, -5.0, -3.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EarsFilterKind {
    LowShelf,
    Peaking,
    HighShelf,
}

#[inline]
pub fn filter_kind_for_band(band_idx: usize) -> EarsFilterKind {
    if band_idx == 0 {
        EarsFilterKind::LowShelf
    } else if band_idx + 1 >= EARS_BAND_COUNT {
        EarsFilterKind::HighShelf
    } else {
        EarsFilterKind::Peaking
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EarsBandParams {
    pub frequency: f32,
    pub gain_db: f32,
    pub q: f32,
}

impl EarsBandParams {
    pub fn default_for_band(band_idx: usize) -> Self {
        let idx = band_idx.min(EARS_BAND_COUNT - 1);
        Self {
            frequency: EARS_BANDS[idx],
            gain_db: 0.0,
            q: EARS_DEFAULT_Q,
        }
    }
}

#[inline]
fn sanitize_freq(freq: f32, fallback: f32) -> f32 {
    if freq.is_finite() {
        freq.clamp(EARS_MIN_FREQ, EARS_MAX_FREQ)
    } else {
        fallback
    }
}

#[inline]
fn sanitize_gain(gain_db: f32) -> f32 {
    if gain_db.is_finite() {
        gain_db.clamp(EARS_MIN_DB, EARS_MAX_DB)
    } else {
        0.0
    }
}

#[inline]
fn sanitize_q(q: f32) -> f32 {
    if q.is_finite() {
        q.clamp(EARS_MIN_Q, EARS_MAX_Q)
    } else {
        EARS_DEFAULT_Q
    }
}

#[inline]
fn sanitize_master_gain(gain: f32) -> f32 {
    if gain.is_finite() {
        gain.clamp(EARS_MIN_MASTER_GAIN, EARS_MAX_MASTER_GAIN)
    } else {
        1.0
    }
}

#[inline]
fn approx_eq_10(a: &[f32; 10], b: &[f32; 10]) -> bool {
    a.iter().zip(b.iter()).all(|(x, y)| (x - y).abs() < 0.05)
}

/// Maps the 10-band UI equalizer curve (32..16k Hz) onto the 11-band Ears DSP topology.
/// Bass accent presets are mapped to Ears low-shelf Bass Boost behavior (e.g. 340 Hz +5 dB).
pub fn map_ui_10_to_ears_11(ui_gains: &[f32]) -> [EarsBandParams; EARS_BAND_COUNT] {
    let mut padded = [0.0f32; 10];
    for (i, slot) in padded.iter_mut().enumerate() {
        let raw = ui_gains.get(i).copied().unwrap_or(0.0);
        *slot = if raw.is_finite() {
            raw.clamp(EARS_MIN_DB, EARS_MAX_DB)
        } else {
            0.0
        };
    }

    let mut out = std::array::from_fn(EarsBandParams::default_for_band);

    if approx_eq_10(&padded, &UI_BASS_ACCENT_GAINS) {
        out[0].frequency = EARS_BASS_BOOST_FREQ;
        out[0].gain_db = EARS_BASS_BOOST_GAIN_DB;
        out[0].q = EARS_DEFAULT_Q;
        return out;
    }

    if approx_eq_10(&padded, &UI_DEEP_BASS_ACCENT_GAINS) {
        out[0].frequency = 260.0;
        out[0].gain_db = 8.5;
        out[0].q = EARS_DEFAULT_Q;
        out[4].gain_db = -1.0;
        return out;
    }

    if approx_eq_10(&padded, &UI_LESS_BASS_ACCENT_GAINS) {
        out[0].frequency = EARS_BASS_BOOST_FREQ;
        out[0].gain_db = -5.5;
        out[0].q = EARS_DEFAULT_Q;
        return out;
    }

    for (i, slot) in out.iter_mut().enumerate() {
        let target_freq = EARS_BANDS[i];
        let gain_db = if target_freq <= EQ_BANDS[0] {
            padded[0]
        } else if target_freq >= EQ_BANDS[9] {
            padded[9]
        } else {
            let mut interpolated = 0.0f32;
            for j in 0..9 {
                let f0 = EQ_BANDS[j];
                let f1 = EQ_BANDS[j + 1];
                if target_freq >= f0 && target_freq <= f1 {
                    let t = (target_freq.log2() - f0.log2()) / (f1.log2() - f0.log2());
                    interpolated = padded[j] * (1.0 - t) + padded[j + 1] * t;
                    break;
                }
            }
            interpolated
        };
        slot.gain_db = sanitize_gain(gain_db);
    }

    out
}

/// 64-bit RBJ / W3C Web Audio BiquadFilterNode coefficients for numerical stability at 20 Hz.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BiquadCoeffs {
    pub b0: f64,
    pub b1: f64,
    pub b2: f64,
    pub a1: f64,
    pub a2: f64,
}

impl Default for BiquadCoeffs {
    fn default() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct BiquadState {
    pub s1: f64,
    pub s2: f64,
}

impl BiquadState {
    #[inline(always)]
    pub fn process(&mut self, x: f64, c: &BiquadCoeffs) -> f64 {
        let y = c.b0 * x + self.s1;
        self.s1 = c.b1 * x - c.a1 * y + self.s2;
        self.s2 = c.b2 * x - c.a2 * y;
        y
    }

    pub fn reset(&mut self) {
        self.s1 = 0.0;
        self.s2 = 0.0;
    }
}

/// Computes RBJ / Web Audio API BiquadFilterNode coefficients matching Ears Audio Toolkit.
/// LowShelf and HighShelf use shelf slope S = 1 (equivalent to Q = 1/sqrt(2) ~= 0.7071).
pub fn compute_biquad_coeffs(
    kind: EarsFilterKind,
    freq: f32,
    sample_rate: f32,
    gain_db: f32,
    q: f32,
) -> BiquadCoeffs {
    if !gain_db.is_finite()
        || gain_db.abs() < 0.01
        || !sample_rate.is_finite()
        || sample_rate <= 220.0
    {
        return BiquadCoeffs::default();
    }

    let sr = f64::from(sample_rate);
    let clamped_gain = f64::from(sanitize_gain(gain_db));
    let a = 10.0_f64.powf(clamped_gain / 40.0);
    let nyquist = sr * 0.5;
    let clamped_freq = f64::from(freq.clamp(EARS_MIN_FREQ, EARS_MAX_FREQ))
        .clamp(f64::from(EARS_MIN_FREQ), (nyquist - 100.0).max(10.0));
    let clamped_q = f64::from(sanitize_q(q));

    let w0 = 2.0 * std::f64::consts::PI * clamped_freq / sr;
    let cos_w0 = w0.cos();
    let sin_w0 = w0.sin();

    match kind {
        EarsFilterKind::LowShelf => {
            // W3C Web Audio API lowshelf uses S = 1 -> 2 * sqrt(A) * alpha = sqrt(2 * A) * sin(w0)
            let beta = (2.0 * a).sqrt() * sin_w0;
            let b0 = a * ((a + 1.0) - (a - 1.0) * cos_w0 + beta);
            let b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0);
            let b2 = a * ((a + 1.0) - (a - 1.0) * cos_w0 - beta);
            let a0 = (a + 1.0) + (a - 1.0) * cos_w0 + beta;
            let a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cos_w0);
            let a2 = (a + 1.0) + (a - 1.0) * cos_w0 - beta;

            let inv_a0 = 1.0 / a0;
            BiquadCoeffs {
                b0: b0 * inv_a0,
                b1: b1 * inv_a0,
                b2: b2 * inv_a0,
                a1: a1 * inv_a0,
                a2: a2 * inv_a0,
            }
        }
        EarsFilterKind::HighShelf => {
            // W3C Web Audio API highshelf uses S = 1 -> 2 * sqrt(A) * alpha = sqrt(2 * A) * sin(w0)
            let beta = (2.0 * a).sqrt() * sin_w0;
            let b0 = a * ((a + 1.0) + (a - 1.0) * cos_w0 + beta);
            let b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0);
            let b2 = a * ((a + 1.0) + (a - 1.0) * cos_w0 - beta);
            let a0 = (a + 1.0) - (a - 1.0) * cos_w0 + beta;
            let a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cos_w0);
            let a2 = (a + 1.0) - (a - 1.0) * cos_w0 - beta;

            let inv_a0 = 1.0 / a0;
            BiquadCoeffs {
                b0: b0 * inv_a0,
                b1: b1 * inv_a0,
                b2: b2 * inv_a0,
                a1: a1 * inv_a0,
                a2: a2 * inv_a0,
            }
        }
        EarsFilterKind::Peaking => {
            let alpha = sin_w0 / (2.0 * clamped_q);
            let b0 = 1.0 + alpha * a;
            let b1 = -2.0 * cos_w0;
            let b2 = 1.0 - alpha * a;
            let a0 = 1.0 + alpha / a;
            let a1 = -2.0 * cos_w0;
            let a2 = 1.0 - alpha / a;

            let inv_a0 = 1.0 / a0;
            BiquadCoeffs {
                b0: b0 * inv_a0,
                b1: b1 * inv_a0,
                b2: b2 * inv_a0,
                a1: a1 * inv_a0,
                a2: a2 * inv_a0,
            }
        }
    }
}

pub struct SharedEqualizer {
    pub enabled: AtomicBool,
    pub master_gain: AtomicU32,
    pub frequencies: [AtomicU32; EARS_BAND_COUNT],
    pub gains: [AtomicU32; EARS_BAND_COUNT],
    pub qs: [AtomicU32; EARS_BAND_COUNT],
    pub version: AtomicU64,
}

impl Default for SharedEqualizer {
    fn default() -> Self {
        Self {
            enabled: AtomicBool::new(false),
            master_gain: AtomicU32::new(1.0f32.to_bits()),
            frequencies: std::array::from_fn(|i| AtomicU32::new(EARS_BANDS[i].to_bits())),
            gains: std::array::from_fn(|_| AtomicU32::new(0.0f32.to_bits())),
            qs: std::array::from_fn(|_| AtomicU32::new(EARS_DEFAULT_Q.to_bits())),
            version: AtomicU64::new(1),
        }
    }
}

impl SharedEqualizer {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn store_bands(&self, enabled: bool, bands: &[EarsBandParams; EARS_BAND_COUNT]) {
        let mut is_any_gain = false;
        for (i, band) in bands.iter().enumerate() {
            let freq = sanitize_freq(band.frequency, EARS_BANDS[i]);
            let gain = sanitize_gain(band.gain_db);
            let q = sanitize_q(band.q);
            if gain.abs() >= 0.01 {
                is_any_gain = true;
            }
            self.frequencies[i].store(freq.to_bits(), Ordering::Release);
            self.gains[i].store(gain.to_bits(), Ordering::Release);
            self.qs[i].store(q.to_bits(), Ordering::Release);
        }
        self.enabled
            .store(enabled && is_any_gain, Ordering::Release);
        self.version.fetch_add(1, Ordering::Release);
    }

    /// Accepts either 10-band UI gains (mapped to 11 Ears bands) or direct 11-band Ears gains.
    pub fn set_params(&self, enabled: bool, gains: &[f32]) {
        let bands = if gains.len() == EARS_BAND_COUNT {
            std::array::from_fn(|i| EarsBandParams {
                frequency: EARS_BANDS[i],
                gain_db: sanitize_gain(gains[i]),
                q: EARS_DEFAULT_Q,
            })
        } else {
            map_ui_10_to_ears_11(gains)
        };
        self.store_bands(enabled, &bands);
    }

    /// Sets full 11-band Ears configuration (frequencies, gains, Qs, master gain).
    pub fn set_ears_params(
        &self,
        enabled: bool,
        master_gain: f32,
        bands: &[EarsBandParams; EARS_BAND_COUNT],
    ) {
        self.master_gain
            .store(sanitize_master_gain(master_gain).to_bits(), Ordering::Release);
        self.store_bands(enabled, bands);
    }

    /// Sets Ears master gain multiplier (clamped to [0.00316, 10.0]).
    pub fn set_master_gain(&self, gain: f32) {
        self.master_gain
            .store(sanitize_master_gain(gain).to_bits(), Ordering::Release);
        self.version.fetch_add(1, Ordering::Release);
    }

    /// Applies the exact Ears Bass Boost preset (band 0 lowshelf @ 340 Hz, +5 dB, Q = 0.7071).
    pub fn apply_bass_boost(&self, enabled: bool) {
        let mut bands = std::array::from_fn(EarsBandParams::default_for_band);
        bands[0].frequency = EARS_BASS_BOOST_FREQ;
        bands[0].gain_db = EARS_BASS_BOOST_GAIN_DB;
        bands[0].q = EARS_DEFAULT_Q;
        self.store_bands(enabled, &bands);
    }

    /// Resets a single Ears band back to default frequency, 0 dB gain, and Q = 0.7071.
    pub fn reset_band(&self, index: usize) {
        if index >= EARS_BAND_COUNT {
            return;
        }
        self.frequencies[index].store(EARS_BANDS[index].to_bits(), Ordering::Release);
        self.gains[index].store(0.0f32.to_bits(), Ordering::Release);
        self.qs[index].store(EARS_DEFAULT_Q.to_bits(), Ordering::Release);
        let any_active = self
            .gains
            .iter()
            .any(|g| f32::from_bits(g.load(Ordering::Acquire)).abs() >= 0.01);
        if !any_active {
            self.enabled.store(false, Ordering::Release);
        }
        self.version.fetch_add(1, Ordering::Release);
    }

    /// Resets all 11 Ears bands and master gain to defaults.
    pub fn reset_all(&self) {
        self.master_gain.store(1.0f32.to_bits(), Ordering::Release);
        let bands = std::array::from_fn(EarsBandParams::default_for_band);
        self.store_bands(false, &bands);
    }

    pub fn get_params(&self) -> (bool, Vec<f32>) {
        let enabled = self.enabled.load(Ordering::Acquire);
        let gains = self
            .gains
            .iter()
            .map(|g| f32::from_bits(g.load(Ordering::Acquire)))
            .collect();
        (enabled, gains)
    }

    pub fn get_ears_params(&self) -> (bool, f32, [EarsBandParams; EARS_BAND_COUNT]) {
        let enabled = self.enabled.load(Ordering::Acquire);
        let master_gain = f32::from_bits(self.master_gain.load(Ordering::Acquire));
        let bands = std::array::from_fn(|i| EarsBandParams {
            frequency: f32::from_bits(self.frequencies[i].load(Ordering::Acquire)),
            gain_db: f32::from_bits(self.gains[i].load(Ordering::Acquire)),
            q: f32::from_bits(self.qs[i].load(Ordering::Acquire)),
        });
        (enabled, master_gain, bands)
    }

    /// Copies full equalizer configuration from another instance (e.g. across output device switch).
    pub fn copy_from(&self, other: &SharedEqualizer) {
        let (enabled, master_gain, bands) = other.get_ears_params();
        self.set_ears_params(enabled, master_gain, &bands);
    }
}

pub struct EqualizerDSP {
    sample_rate: f32,
    channels: usize,
    enabled: bool,
    cached_version: u64,
    master_gain: f64,
    has_positive_boost: bool,
    coeffs: [BiquadCoeffs; EARS_BAND_COUNT],
    active_flags: [bool; EARS_BAND_COUNT],
    active_indices: [usize; EARS_BAND_COUNT],
    active_count: usize,
    channel_states: Vec<[BiquadState; EARS_BAND_COUNT]>,
}

impl EqualizerDSP {
    pub fn new(sample_rate: f32, channels: usize) -> Self {
        let ch = channels.max(1);
        Self {
            sample_rate,
            channels: ch,
            enabled: false,
            cached_version: u64::MAX,
            master_gain: 1.0,
            has_positive_boost: false,
            coeffs: [BiquadCoeffs::default(); EARS_BAND_COUNT],
            active_flags: [false; EARS_BAND_COUNT],
            active_indices: [0; EARS_BAND_COUNT],
            active_count: 0,
            channel_states: vec![[BiquadState::default(); EARS_BAND_COUNT]; ch],
        }
    }

    pub fn reset_states(&mut self) {
        for states in &mut self.channel_states {
            for s in states.iter_mut() {
                s.reset();
            }
        }
    }

    #[inline(always)]
    pub fn has_positive_boost(&self) -> bool {
        self.has_positive_boost
    }

    #[inline]
    pub fn sync_from_shared(&mut self, shared: &SharedEqualizer) {
        let new_version = shared.version.load(Ordering::Acquire);
        if new_version == self.cached_version {
            return;
        }
        self.cached_version = new_version;

        let new_enabled = shared.enabled.load(Ordering::Acquire);
        let new_master_gain = f64::from(sanitize_master_gain(f32::from_bits(
            shared.master_gain.load(Ordering::Acquire),
        )));
        self.master_gain = new_master_gain;

        let mut new_active_count = 0usize;
        let mut any_positive_band = false;

        for i in 0..EARS_BAND_COUNT {
            let freq = f32::from_bits(shared.frequencies[i].load(Ordering::Acquire));
            let gain_db = f32::from_bits(shared.gains[i].load(Ordering::Acquire));
            let q = f32::from_bits(shared.qs[i].load(Ordering::Acquire));

            let band_active = new_enabled && gain_db.is_finite() && gain_db.abs() >= 0.01;
            if band_active {
                self.coeffs[i] = compute_biquad_coeffs(
                    filter_kind_for_band(i),
                    freq,
                    self.sample_rate,
                    gain_db,
                    q,
                );
                self.active_indices[new_active_count] = i;
                new_active_count += 1;
                if gain_db > 0.01 {
                    any_positive_band = true;
                }
            } else {
                self.coeffs[i] = BiquadCoeffs::default();
                if self.active_flags[i] {
                    for states in &mut self.channel_states {
                        states[i].reset();
                    }
                }
            }
            self.active_flags[i] = band_active;
        }

        if !new_enabled && self.enabled {
            self.reset_states();
        }

        self.active_count = new_active_count;
        self.enabled = new_enabled;
        self.has_positive_boost =
            (new_enabled && any_positive_band) || new_master_gain > 1.001;
    }

    #[inline(always)]
    pub fn process_sample(&mut self, channel: usize, sample: f32) -> f32 {
        let apply_master = (self.master_gain - 1.0).abs() >= 1e-4;
        if !self.enabled || self.active_count == 0 {
            return if apply_master {
                (f64::from(sample) * self.master_gain) as f32
            } else {
                sample
            };
        }

        let ch = channel % self.channels;
        let states = &mut self.channel_states[ch];
        let mut x = f64::from(sample);

        // Dynamic filter bypass: only active (non-zero gain) bands are evaluated.
        for idx in 0..self.active_count {
            let band = self.active_indices[idx];
            x = states[band].process(x, &self.coeffs[band]);
        }

        if apply_master {
            x *= self.master_gain;
        }

        x as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measure_sine_rms(
        dsp: &mut EqualizerDSP,
        freq_hz: f32,
        sample_rate: f32,
        samples: usize,
    ) -> f32 {
        let warmup = samples / 2;
        let mut sum_sq = 0.0f64;
        let mut count = 0usize;
        for n in 0..samples {
            let t = n as f32 / sample_rate;
            let input = 0.25 * (2.0 * std::f32::consts::PI * freq_hz * t).sin();
            let out = dsp.process_sample(0, input);
            if n >= warmup {
                let d = f64::from(out);
                sum_sq += d * d;
                count += 1;
            }
        }
        (sum_sq / count as f64).sqrt() as f32
    }

    #[test]
    fn test_flat_coeffs_passthrough() {
        let coeffs = BiquadCoeffs::default();
        let mut state = BiquadState::default();
        let out = state.process(0.5, &coeffs);
        assert!((out - 0.5).abs() < 1e-12);
    }

    #[test]
    fn test_shared_equalizer_10_to_11_mapping_and_no_auto_attenuation() {
        let shared = SharedEqualizer::new();
        shared.set_params(true, &[3.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0]);
        let (enabled, gains) = shared.get_params();
        assert!(enabled);
        assert_eq!(gains.len(), EARS_BAND_COUNT);
        assert!((gains[0] - 3.0).abs() < 1e-4);
        assert!((gains[EARS_BAND_COUNT - 1] - 1.0).abs() < 1e-4);

        let mut dsp = EqualizerDSP::new(44100.0, 2);
        dsp.sync_from_shared(&shared);
        assert!(dsp.enabled);
        assert!(dsp.has_positive_boost());
        assert!((dsp.master_gain - 1.0).abs() < 1e-6);
    }

    #[test]
    fn test_ears_11_bands_affect_audio_and_gain_direction() {
        let sr = 48_000.0f32;
        for (band_idx, &freq) in EARS_BANDS.iter().enumerate() {
            let test_freq = if band_idx == EARS_BAND_COUNT - 1 {
                22_000.0
            } else {
                freq
            };

            let mut flat_dsp = EqualizerDSP::new(sr, 1);
            let shared_flat = SharedEqualizer::new();
            flat_dsp.sync_from_shared(&shared_flat);
            let rms_flat = measure_sine_rms(&mut flat_dsp, test_freq, sr, 48_000);

            let mut boost_gains = [0.0f32; EARS_BAND_COUNT];
            boost_gains[band_idx] = 12.0;
            let shared_boost = SharedEqualizer::new();
            shared_boost.set_params(true, &boost_gains);
            let mut boost_dsp = EqualizerDSP::new(sr, 1);
            boost_dsp.sync_from_shared(&shared_boost);
            let rms_boost = measure_sine_rms(&mut boost_dsp, test_freq, sr, 48_000);

            let mut cut_gains = [0.0f32; EARS_BAND_COUNT];
            cut_gains[band_idx] = -12.0;
            let shared_cut = SharedEqualizer::new();
            shared_cut.set_params(true, &cut_gains);
            let mut cut_dsp = EqualizerDSP::new(sr, 1);
            cut_dsp.sync_from_shared(&shared_cut);
            let rms_cut = measure_sine_rms(&mut cut_dsp, test_freq, sr, 48_000);

            assert!(
                rms_boost > rms_flat * 1.5,
                "band {band_idx} ({freq} Hz) boost failed: flat={rms_flat}, boost={rms_boost}"
            );
            assert!(
                rms_cut < rms_flat * 0.65,
                "band {band_idx} ({freq} Hz) cut failed: flat={rms_flat}, cut={rms_cut}"
            );
        }
    }

    #[test]
    fn test_ears_30db_range_and_bass_boost() {
        let shared = SharedEqualizer::new();
        let mut extreme = [0.0f32; EARS_BAND_COUNT];
        extreme[0] = 45.0;
        extreme[1] = -45.0;
        shared.set_params(true, &extreme);
        let (_, gains) = shared.get_params();
        assert!((gains[0] - 30.0).abs() < 1e-4);
        assert!((gains[1] + 30.0).abs() < 1e-4);

        // Bass accent from Vessel UI maps to Ears Bass Boost (340 Hz lowshelf +5 dB)
        shared.set_params(true, &UI_BASS_ACCENT_GAINS);
        let (enabled, master, bands) = shared.get_ears_params();
        assert!(enabled);
        assert!((master - 1.0).abs() < 1e-6);
        assert!((bands[0].frequency - 340.0).abs() < 1e-4);
        assert!((bands[0].gain_db - 5.0).abs() < 1e-4);
        assert!((bands[0].q - EARS_DEFAULT_Q).abs() < 1e-4);
        for b in &bands[1..] {
            assert!(b.gain_db.abs() < 1e-4);
        }
    }

    #[test]
    fn test_master_gain_and_resets() {
        let shared = SharedEqualizer::new();
        shared.apply_bass_boost(true);
        shared.set_master_gain(2.0);
        let mut dsp = EqualizerDSP::new(48_000.0, 1);
        dsp.sync_from_shared(&shared);
        let high_rms = measure_sine_rms(&mut dsp, 4000.0, 48_000.0, 12_000);

        shared.set_master_gain(1.0);
        dsp.sync_from_shared(&shared);
        let unity_rms = measure_sine_rms(&mut dsp, 4000.0, 48_000.0, 12_000);
        assert!((high_rms / unity_rms - 2.0).abs() < 0.05);

        shared.reset_band(0);
        let (enabled, gains) = shared.get_params();
        assert!(!enabled);
        assert!(gains.iter().all(|g| g.abs() < 1e-6));

        shared.set_master_gain(3.0);
        shared.reset_all();
        let (enabled2, master2, _) = shared.get_ears_params();
        assert!(!enabled2);
        assert!((master2 - 1.0).abs() < 1e-6);
    }

    #[test]
    fn test_ui_10_bands_affect_audio_through_ears_dsp() {
        let sr = 48_000.0f32;
        for (band_idx, &freq) in EQ_BANDS.iter().enumerate() {
            let mut flat_dsp = EqualizerDSP::new(sr, 1);
            let shared_flat = SharedEqualizer::new();
            flat_dsp.sync_from_shared(&shared_flat);
            let rms_flat = measure_sine_rms(&mut flat_dsp, freq, sr, 48_000);

            let mut boost_ui = [0.0f32; 10];
            boost_ui[band_idx] = 12.0;
            let shared_boost = SharedEqualizer::new();
            shared_boost.set_params(true, &boost_ui);
            let mut boost_dsp = EqualizerDSP::new(sr, 1);
            boost_dsp.sync_from_shared(&shared_boost);
            let rms_boost = measure_sine_rms(&mut boost_dsp, freq, sr, 48_000);

            let mut cut_ui = [0.0f32; 10];
            cut_ui[band_idx] = -12.0;
            let shared_cut = SharedEqualizer::new();
            shared_cut.set_params(true, &cut_ui);
            let mut cut_dsp = EqualizerDSP::new(sr, 1);
            cut_dsp.sync_from_shared(&shared_cut);
            let rms_cut = measure_sine_rms(&mut cut_dsp, freq, sr, 48_000);

            assert!(
                rms_boost > rms_flat * 1.2,
                "UI band {band_idx} ({freq} Hz) boost failed: flat={rms_flat}, boost={rms_boost}"
            );
            assert!(
                rms_cut < rms_flat * 0.85,
                "UI band {band_idx} ({freq} Hz) cut failed: flat={rms_flat}, cut={rms_cut}"
            );
        }
    }

    #[test]
    fn test_dynamic_bypass_skips_zero_bands() {
        let shared = SharedEqualizer::new();
        let mut gains = [0.0f32; EARS_BAND_COUNT];
        gains[3] = 4.0;
        gains[7] = -3.0;
        shared.set_params(true, &gains);

        let mut dsp = EqualizerDSP::new(48_000.0, 2);
        dsp.sync_from_shared(&shared);
        assert_eq!(dsp.active_count, 2);
        assert_eq!(dsp.active_indices[0], 3);
        assert_eq!(dsp.active_indices[1], 7);
    }
}
