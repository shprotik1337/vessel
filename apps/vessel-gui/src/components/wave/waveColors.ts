import { imageProxyUrl, toLocalProxyUrl } from "../../lib/imageProxy";
import { resolveArtworkUrl, SAFE_RASTER_DATA_RE } from "../../lib/utils";

export type RGB = [number, number, number];
export type Palette = [RGB, RGB];

// Зафиксированный режим «Спокойная» из референса (waveEnergy = 0.6)
export const WAVE_ENERGY = 0.6;

// Запасные палитры (из референса) на случай, если у трека нет обложки
export const FALLBACK_PALETTES: Palette[] = [
  [
    [225, 140, 65],
    [140, 70, 20],
  ],
  [
    [190, 205, 225],
    [95, 110, 135],
  ],
  [
    [45, 200, 150],
    [20, 90, 110],
  ],
  [
    [220, 55, 120],
    [90, 30, 180],
  ],
  [
    [65, 140, 255],
    [150, 50, 235],
  ],
  [
    [245, 85, 50],
    [150, 25, 20],
  ],
  [
    [250, 180, 40],
    [200, 50, 90],
  ],
];

export const RIBBONS = [
  { freq1: 4.2, freq2: 2.3, speed1: 1.0, speed2: -0.7, amp: 50, thick: 48, primary: true, alpha: 0.75 },
  { freq1: 3.4, freq2: 4.4, speed1: -0.8, speed2: 1.1, amp: 60, thick: 54, primary: false, alpha: 0.65 },
  { freq1: 5.2, freq2: 1.8, speed1: 1.3, speed2: 0.5, amp: 38, thick: 36, primary: true, alpha: 0.5 },
  { freq1: 2.8, freq2: 3.3, speed1: -1.1, speed2: -0.9, amp: 64, thick: 42, primary: false, alpha: 0.45 },
];

export function lerp(a: number, b: number, t: number): number {
  return a + (b - a) * t;
}

export function hashString(input: string): number {
  let hash = 0;
  for (let i = 0; i < input.length; i++) {
    hash = (hash * 31 + input.charCodeAt(i)) | 0;
  }
  return Math.abs(hash);
}

export function fallbackPaletteForKey(key: string): Palette {
  const idx = hashString(key) % FALLBACK_PALETTES.length;
  return FALLBACK_PALETTES[idx];
}

/**
 * Для чтения пикселей на скрытом canvas прогоняем любые внешние http(s) URL
 * (включая avatars.yandex.net) через локальный прокси vessel-img.localhost,
 * у которого гарантированно выставлен Access-Control-Allow-Origin: *.
 */
export function corsSafeArtworkUrl(rawUrl: string | null | undefined): string | null {
  if (!rawUrl) return null;
  const trimmed = rawUrl.trim();
  if (!trimmed) return null;
  if (trimmed.startsWith("data:")) {
    return SAFE_RASTER_DATA_RE.test(trimmed) ? trimmed : null;
  }
  if (trimmed.startsWith("blob:")) {
    return trimmed;
  }
  try {
    const parsed = new URL(trimmed);
    if (
      (parsed.protocol === "http:" || parsed.protocol === "https:") &&
      parsed.hostname === "vessel-img.localhost"
    ) {
      return toLocalProxyUrl(trimmed);
    }
    if (parsed.protocol === "http:" || parsed.protocol === "https:") {
      return imageProxyUrl("url", trimmed);
    }
  } catch {
    return resolveArtworkUrl(trimmed) ?? null;
  }
  return resolveArtworkUrl(trimmed) ?? null;
}

export function extractPaletteFromImage(
  img: HTMLImageElement,
  colorCtx: CanvasRenderingContext2D,
): Palette | null {
  try {
    colorCtx.clearRect(0, 0, 16, 16);
    colorCtx.drawImage(img, 0, 0, 16, 16);
    const data = colorCtx.getImageData(0, 0, 16, 16).data;
    let r1 = 0,
      g1 = 0,
      b1 = 0,
      count1 = 0;
    let r2 = 0,
      g2 = 0,
      b2 = 0,
      count2 = 0;

    for (let i = 0; i < data.length; i += 4) {
      const r = data[i];
      const g = data[i + 1];
      const b = data[i + 2];
      const brightness = (r + g + b) / 3;
      if (brightness > 30 && brightness < 235) {
        if (i < data.length / 2) {
          r1 += r;
          g1 += g;
          b1 += b;
          count1++;
        } else {
          r2 += r;
          g2 += g;
          b2 += b;
          count2++;
        }
      }
    }

    if (count1 > 5 && count2 > 5) {
      return [
        [
          Math.min(255, (r1 / count1) * 1.25),
          Math.min(255, (g1 / count1) * 1.25),
          Math.min(255, (b1 / count1) * 1.25),
        ],
        [
          Math.min(255, (r2 / count2) * 1.25),
          Math.min(255, (g2 / count2) * 1.25),
          Math.min(255, (b2 / count2) * 1.25),
        ],
      ];
    }
  } catch {
    // CORS или декодирование — используем запасную палитру
  }
  return null;
}

export function clampWaveColor(c: RGB, isLight: boolean): string {
  let [r, g, b] = c;
  const luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
  if (isLight) {
    // Avoid painting white fog on light themes when cover art is predominantly white
    if (luma > 205) {
      r *= 0.58;
      g *= 0.6;
      b *= 0.68;
    }
  } else {
    // Ограничиваем яркость (luma clamp) и сглаживаем кислотную насыщенность на тёмных темах
    const maxLuma = 142;
    if (luma > maxLuma && luma > 0) {
      const scale = maxLuma / luma;
      r *= scale;
      g *= scale;
      b *= scale;
    }
    const clampedLuma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    r = lerp(r, clampedLuma, 0.2);
    g = lerp(g, clampedLuma, 0.2);
    b = lerp(b, clampedLuma, 0.2);
  }
  return `${Math.round(r)},${Math.round(g)},${Math.round(b)}`;
}
