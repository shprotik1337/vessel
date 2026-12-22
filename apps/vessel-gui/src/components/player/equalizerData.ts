import type { EqBand } from "./equalizerResponse";
import { STORAGE_KEYS } from "../../lib/storageKeys";

/** Центры полос DSP (`EARS_BANDS` в `src/audio/equalizer.rs`): по одной на октаву. */
const EQ_BAND_FREQUENCIES = [20, 40, 80, 160, 320, 640, 1280, 2560, 5120, 10240, 20480];
const EQ_DEFAULT_Q = 0.7071;
export const EQ_FREQ_MIN = 20;
export const EQ_FREQ_MAX = 20480;
/** Сетка, в которой заданы встроенные пресеты и старые сохранённые настройки. */
const PRESET_FREQUENCIES = [32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
export const EQ_MIN_DB = -12;
export const EQ_MAX_DB = 12;
export const EQ_MAX_CUSTOM_PRESETS = 12;
export const EQ_PRESET_NAME_MAX = 24;

export type SpeedMode = "slowed" | "default" | "speed" | "custom";

export const SPEED_MIN = 0.5;
export const SPEED_MAX = 2.0;
export const SPEED_STEP = 0.05;
export const SPEED_PRESETS: Record<Exclude<SpeedMode, "custom">, number> = {
  slowed: 0.85,
  default: 1.0,
  speed: 1.25,
};

export const PREAMP_MIN_DB = 0;
export const PREAMP_MAX_DB = 12;
export const PREAMP_STEP_DB = 0.5;

export function defaultEqBand(index: number): EqBand {
  return { frequency: EQ_BAND_FREQUENCIES[index], gainDb: 0, q: EQ_DEFAULT_Q };
}

export function flatEqBands(): EqBand[] {
  return EQ_BAND_FREQUENCIES.map((_, i) => defaultEqBand(i));
}

export type EqCategory = "enhance" | "genre" | "accent" | "custom";

export interface EqPreset {
  id: string;
  category: "enhance" | "genre" | "accent";
  name: string;
  hint: string;
  gains: number[];
  /** Точная форма вместо интерполяции `gains`: [номер полосы, частота, усиление]. */
  exact?: [index: number, frequency: number, gainDb: number][];
}

export interface EqCustomPreset {
  id: string;
  name: string;
  bands: EqBand[];
}

export const EQ_PRESETS: EqPreset[] = [
  // Улучшение (Enhance)
  {
    id: "hifi",
    category: "enhance",
    name: "Hi-Fi",
    hint: "Плотнее низ и больше воздуха, середина не тронута",
    gains: [2, 1.5, 0.5, 0, -0.5, 0, 0.5, 1.5, 2, 2.5],
  },
  {
    id: "clarity",
    category: "enhance",
    name: "Чёткость",
    hint: "Убирает муть на нижней середине, инструменты лучше разделяются",
    gains: [0, 0, -0.5, -1.5, -1, 0, 1.5, 2, 1.5, 1],
  },
  {
    id: "warmth",
    category: "enhance",
    name: "Тепло",
    hint: "Аналоговая теплота, смягчает резкие яркие записи",
    gains: [1.5, 2, 1.5, 0.5, 0, 0, -0.5, -1, -1, -1.5],
  },
  {
    id: "spacious",
    category: "enhance",
    name: "Простор",
    hint: "Более широкая и открытая сцена",
    gains: [1, 1, 0, -1, -1.5, -1, 0, 1, 2, 2.5],
  },
  {
    id: "headphones",
    category: "enhance",
    name: "Наушники",
    hint: "Компенсирует типичные провалы наушников в сабе и верхней середине",
    gains: [2.5, 2, 1, 0, -0.5, 0, 1, 1.5, 0.5, -0.5],
  },
  {
    id: "laptop",
    category: "enhance",
    name: "Ноутбук",
    hint: "Для маленьких динамиков: без лишнего саба, больше тела",
    gains: [-4, -1, 2, 2.5, 1, 0, 1, 1.5, 1, 0],
  },
  {
    id: "night",
    category: "enhance",
    name: "Ночь",
    hint: "Тихое прослушивание: меньше гула и шипения, голос разборчив",
    gains: [-2, -1.5, -0.5, 0, 0.5, 1, 1, 0, -1, -2],
  },
  {
    id: "punch",
    category: "enhance",
    name: "Плотность",
    hint: "Собранный микс, упругая бочка и атака",
    gains: [1, 2, 1.5, 0, -1.5, -0.5, 1, 1.5, 0.5, 0],
  },
  {
    id: "smooth",
    category: "enhance",
    name: "Мягкость",
    hint: "Убирает резкость, уши не устают",
    gains: [0.5, 0.5, 0.5, 0, 0, 0, -1, -2, -1, 0],
  },

  // Жанры (Genre)
  {
    id: "pop",
    category: "genre",
    name: "Поп",
    hint: "Выразительная середина и отполированный верх",
    gains: [-1, 0, 1.5, 2.5, 2, 0.5, -0.5, 0, 1, 1.5],
  },
  {
    id: "rock",
    category: "genre",
    name: "Рок",
    hint: "Плотные барабаны и атака гитар",
    gains: [3, 2.5, 1, -0.5, -1, -0.5, 1, 2, 2.5, 2.5],
  },
  {
    id: "hiphop",
    category: "genre",
    name: "Хип-хоп",
    hint: "Тяжёлые 808, вокал остаётся сверху",
    gains: [4, 3.5, 1.5, 0.5, -0.5, -0.5, 0.5, 0, 1, 1.5],
  },
  {
    id: "electronic",
    category: "genre",
    name: "Электроника",
    hint: "Глубокая бочка и хрусткие синты",
    gains: [3.5, 3, 1, 0, -1.5, 0, 1, 1, 2.5, 3],
  },
  {
    id: "jazz",
    category: "genre",
    name: "Джаз",
    hint: "Тёплый контрабас и воздушные тарелки",
    gains: [2, 1.5, 0.5, 1, -1, -1, 0, 1, 1.5, 2],
  },
  {
    id: "classical",
    category: "genre",
    name: "Классика",
    hint: "Естественный звук зала, мягко раскрытые края",
    gains: [2, 1.5, 1, 0.5, 0, 0, 0, 1, 1.5, 2],
  },
  {
    id: "acoustic",
    category: "genre",
    name: "Акустика",
    hint: "Тело инструментов и детали струн",
    gains: [1.5, 1, 1, 1.5, 0.5, 0.5, 1, 1.5, 1, 0.5],
  },
  {
    id: "rnb",
    category: "genre",
    name: "R&B",
    hint: "Шелковистый вокал на тёплом округлом басу",
    gains: [3, 3, 1.5, 0, -1, 0, 1, 1, 1.5, 2],
  },
  {
    id: "lofi",
    category: "genre",
    name: "Lo-Fi",
    hint: "Пыльный звук с заваленным верхом, как старая плёнка",
    gains: [1, 1.5, 2, 1, 0, -0.5, -1.5, -2.5, -4, -6],
  },

  // Акценты (Accent)
  {
    id: "bass",
    category: "accent",
    name: "Басы",
    hint: "Больше низких частот",
    gains: [6, 5, 4, 2, 0, 0, 0, 0, 0, 0],
    exact: [[0, 340, 5]],
  },
  {
    id: "deep_bass",
    category: "accent",
    name: "Глубокий бас",
    hint: "Максимум саба",
    gains: [9, 8, 5, 1, -1, 0, 0, 0, 0, 0],
    exact: [[0, 260, 8.5], [4, 320, -1]],
  },
  {
    id: "less_bass",
    category: "accent",
    name: "Меньше баса",
    hint: "Убирает гул на басовитых треках или колонках",
    gains: [-6, -5, -3, -1, 0, 0, 0, 0, 0, 0],
    exact: [[0, 340, -5.5]],
  },
  {
    id: "vocal",
    category: "accent",
    name: "Вокал",
    hint: "Выдвигает голос вперёд",
    gains: [-2, -2, -1, 0, 2, 4, 4, 2, 0, -1],
  },
  {
    id: "treble",
    category: "accent",
    name: "Высокие",
    hint: "Больше верха и деталей",
    gains: [0, 0, 0, 0, 0, 0, 2, 4, 5, 6],
  },
  {
    id: "loudness",
    category: "accent",
    name: "Громкость",
    hint: "Подъём низа и верха для тихой громкости",
    gains: [5, 4, 2, 0, -1, 0, 0, 2, 4, 5],
  },
];

export function clampEqGain(db: number): number {
  if (!Number.isFinite(db)) return 0;
  return Math.min(EQ_MAX_DB, Math.max(EQ_MIN_DB, Math.round(db * 10) / 10)) || 0;
}

export function clampEqFrequency(hz: number): number {
  if (!Number.isFinite(hz)) return EQ_FREQ_MIN;
  return Math.min(EQ_FREQ_MAX, Math.max(EQ_FREQ_MIN, Math.round(hz * 10) / 10));
}

/** Переводит 10 значений сетки пресетов в 11 полос DSP линейной интерполяцией по октавам. */
function interpolateGains(gains: number[]): EqBand[] {
  return flatEqBands().map((band) => {
    const upper = PRESET_FREQUENCIES.findIndex((hz) => hz >= band.frequency);
    let gainDb: number;
    if (upper === 0) gainDb = gains[0];
    else if (upper === -1) gainDb = gains[gains.length - 1];
    else {
      const from = PRESET_FREQUENCIES[upper - 1];
      const t = Math.log2(band.frequency / from) / Math.log2(PRESET_FREQUENCIES[upper] / from);
      gainDb = gains[upper - 1] * (1 - t) + gains[upper] * t;
    }
    return { ...band, gainDb: clampEqGain(gainDb) };
  });
}

export function presetBands(preset: EqPreset): EqBand[] {
  if (!preset.exact) return interpolateGains(preset.gains);
  const bands = flatEqBands();
  for (const [index, frequency, gainDb] of preset.exact) {
    bands[index] = { ...bands[index], frequency, gainDb };
  }
  return bands;
}

/** Версии до графика хранили 10 усилений; переносим их с тем же звучанием. */
function bandsFromLegacyGains(gains: number[]): EqBand[] {
  const preset = EQ_PRESETS.find((p) => p.gains.every((g, i) => Math.abs(g - gains[i]) < 0.01));
  return preset ? presetBands(preset) : interpolateGains(gains);
}

function parseStoredBands(source: { bands?: unknown; gains?: unknown } | null): EqBand[] | null {
  const bands = source?.bands;
  if (Array.isArray(bands) && bands.length === EQ_BAND_FREQUENCIES.length) {
    return bands.map((band, i) => {
      const rawQ = Number((band as { q?: unknown })?.q);
      return {
        frequency: clampEqFrequency(Number(band?.frequency ?? EQ_BAND_FREQUENCIES[i])),
        gainDb: clampEqGain(Number(band?.gainDb)),
        q: Number.isFinite(rawQ) && rawQ >= 0.1 && rawQ <= 12 ? rawQ : EQ_DEFAULT_Q,
      };
    });
  }
  const gains = source?.gains;
  if (Array.isArray(gains) && gains.length === PRESET_FREQUENCIES.length) {
    return bandsFromLegacyGains(gains.map((gain) => clampEqGain(Number(gain))));
  }
  return null;
}

export function isEqFlat(bands: EqBand[]): boolean {
  return bands.every((band) => Math.abs(band.gainDb) < 0.01);
}

export function isEqActive(enabled: boolean, bands: EqBand[]): boolean {
  return enabled && !isEqFlat(bands);
}

/** Частота полосы с нулевым усилением на звук не влияет, поэтому не сравнивается. */
function sameEqBands(a: EqBand[], b: EqBand[]): boolean {
  return a.every(
    (band, i) =>
      Math.abs(band.gainDb - b[i].gainDb) < 0.05 &&
      (Math.abs(band.gainDb) < 0.05 || Math.abs(band.frequency - b[i].frequency) < 0.05),
  );
}

export function findEqPreset(bands: EqBand[]): EqPreset | null {
  return EQ_PRESETS.find((preset) => sameEqBands(presetBands(preset), bands)) ?? null;
}

export function findEqCustomPreset(
  presets: EqCustomPreset[],
  bands: EqBand[],
): EqCustomPreset | null {
  return presets.find((preset) => sameEqBands(preset.bands, bands)) ?? null;
}

export function formatEqGain(db: number, lang: string): string {
  const rounded = Math.round(db * 10) / 10;
  const sign = rounded > 0 ? "+" : rounded < 0 ? "−" : "";
  const digits = rounded === 0 ? "0" : Math.abs(rounded).toFixed(1);
  return `${sign}${digits} ${lang === "ru" ? "дБ" : "dB"}`;
}

export function formatEqFrequency(hz: number, lang: string): string {
  const ru = lang === "ru";
  if (hz < 999.5) return `${Math.round(hz)} ${ru ? "Гц" : "Hz"}`;
  return `${(hz / 1000).toFixed(hz < 10000 ? 2 : 1)} ${ru ? "кГц" : "kHz"}`;
}

const STORAGE_KEY = STORAGE_KEYS.EQUALIZER;
export const PLAYBACK_RATE_EVENT = "vessel-playback-rate-changed";

export interface EqualizerStoredState {
  enabled: boolean;
  bands: EqBand[];
  customPresets: EqCustomPreset[];
  preampDb: number;
  speedMode: SpeedMode;
  playbackRate: number;
}

export function clampPreampDb(db: number): number {
  if (!Number.isFinite(db)) return 0;
  return Math.min(PREAMP_MAX_DB, Math.max(PREAMP_MIN_DB, Math.round(db * 2) / 2));
}

export function clampSpeedRate(rate: number): number {
  if (!Number.isFinite(rate)) return 1.0;
  return Math.min(SPEED_MAX, Math.max(SPEED_MIN, Math.round(rate * 20) / 20));
}

export function formatSpeedRate(rate: number): string {
  return `${clampSpeedRate(rate).toFixed(2)}x`;
}

export function isAudioEffectsActive(state: EqualizerStoredState): boolean {
  return (
    isEqActive(state.enabled, state.bands) ||
    state.preampDb > 0.01 ||
    Math.abs(state.playbackRate - 1.0) > 0.01
  );
}

export function loadStoredEqualizer(): EqualizerStoredState {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw) {
      const parsed = JSON.parse(raw);
      const speedMode: SpeedMode =
        parsed.speedMode === "slowed" ||
        parsed.speedMode === "default" ||
        parsed.speedMode === "speed" ||
        parsed.speedMode === "custom"
          ? parsed.speedMode
          : "default";
      const playbackRate =
        typeof parsed.playbackRate === "number"
          ? clampSpeedRate(parsed.playbackRate)
          : speedMode === "custom"
          ? 1.0
          : SPEED_PRESETS[speedMode];
      const rawCustomPresets: EqCustomPreset[] = Array.isArray(parsed.customPresets)
        ? (parsed.customPresets as (EqCustomPreset & { gains?: unknown })[])
            .slice(0, EQ_MAX_CUSTOM_PRESETS)
            .flatMap((preset) => {
              const bands = parseStoredBands(preset);
              return bands ? [{ id: String(preset.id), name: String(preset.name), bands }] : [];
            })
        : [];
      const dedupedCustomPresets: EqCustomPreset[] = [];
      for (const preset of rawCustomPresets) {
        const normName = preset.name.trim().toLowerCase();
        const isDup = dedupedCustomPresets.some(
          (existing) =>
            existing.id === preset.id ||
            (existing.name.trim().toLowerCase() === normName &&
              sameEqBands(existing.bands, preset.bands)),
        );
        if (!isDup) dedupedCustomPresets.push(preset);
      }
      return {
        enabled: Boolean(parsed.enabled),
        bands: parseStoredBands(parsed) ?? flatEqBands(),
        customPresets: dedupedCustomPresets,
        preampDb: typeof parsed.preampDb === "number" ? clampPreampDb(parsed.preampDb) : 0,
        speedMode,
        playbackRate,
      };
    }
  } catch {}
  return {
    enabled: false,
    bands: flatEqBands(),
    customPresets: [],
    preampDb: 0,
    speedMode: "default",
    playbackRate: 1.0,
  };
}

export const EQ_STORAGE_UPDATED_EVENT = "vessel:eq-updated";

export function saveStoredEqualizer(state: EqualizerStoredState): void {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(state));
    if (typeof window !== "undefined") {
      window.dispatchEvent(
        new CustomEvent(PLAYBACK_RATE_EVENT, { detail: { rate: state.playbackRate } }),
      );
      window.dispatchEvent(new CustomEvent(EQ_STORAGE_UPDATED_EVENT));
    }
  } catch {}
}

export function getStoredPlaybackRate(): number {
  return loadStoredEqualizer().playbackRate;
}
