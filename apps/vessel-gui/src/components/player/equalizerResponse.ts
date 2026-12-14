/**
 * АЧХ эквалайзера для графика. Порт `compute_biquad_coeffs` из `src/audio/equalizer.rs`:
 * кривая считается по тем же коэффициентам, на той же частоте дискретизации, что и звук.
 * Соответствие закреплено вектором `spec/vectors/equalizer-response.json` и тестом в Rust.
 * Файл намеренно без импортов: вектор получен его прямым запуском через Node.
 */
export interface EqBand {
  frequency: number;
  gainDb: number;
  q: number;
}

interface Biquad {
  b0: number;
  b1: number;
  b2: number;
  a0: number;
  a1: number;
  a2: number;
}

const DSP_MIN_FREQ = 5;
const DSP_MAX_FREQ = 20480;

function bandCoeffs(band: EqBand, index: number, count: number, sampleRate: number): Biquad | null {
  if (Math.abs(band.gainDb) < 0.01) return null;
  const a = Math.pow(10, band.gainDb / 40);
  const freq = Math.min(
    Math.max(Math.min(band.frequency, DSP_MAX_FREQ), DSP_MIN_FREQ),
    Math.max(sampleRate / 2 - 100, 10),
  );
  const w0 = (2 * Math.PI * freq) / sampleRate;
  const cos = Math.cos(w0);
  const sin = Math.sin(w0);

  // Первая полоса — low shelf, последняя — high shelf, остальные — peaking.
  if (index === 0 || index === count - 1) {
    const s = index === 0 ? 1 : -1;
    const beta = Math.sqrt(2 * a) * sin;
    return {
      b0: a * (a + 1 - s * (a - 1) * cos + beta),
      b1: 2 * s * a * (a - 1 - s * (a + 1) * cos),
      b2: a * (a + 1 - s * (a - 1) * cos - beta),
      a0: a + 1 + s * (a - 1) * cos + beta,
      a1: -2 * s * (a - 1 + s * (a + 1) * cos),
      a2: a + 1 + s * (a - 1) * cos - beta,
    };
  }

  const alpha = sin / (2 * band.q);
  return {
    b0: 1 + alpha * a,
    b1: -2 * cos,
    b2: 1 - alpha * a,
    a0: 1 + alpha / a,
    a1: -2 * cos,
    a2: 1 - alpha / a,
  };
}

/** Усиление каскада в дБ на каждой из частот; `only` оставляет вклад одной полосы. */
export function equalizerResponseDb(
  bands: EqBand[],
  sampleRate: number,
  frequencies: number[],
  only?: number,
): number[] {
  const filters = bands
    .map((band, i) =>
      only === undefined || only === i ? bandCoeffs(band, i, bands.length, sampleRate) : null,
    )
    .filter((c): c is Biquad => c !== null);

  return frequencies.map((hz) => {
    const w = (2 * Math.PI * Math.min(hz, sampleRate / 2)) / sampleRate;
    const c1 = Math.cos(w);
    const s1 = Math.sin(w);
    const c2 = Math.cos(2 * w);
    const s2 = Math.sin(2 * w);
    let db = 0;
    for (const f of filters) {
      const num = (f.b0 + f.b1 * c1 + f.b2 * c2) ** 2 + (f.b1 * s1 + f.b2 * s2) ** 2;
      const den = (f.a0 + f.a1 * c1 + f.a2 * c2) ** 2 + (f.a1 * s1 + f.a2 * s2) ** 2;
      db += 10 * Math.log10(Math.max(num, 1e-20) / Math.max(den, 1e-20));
    }
    return db;
  });
}
