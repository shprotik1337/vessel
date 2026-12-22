use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering, fence};
use std::sync::{Arc, Mutex};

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

/// Постоянная времени сглаживания параметров: перетаскивание точки звучит слитно, без щелчков.
const PARAM_SMOOTHING_SECS: f32 = 0.02;
/// Шаг пересчёта коэффициентов во время сглаживания (в кадрах).
const RAMP_FRAMES: usize = 32;
/// Восстановление пикового лимитера. Постоянная скорость в дБ, а не экспонента к единице: иначе
/// при глубоком подавлении усиление успевало бы дрейфовать внутри периода баса и искажало его.
const LIMITER_RELEASE_DB_PER_SEC: f32 = 20.0;
const ACTIVE_GAIN_DB: f32 = 0.01;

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
        let mut y = c.b0 * x + self.s1;
        let mut s1 = c.b1 * x - c.a1 * y + self.s2;
        let mut s2 = c.b2 * x - c.a2 * y;
        if !y.is_finite() || !s1.is_finite() || !s2.is_finite() {
            self.reset();
            return 0.0;
        }
        // Защита от денормалов (subnormal flush-to-zero) на x86/ARM.
        if s1.abs() < 1e-18 {
            s1 = 0.0;
        }
        if s2.abs() < 1e-18 {
            s2 = 0.0;
        }
        if y.abs() < 1e-18 {
            y = 0.0;
        }
        self.s1 = s1;
        self.s2 = s2;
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

pub struct AtomicBiquadCoeffs {
    b0: AtomicU64,
    b1: AtomicU64,
    b2: AtomicU64,
    a1: AtomicU64,
    a2: AtomicU64,
}

impl Default for AtomicBiquadCoeffs {
    fn default() -> Self {
        let d = BiquadCoeffs::default();
        Self {
            b0: AtomicU64::new(d.b0.to_bits()),
            b1: AtomicU64::new(d.b1.to_bits()),
            b2: AtomicU64::new(d.b2.to_bits()),
            a1: AtomicU64::new(d.a1.to_bits()),
            a2: AtomicU64::new(d.a2.to_bits()),
        }
    }
}

impl AtomicBiquadCoeffs {
    fn store(&self, c: BiquadCoeffs) {
        self.b0.store(c.b0.to_bits(), Ordering::Release);
        self.b1.store(c.b1.to_bits(), Ordering::Release);
        self.b2.store(c.b2.to_bits(), Ordering::Release);
        self.a1.store(c.a1.to_bits(), Ordering::Release);
        self.a2.store(c.a2.to_bits(), Ordering::Release);
    }

    #[inline]
    fn load(&self) -> BiquadCoeffs {
        BiquadCoeffs {
            b0: f64::from_bits(self.b0.load(Ordering::Acquire)),
            b1: f64::from_bits(self.b1.load(Ordering::Acquire)),
            b2: f64::from_bits(self.b2.load(Ordering::Acquire)),
            a1: f64::from_bits(self.a1.load(Ordering::Acquire)),
            a2: f64::from_bits(self.a2.load(Ordering::Acquire)),
        }
    }
}

pub struct SharedEqualizer {
    write_lock: Mutex<()>,
    pub enabled: AtomicBool,
    pub master_gain: AtomicU32,
    pub frequencies: [AtomicU32; EARS_BAND_COUNT],
    pub gains: [AtomicU32; EARS_BAND_COUNT],
    pub qs: [AtomicU32; EARS_BAND_COUNT],
    /// Предвычисленные на control-потоке biquad-коэффициенты для RT-колбэка (0 powf/sin/cos в RT).
    coeffs_sample_rate: AtomicU32,
    precomputed_active: [AtomicBool; EARS_BAND_COUNT],
    precomputed_coeffs: [AtomicBiquadCoeffs; EARS_BAND_COUNT],
    /// Seqlock-счётчик версий: чётное значение = стабильный снимок, нечётное = идёт запись.
    pub version: AtomicU64,
}

impl Default for SharedEqualizer {
    fn default() -> Self {
        Self {
            write_lock: Mutex::new(()),
            enabled: AtomicBool::new(false),
            master_gain: AtomicU32::new(1.0f32.to_bits()),
            frequencies: std::array::from_fn(|i| AtomicU32::new(EARS_BANDS[i].to_bits())),
            gains: std::array::from_fn(|_| AtomicU32::new(0.0f32.to_bits())),
            qs: std::array::from_fn(|_| AtomicU32::new(EARS_DEFAULT_Q.to_bits())),
            coeffs_sample_rate: AtomicU32::new(48_000.0f32.to_bits()),
            precomputed_active: std::array::from_fn(|_| AtomicBool::new(false)),
            precomputed_coeffs: std::array::from_fn(|_| AtomicBiquadCoeffs::default()),
            version: AtomicU64::new(2),
        }
    }
}

impl SharedEqualizer {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn new_for_rate(sample_rate: f32) -> Arc<Self> {
        let eq = Self::new();
        eq.set_sample_rate(sample_rate);
        eq
    }

    pub fn set_sample_rate(&self, sample_rate: f32) {
        let sr = if sample_rate.is_finite() && sample_rate > 1.0 {
            sample_rate
        } else {
            48_000.0
        };
        self.write_locked(|| {
            self.coeffs_sample_rate.store(sr.to_bits(), Ordering::Release);
            self.recompute_precomputed_inner();
        });
    }

    fn recompute_precomputed_inner(&self) {
        let sr = f32::from_bits(self.coeffs_sample_rate.load(Ordering::Acquire)).max(1.0);
        let enabled = self.enabled.load(Ordering::Acquire);
        for i in 0..EARS_BAND_COUNT {
            let freq = sanitize_freq(
                f32::from_bits(self.frequencies[i].load(Ordering::Acquire)),
                EARS_BANDS[i],
            );
            let gain_db = if enabled {
                sanitize_gain(f32::from_bits(self.gains[i].load(Ordering::Acquire)))
            } else {
                0.0
            };
            let q = sanitize_q(f32::from_bits(self.qs[i].load(Ordering::Acquire)));
            let is_active = gain_db.abs() >= ACTIVE_GAIN_DB;
            self.precomputed_active[i].store(is_active, Ordering::Release);
            let coeffs = if is_active {
                compute_biquad_coeffs(filter_kind_for_band(i), freq, sr, gain_db, q)
            } else {
                BiquadCoeffs::default()
            };
            self.precomputed_coeffs[i].store(coeffs);
        }
    }

    fn write_locked(&self, f: impl FnOnce()) {
        let _guard = self.write_lock.lock().unwrap_or_else(|p| p.into_inner());
        // Переводим seqlock в нечётную фазу (запись в процессе) с полным барьером памяти.
        self.version.fetch_add(1, Ordering::AcqRel);
        fence(Ordering::SeqCst);
        f();
        // Завершаем запись с SeqCst: ни одна запись payload не может выехать за пределы [v_odd, v_even].
        self.version.fetch_add(1, Ordering::SeqCst);
    }

    fn write_bands_inner(&self, enabled: bool, bands: &[EarsBandParams; EARS_BAND_COUNT]) {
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
        self.recompute_precomputed_inner();
    }

    /// Sets full 11-band Ears configuration (frequencies, gains, Qs, master gain) atomically via seqlock.
    pub fn set_ears_params(
        &self,
        enabled: bool,
        master_gain: f32,
        bands: &[EarsBandParams; EARS_BAND_COUNT],
    ) {
        self.write_locked(|| {
            self.master_gain
                .store(sanitize_master_gain(master_gain).to_bits(), Ordering::Release);
            self.write_bands_inner(enabled, bands);
        });
    }

    /// Sets Ears master gain multiplier (clamped to [0.00316, 10.0]).
    pub fn set_master_gain(&self, gain: f32) {
        self.write_locked(|| {
            self.master_gain
                .store(sanitize_master_gain(gain).to_bits(), Ordering::Release);
        });
    }

    /// Applies the exact Ears Bass Boost preset (band 0 lowshelf @ 340 Hz, +5 dB, Q = 0.7071).
    pub fn apply_bass_boost(&self, enabled: bool) {
        let mut bands = std::array::from_fn(EarsBandParams::default_for_band);
        bands[0].frequency = EARS_BASS_BOOST_FREQ;
        bands[0].gain_db = EARS_BASS_BOOST_GAIN_DB;
        bands[0].q = EARS_DEFAULT_Q;
        self.write_locked(|| {
            self.write_bands_inner(enabled, &bands);
        });
    }

    /// Resets a single Ears band back to default frequency, 0 dB gain, and Q = 0.7071.
    pub fn reset_band(&self, index: usize) {
        if index >= EARS_BAND_COUNT {
            return;
        }
        self.write_locked(|| {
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
            self.recompute_precomputed_inner();
        });
    }

    /// Resets all 11 Ears bands and master gain to defaults.
    pub fn reset_all(&self) {
        let bands = std::array::from_fn(EarsBandParams::default_for_band);
        self.write_locked(|| {
            self.master_gain.store(1.0f32.to_bits(), Ordering::Release);
            self.write_bands_inner(false, &bands);
        });
    }

    /// Неблокирующее однопроходное seqlock-чтение для RT-потока (CPAL callback).
    /// `Acquire`-загрузки payload + `fence(SeqCst)` перед `v2` гарантируют отсутствие
    /// переупорядочивания чтений payload после `v2` на ARM64 и x86 (исключая torn snapshot).
    #[inline]
    pub fn try_read_consistent(
        &self,
    ) -> Option<(u64, bool, f32, [EarsBandParams; EARS_BAND_COUNT])> {
        let v1 = self.version.load(Ordering::Acquire);
        if (v1 & 1) != 0 {
            return None;
        }
        let enabled = self.enabled.load(Ordering::Acquire);
        let master_gain = f32::from_bits(self.master_gain.load(Ordering::Acquire));
        let bands = std::array::from_fn(|i| EarsBandParams {
            frequency: f32::from_bits(self.frequencies[i].load(Ordering::Acquire)),
            gain_db: f32::from_bits(self.gains[i].load(Ordering::Acquire)),
            q: f32::from_bits(self.qs[i].load(Ordering::Acquire)),
        });
        fence(Ordering::SeqCst);
        let v2 = self.version.load(Ordering::Acquire);
        if v1 == v2 {
            Some((v1, enabled, master_gain, bands))
        } else {
            None
        }
    }

    /// Неблокирующее RT-чтение уже предвычисленных biquad-коэффициентов (0 powf/sin/cos/sqrt).
    #[inline]
    pub fn try_read_precomputed_consistent(
        &self,
    ) -> Option<(
        u64,
        f32,
        f32,
        [bool; EARS_BAND_COUNT],
        [BiquadCoeffs; EARS_BAND_COUNT],
    )> {
        let v1 = self.version.load(Ordering::Acquire);
        if (v1 & 1) != 0 {
            return None;
        }
        let sr = f32::from_bits(self.coeffs_sample_rate.load(Ordering::Acquire));
        let master_gain = f32::from_bits(self.master_gain.load(Ordering::Acquire));
        let active = std::array::from_fn(|i| self.precomputed_active[i].load(Ordering::Acquire));
        let coeffs = std::array::from_fn(|i| self.precomputed_coeffs[i].load());
        fence(Ordering::SeqCst);
        let v2 = self.version.load(Ordering::Acquire);
        if v1 == v2 {
            Some((v1, sr, master_gain, active, coeffs))
        } else {
            None
        }
    }

    pub fn get_ears_params(&self) -> (bool, f32, [EarsBandParams; EARS_BAND_COUNT]) {
        for _ in 0..64 {
            if let Some((_, enabled, master_gain, bands)) = self.try_read_consistent() {
                return (enabled, master_gain, bands);
            }
            std::hint::spin_loop();
        }
        let _guard = self.write_lock.lock().unwrap_or_else(|p| p.into_inner());
        let enabled = self.enabled.load(Ordering::Relaxed);
        let master_gain = f32::from_bits(self.master_gain.load(Ordering::Relaxed));
        let bands = std::array::from_fn(|i| EarsBandParams {
            frequency: f32::from_bits(self.frequencies[i].load(Ordering::Relaxed)),
            gain_db: f32::from_bits(self.gains[i].load(Ordering::Relaxed)),
            q: f32::from_bits(self.qs[i].load(Ordering::Relaxed)),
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
    cached_version: u64,
    master_gain: f64,
    target_master_gain: f64,
    target_active: [bool; EARS_BAND_COUNT],
    settling: bool,
    ramp_countdown: usize,
    smoothing: f64,
    coeffs: [BiquadCoeffs; EARS_BAND_COUNT],
    target_coeffs: [BiquadCoeffs; EARS_BAND_COUNT],
    active_flags: [bool; EARS_BAND_COUNT],
    active_indices: [usize; EARS_BAND_COUNT],
    active_count: usize,
    channel_states: Vec<[BiquadState; EARS_BAND_COUNT]>,
    limiter_gain: f32,
    limiter_release: f32,
}

impl EqualizerDSP {
    pub fn new(sample_rate: f32, channels: usize) -> Self {
        let ch = channels.max(1);
        let sr = sample_rate.max(1.0);
        Self {
            sample_rate,
            channels: ch,
            cached_version: u64::MAX,
            master_gain: 1.0,
            target_master_gain: 1.0,
            target_active: [false; EARS_BAND_COUNT],
            settling: false,
            ramp_countdown: 0,
            smoothing: f64::from(1.0 - (-(RAMP_FRAMES as f32) / (PARAM_SMOOTHING_SECS * sr)).exp()),
            coeffs: [BiquadCoeffs::default(); EARS_BAND_COUNT],
            target_coeffs: [BiquadCoeffs::default(); EARS_BAND_COUNT],
            active_flags: [false; EARS_BAND_COUNT],
            active_indices: [0; EARS_BAND_COUNT],
            active_count: 0,
            channel_states: vec![[BiquadState::default(); EARS_BAND_COUNT]; ch],
            limiter_gain: 1.0,
            limiter_release: 10.0f32.powf(LIMITER_RELEASE_DB_PER_SEC / 20.0 / sr),
        }
    }

    pub fn reset_states(&mut self) {
        for states in &mut self.channel_states {
            for s in states.iter_mut() {
                s.reset();
            }
        }
        self.limiter_gain = 1.0;
    }

    /// Забирает уже предвычисленные на control-потоке biquad-коэффициенты через seqlock
    /// без единого вызова `powf`/`sin`/`cos`/`sqrt` на RT-потоке.
    #[inline]
    pub fn sync_from_shared(&mut self, shared: &SharedEqualizer) {
        let current_ver = shared.version.load(Ordering::Acquire);
        if (current_ver & 1) != 0 || current_ver == self.cached_version {
            return;
        }
        let first_sync = self.cached_version == u64::MAX;
        if let Some((new_version, precomp_sr, master_gain, active, coeffs)) =
            shared.try_read_precomputed_consistent()
        {
            if (precomp_sr - self.sample_rate).abs() < 0.5 {
                self.cached_version = new_version;
                self.target_master_gain = f64::from(sanitize_master_gain(master_gain));
                self.target_active = active;
                self.target_coeffs = coeffs;
                if first_sync {
                    self.coeffs = self.target_coeffs;
                    self.master_gain = self.target_master_gain;
                    self.settling = false;
                    self.rebuild_active_indices(false);
                } else {
                    self.settling = true;
                    self.rebuild_active_indices(true);
                }
                return;
            }
        }
        // Резервная ветка только при несовпадении sample_rate (например, в unit-тестах без new_for_rate).
        let Some((new_version, enabled, master_gain, bands)) = shared.try_read_consistent() else {
            return;
        };
        self.cached_version = new_version;
        self.target_master_gain = f64::from(sanitize_master_gain(master_gain));
        for (i, band) in bands.iter().enumerate() {
            let freq = sanitize_freq(band.frequency, EARS_BANDS[i]);
            let gain_db = if enabled {
                sanitize_gain(band.gain_db)
            } else {
                0.0
            };
            let q = sanitize_q(band.q);
            let is_active = gain_db.abs() >= ACTIVE_GAIN_DB;
            self.target_active[i] = is_active;
            self.target_coeffs[i] = if is_active {
                compute_biquad_coeffs(
                    filter_kind_for_band(i),
                    freq,
                    self.sample_rate,
                    gain_db,
                    q,
                )
            } else {
                BiquadCoeffs::default()
            };
        }

        if first_sync {
            self.coeffs = self.target_coeffs;
            self.master_gain = self.target_master_gain;
            self.settling = false;
            self.rebuild_active_indices(false);
        } else {
            self.settling = true;
            self.rebuild_active_indices(true);
        }
    }

    /// Чистая выпуклая линейная интерполяция готовых biquad-коэффициентов (0 `powf`/`sin`/`cos` в RT).
    /// Поскольку множество устойчивых `(a1, a2)` в треугольнике Jury выпукло,
    /// интерполяция между двумя устойчивыми biquad гарантированно сохраняет устойчивость фильтра.
    fn advance_ramp(&mut self) {
        // 1e-4 соответствует погрешности < 0.001 дБ (-80 dBFS) и гарантирует
        // полное затухание рампы к bypass за ~10*tau (~180 мс) без слышимых щелчков.
        const COEFF_EPS: f64 = 1e-4;
        let k = self.smoothing;
        let mut settled = true;
        for i in 0..EARS_BAND_COUNT {
            if !self.active_flags[i] && !self.target_active[i] {
                continue;
            }
            let cur = &mut self.coeffs[i];
            let tgt = &self.target_coeffs[i];
            let db0 = tgt.b0 - cur.b0;
            let db1 = tgt.b1 - cur.b1;
            let db2 = tgt.b2 - cur.b2;
            let da1 = tgt.a1 - cur.a1;
            let da2 = tgt.a2 - cur.a2;
            if db0.abs() < COEFF_EPS
                && db1.abs() < COEFF_EPS
                && db2.abs() < COEFF_EPS
                && da1.abs() < COEFF_EPS
                && da2.abs() < COEFF_EPS
            {
                *cur = *tgt;
            } else {
                settled = false;
                cur.b0 += db0 * k;
                cur.b1 += db1 * k;
                cur.b2 += db2 * k;
                cur.a1 += da1 * k;
                cur.a2 += da2 * k;
            }
        }

        let master_diff = self.target_master_gain - self.master_gain;
        if master_diff.abs() < 1e-4 {
            self.master_gain = self.target_master_gain;
        } else {
            settled = false;
            self.master_gain += master_diff * k;
        }

        self.settling = !settled;
        if settled {
            self.rebuild_active_indices(false);
        }
    }

    fn rebuild_active_indices(&mut self, keep_settling: bool) {
        self.active_count = 0;
        for i in 0..EARS_BAND_COUNT {
            let active = self.target_active[i] || (keep_settling && self.active_flags[i]);
            if active {
                self.active_indices[self.active_count] = i;
                self.active_count += 1;
            } else if self.active_flags[i] {
                self.coeffs[i] = BiquadCoeffs::default();
                for states in &mut self.channel_states {
                    states[i].reset();
                }
            }
            self.active_flags[i] = active;
        }
    }

    /// Обрабатывает один многоканальный кадр: сначала обновляет сглаживание параметров
    /// (раз в блок `RAMP_FRAMES`), затем прогоняет активные biquad-полосы по всем каналам.
    #[inline(always)]
    pub fn process_frame(&mut self, frame: &mut [f32]) {
        if self.settling {
            if self.ramp_countdown == 0 {
                self.advance_ramp();
                self.ramp_countdown = RAMP_FRAMES;
            }
            self.ramp_countdown -= 1;
        }
        let apply_master = (self.master_gain - 1.0).abs() >= 1e-4;
        if self.active_count == 0 && !apply_master {
            for s in frame.iter_mut() {
                if !s.is_finite() {
                    *s = 0.0;
                }
            }
            return;
        }
        let n = frame.len().min(self.channels);
        for (ch, sample_slot) in frame.iter_mut().take(n).enumerate() {
            let states = &mut self.channel_states[ch];
            let mut x = if sample_slot.is_finite() {
                f64::from(*sample_slot)
            } else {
                0.0
            };
            for idx in 0..self.active_count {
                let band = self.active_indices[idx];
                let y = states[band].process(x, &self.coeffs[band]);
                if y.is_finite() {
                    x = y;
                } else {
                    states[band].reset();
                    x = 0.0;
                }
            }
            if apply_master {
                x *= self.master_gain;
            }
            let out = x as f32;
            *sample_slot = if out.is_finite() { out } else { 0.0 };
        }
    }

    /// Стерео-линкованный (frame-level) пиковый лимитер: вычисляет максимальный пик
    /// по ВСЕМ каналам кадра и применяет единый `limiter_gain` к L и R, сохраняя стереобазу.
    /// Нижняя граница `MIN_LIMITER_GAIN = 1e-4` (-80 dB) и санитизация `!is_finite()`
    /// математически исключают защёлкивание `limiter_gain = 0.0` (вечный mute) и пропуск `NaN`.
    #[inline(always)]
    pub fn limit_frame(&mut self, frame: &mut [f32], ceiling: f32) {
        const MIN_LIMITER_GAIN: f32 = 1e-4;
        for s in frame.iter_mut() {
            if !s.is_finite() {
                *s = 0.0;
            }
        }
        if self.active_count == 0 && self.master_gain <= 1.0 && self.limiter_gain >= 1.0 {
            return;
        }
        let safe_ceiling = if ceiling.is_finite() && ceiling > 0.0 {
            ceiling
        } else {
            0.98
        };
        self.limiter_gain = (self.limiter_gain.max(MIN_LIMITER_GAIN) * self.limiter_release).min(1.0);
        let mut frame_peak = 0.0f32;
        for &s in frame.iter() {
            let a = s.abs();
            if a > frame_peak {
                frame_peak = a;
            }
        }
        if frame_peak * self.limiter_gain > safe_ceiling && frame_peak > 0.0 {
            self.limiter_gain = (safe_ceiling / frame_peak).clamp(MIN_LIMITER_GAIN, 1.0);
        }
        let g = self.limiter_gain;
        for s in frame.iter_mut() {
            let out = *s * g;
            *s = if out.is_finite() {
                out.clamp(-safe_ceiling, safe_ceiling)
            } else {
                0.0
            };
        }
    }

    #[inline(always)]
    pub fn process_sample(&mut self, channel: usize, sample: f32) -> f32 {
        let ch = channel % self.channels;
        if self.settling && ch == 0 {
            if self.ramp_countdown == 0 {
                self.advance_ramp();
                self.ramp_countdown = RAMP_FRAMES;
            }
            self.ramp_countdown -= 1;
        }

        let apply_master = (self.master_gain - 1.0).abs() >= 1e-4;
        if self.active_count == 0 && !apply_master {
            return sample;
        }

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

    /// Пиковый лимитер после каскада: сумма соседних полос легко выходит за 0 dBFS.
    /// Он меняет общее усиление (мгновенная атака, плавное восстановление, одно значение на все
    /// каналы), а не форму волны, и не трогает сигнал, который и так помещается в `ceiling`.
    #[inline(always)]
    pub fn limit_peaks(&mut self, channel: usize, sample: f32, ceiling: f32) -> f32 {
        if self.active_count == 0 && self.master_gain <= 1.0 && self.limiter_gain >= 1.0 {
            return sample;
        }
        if channel == 0 {
            self.limiter_gain = (self.limiter_gain * self.limiter_release).min(1.0);
        }
        let peak = sample.abs();
        if peak * self.limiter_gain > ceiling {
            self.limiter_gain = ceiling / peak;
        }
        sample * self.limiter_gain
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Сдвигает полосы только по усилению, частоты остаются стандартными.
    fn set_gains(shared: &SharedEqualizer, gains: &[f32; EARS_BAND_COUNT]) {
        let bands = std::array::from_fn(|i| EarsBandParams {
            gain_db: gains[i],
            ..EarsBandParams::default_for_band(i)
        });
        shared.set_ears_params(true, 1.0, &bands);
    }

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
            set_gains(&shared_boost, &boost_gains);
            let mut boost_dsp = EqualizerDSP::new(sr, 1);
            boost_dsp.sync_from_shared(&shared_boost);
            let rms_boost = measure_sine_rms(&mut boost_dsp, test_freq, sr, 48_000);

            let mut cut_gains = [0.0f32; EARS_BAND_COUNT];
            cut_gains[band_idx] = -12.0;
            let shared_cut = SharedEqualizer::new();
            set_gains(&shared_cut, &cut_gains);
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
    fn test_gain_is_clamped_to_dsp_range() {
        let shared = SharedEqualizer::new();
        let mut extreme = [0.0f32; EARS_BAND_COUNT];
        extreme[0] = 45.0;
        extreme[1] = -45.0;
        set_gains(&shared, &extreme);
        let (_, _, bands) = shared.get_ears_params();
        assert!((bands[0].gain_db - 30.0).abs() < 1e-4);
        assert!((bands[1].gain_db + 30.0).abs() < 1e-4);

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
        let (enabled, _, bands) = shared.get_ears_params();
        assert!(!enabled);
        assert!(bands.iter().all(|b| b.gain_db.abs() < 1e-6));

        shared.set_master_gain(3.0);
        shared.reset_all();
        let (enabled2, master2, _) = shared.get_ears_params();
        assert!(!enabled2);
        assert!((master2 - 1.0).abs() < 1e-6);
    }

    #[test]
    fn test_dynamic_bypass_skips_zero_bands() {
        let shared = SharedEqualizer::new();
        let mut gains = [0.0f32; EARS_BAND_COUNT];
        gains[3] = 4.0;
        gains[7] = -3.0;
        set_gains(&shared, &gains);

        let mut dsp = EqualizerDSP::new(48_000.0, 2);
        dsp.sync_from_shared(&shared);
        assert_eq!(dsp.active_count, 2);
        assert_eq!(dsp.active_indices[0], 3);
        assert_eq!(dsp.active_indices[1], 7);
    }

    /// График в UI строится TS-портом этих формул (`equalizerResponse.ts`), который и
    /// сгенерировал эталон: расхождение означает, что кривая на экране врёт.
    #[test]
    fn test_response_matches_ui_curve_vectors() {
        let doc: serde_json::Value =
            serde_json::from_str(include_str!("../../spec/vectors/equalizer-response.json"))
                .unwrap();
        let num = |v: &serde_json::Value| v.as_f64().unwrap();
        for case in doc["cases"].as_array().unwrap() {
            let sr = num(&case["sampleRate"]);
            let bands = case["bands"].as_array().unwrap();
            assert_eq!(bands.len(), EARS_BAND_COUNT);
            for point in case["response"].as_array().unwrap() {
                let w = 2.0 * std::f64::consts::PI * num(&point[0]) / sr;
                let total: f64 = bands
                    .iter()
                    .enumerate()
                    .map(|(i, b)| {
                        let c = compute_biquad_coeffs(
                            filter_kind_for_band(i),
                            num(&b["frequency"]) as f32,
                            sr as f32,
                            num(&b["gainDb"]) as f32,
                            num(&b["q"]) as f32,
                        );
                        let power = |k0: f64, k1: f64, k2: f64| {
                            let re = k0 + k1 * w.cos() + k2 * (2.0 * w).cos();
                            let im = k1 * w.sin() + k2 * (2.0 * w).sin();
                            re * re + im * im
                        };
                        10.0 * (power(c.b0, c.b1, c.b2) / power(1.0, c.a1, c.a2)).log10()
                    })
                    .sum();
                assert!(
                    (total - num(&point[1])).abs() < 0.01,
                    "{} @ {} Hz: dsp={total}, ui={}",
                    case["id"],
                    point[0],
                    point[1]
                );
            }
        }
    }

    #[test]
    fn test_moving_band_changes_audio_at_its_new_frequency() {
        let sr = 48_000.0f32;
        let shared = SharedEqualizer::new();
        let mut dsp = EqualizerDSP::new(sr, 1);
        dsp.sync_from_shared(&shared);

        let mut bands: [EarsBandParams; EARS_BAND_COUNT] =
            std::array::from_fn(EarsBandParams::default_for_band);
        bands[5].gain_db = 12.0;
        bands[5].frequency = 3000.0;
        shared.set_ears_params(true, 1.0, &bands);
        dsp.sync_from_shared(&shared);

        let flat = 0.25 / 2.0f32.sqrt();
        let at_new = measure_sine_rms(&mut dsp, 3000.0, sr, 48_000) / flat;
        let at_old = measure_sine_rms(&mut dsp, 640.0, sr, 48_000) / flat;
        assert!((20.0 * at_new.log10() - 12.0).abs() < 0.1, "{at_new}");
        assert!(20.0 * at_old.log10() < 1.5, "{at_old}");
    }

    #[test]
    fn test_parameter_jump_is_smoothed_without_clicks() {
        let sr = 48_000.0f32;
        let shared = SharedEqualizer::new();
        let mut dsp = EqualizerDSP::new(sr, 1);
        dsp.sync_from_shared(&shared);

        let mut bands: [EarsBandParams; EARS_BAND_COUNT] =
            std::array::from_fn(EarsBandParams::default_for_band);
        let sine =
            |n: usize| 0.25 * (2.0 * std::f32::consts::PI * 80.0 * n as f32 / sr).sin();
        let (mut prev, mut max_step) = (0.0f32, 0.0f32);
        for n in 0..48_000 {
            // Худший случай: полоса прыгает между крайними значениями, затем EQ выключается.
            if n % 6_000 == 0 {
                bands[2].gain_db = if (n / 6_000) % 2 == 0 { 12.0 } else { -12.0 };
                bands[2].frequency = if (n / 6_000) % 2 == 0 { 80.0 } else { 400.0 };
                shared.set_ears_params(n < 36_000, 1.0, &bands);
                dsp.sync_from_shared(&shared);
            }
            let out = dsp.process_sample(0, sine(n));
            max_step = max_step.max((out - prev).abs());
            prev = out;
        }
        // Наклон самого синуса 80 Гц с +12 дБ — 0.0104 на сэмпл.
        assert!(max_step < 0.015, "step={max_step}");
        assert_eq!(dsp.active_count, 0);
    }

    #[test]
    fn test_limiter_prevents_clipping_and_keeps_waveform() {
        let sr = 48_000.0f32;
        let shared = SharedEqualizer::new();
        set_gains(&shared, &[12.0; EARS_BAND_COUNT]);
        let mut dsp = EqualizerDSP::new(sr, 1);
        dsp.sync_from_shared(&shared);

        let n_total = 96_000usize;
        let (mut re, mut im, mut power) = (0.0f64, 0.0f64, 0.0f64);
        for n in 0..n_total {
            let phase = 2.0 * std::f64::consts::PI * 100.0 * n as f64 / f64::from(sr);
            let out = dsp.process_sample(0, 0.9 * phase.sin() as f32);
            let out = dsp.limit_peaks(0, out, 0.98);
            assert!(out.abs() <= 0.9801);
            if n >= n_total / 2 {
                let y = f64::from(out);
                re += y * phase.sin();
                im += y * phase.cos();
                power += y * y;
            }
        }
        let half = (n_total / 2) as f64;
        let fundamental = 2.0 * (re * re + im * im) / (half * half);
        let distortion = ((power / half - fundamental).max(0.0) / fundamental).sqrt();
        assert!(distortion < 0.03, "distortion={distortion}");
    }

    #[test]
    fn test_limiter_is_transparent_below_ceiling() {
        let shared = SharedEqualizer::new();
        let mut gains = [0.0f32; EARS_BAND_COUNT];
        gains[5] = 3.0;
        set_gains(&shared, &gains);
        let mut dsp = EqualizerDSP::new(48_000.0, 2);
        dsp.sync_from_shared(&shared);
        for n in 0..1000 {
            let x = 0.9 * (n as f32 * 0.1).sin();
            assert_eq!(dsp.limit_peaks(n % 2, x, 0.98), x);
        }
    }

    #[test]
    fn d2_equalizer_precomputed_coeffs_sanitize_nan_inf_and_recover_limiter() {
        let sr = 48_000.0f32;
        let shared = SharedEqualizer::new_for_rate(sr);
        let mut bands: [EarsBandParams; EARS_BAND_COUNT] =
            std::array::from_fn(EarsBandParams::default_for_band);
        bands[0].gain_db = 9.0;
        bands[4].gain_db = -6.0;
        shared.set_ears_params(true, 1.0, &bands);

        let mut dsp = EqualizerDSP::new(sr, 2);
        dsp.sync_from_shared(&shared);
        assert!(dsp.active_count > 0, "precomputed bands must activate EQ");

        // Подаём NaN, +Inf, -Inf и f32::MAX в DSP + лимитер.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MAX, -f32::MAX] {
            let mut frame = [bad, bad];
            dsp.process_frame(&mut frame);
            dsp.limit_frame(&mut frame, 0.98);
            assert!(
                frame[0].is_finite() && frame[1].is_finite(),
                "DSP/limiter output must always be finite for input {bad}, got {frame:?}"
            );
            assert!(frame[0].abs() <= 0.9801 && frame[1].abs() <= 0.9801);
        }

        // После экстремальных пиков лимитер НЕ должен навсегда защёлкнуться в 0.0 (mute).
        let mut max_recovered = 0.0f32;
        for n in 0..48_000 {
            let s = 0.4 * (2.0 * std::f32::consts::PI * 440.0 * n as f32 / sr).sin();
            let mut frame = [s, s];
            dsp.process_frame(&mut frame);
            dsp.limit_frame(&mut frame, 0.98);
            assert!(frame[0].is_finite() && frame[1].is_finite());
            if n > 24_000 {
                max_recovered = max_recovered.max(frame[0].abs());
            }
        }
        assert!(
            max_recovered > 0.1,
            "limiter must recover after Inf/f32::MAX instead of latching at 0.0 (max={max_recovered})"
        );
    }
}
