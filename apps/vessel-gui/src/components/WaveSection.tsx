import { useEffect, useRef, useState, useCallback, useMemo } from "react";
import { useApp } from "../store";
import { MorphPlayIcon } from "./MorphPlayIcon";
import { WaveTuneButton } from "./WaveTunePopover";
import { MiniContextMenu, type MiniContextMenuState } from "./MiniContextMenu";
import { useCustomization } from "../customization/CustomizationContext";
import { isLightColor } from "../customization/colorUtils";
import { artistLabel, resolveArtworkUrl, SAFE_RASTER_DATA_RE, trackKey } from "../lib/utils";
import type { TrackRef } from "../api/types";
import * as api from "../api/commands";

type RGB = [number, number, number];
type Palette = [RGB, RGB];

// Зафиксированный режим «Спокойная» из референса (waveEnergy = 0.6)
const WAVE_ENERGY = 0.6;

// Запасные палитры (из референса) на случай, если у трека нет обложки
const FALLBACK_PALETTES: Palette[] = [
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

const RIBBONS = [
  { freq1: 4.2, freq2: 2.3, speed1: 1.0, speed2: -0.7, amp: 50, thick: 48, primary: true, alpha: 0.75 },
  { freq1: 3.4, freq2: 4.4, speed1: -0.8, speed2: 1.1, amp: 60, thick: 54, primary: false, alpha: 0.65 },
  { freq1: 5.2, freq2: 1.8, speed1: 1.3, speed2: 0.5, amp: 38, thick: 36, primary: true, alpha: 0.5 },
  { freq1: 2.8, freq2: 3.3, speed1: -1.1, speed2: -0.9, amp: 64, thick: 42, primary: false, alpha: 0.45 },
];

function lerp(a: number, b: number, t: number): number {
  return a + (b - a) * t;
}

function hashString(input: string): number {
  let hash = 0;
  for (let i = 0; i < input.length; i++) {
    hash = (hash * 31 + input.charCodeAt(i)) | 0;
  }
  return Math.abs(hash);
}

function fallbackPaletteForKey(key: string): Palette {
  const idx = hashString(key) % FALLBACK_PALETTES.length;
  return FALLBACK_PALETTES[idx];
}

/**
 * Для чтения пикселей на скрытом canvas прогоняем любые внешние http(s) URL
 * (включая avatars.yandex.net) через локальный прокси vessel-img.localhost,
 * у которого гарантированно выставлен Access-Control-Allow-Origin: *.
 */
function corsSafeArtworkUrl(rawUrl: string | null | undefined): string | null {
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
      return trimmed;
    }
    if (parsed.protocol === "http:" || parsed.protocol === "https:") {
      return `http://vessel-img.localhost/?url=${encodeURIComponent(trimmed)}`;
    }
  } catch {
    return resolveArtworkUrl(trimmed) ?? null;
  }
  return resolveArtworkUrl(trimmed) ?? null;
}

function extractPaletteFromImage(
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

function clampWaveColor(c: RGB, isLight: boolean): string {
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

export interface WaveAmbientInfo {
  artworkUrl: string | null;
  palette: [string, string];
}

export function WaveSection({
  onAmbientChange,
}: {
  onAmbientChange?: (info: WaveAmbientInfo) => void;
} = {}) {
  const {
    state,
    lang,
    playTracks,
    waveTracks,
    isWaveActive,
    setIsWaveActive,
    waveLoading,
    waveOffline,
    regenerateWave,
    loadMoreWaveArc,
  } = useApp();
  const { config } = useCustomization();
  const isLightTheme = isLightColor(config.theme?.appBgColor || "#000000");
  const isLightThemeRef = useRef(isLightTheme);
  isLightThemeRef.current = isLightTheme;

  const [currentIndex, setCurrentIndex] = useState(0);
  const [switchingKey, setSwitchingKey] = useState<string | null>(null);
  const [stageWidth, setStageWidth] = useState(780);
  const [coverMenu, setCoverMenu] = useState<MiniContextMenuState | null>(null);
  const [isDraggingArc, setIsDraggingArc] = useState(false);

  const widgetRef = useRef<HTMLDivElement | null>(null);
  const arcStageRef = useRef<HTMLDivElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const paletteCacheRef = useRef<Map<string, Palette>>(new Map());
  const colorCanvasRef = useRef<CanvasRenderingContext2D | null>(null);
  const switchTimerRef = useRef<number | null>(null);
  const wheelLockRef = useRef<boolean>(false);
  const dragStateRef = useRef<{
    active: boolean;
    pointerId: number;
    captured: boolean;
    startX: number;
    lastStepX: number;
    dragged: boolean;
  }>({ active: false, pointerId: -1, captured: false, startX: 0, lastStepX: 0, dragged: false });
  const suppressClickRef = useRef<boolean>(false);
  const currentIndexRef = useRef<number>(0);
  const pendingTargetKeyRef = useRef<string | null>(null);
  const pendingTimerRef = useRef<number | null>(null);

  useEffect(() => {
    const stage = arcStageRef.current;
    if (!stage) return;
    const updateWidth = () => {
      const w = stage.clientWidth;
      if (w > 0) setStageWidth(w);
    };
    updateWidth();
    const ro = new ResizeObserver(updateWidth);
    ro.observe(stage);
    return () => ro.disconnect();
  }, []);

  // Рефы состояния для 60fps цикла шёлковой волны без перезапуска useEffect
  const isPlayingRef = useRef<boolean>(false);
  const targetColor1Ref = useRef<RGB>([...FALLBACK_PALETTES[0][0]]);
  const targetColor2Ref = useRef<RGB>([...FALLBACK_PALETTES[0][1]]);

  const nowKey = state?.now_playing ? trackKey(state.now_playing) : null;
  const nowIndexInWave = useMemo(() => {
    if (!nowKey || waveTracks.length === 0) return -1;
    return waveTracks.findIndex((t) => trackKey(t) === nowKey);
  }, [nowKey, waveTracks]);

  const isWaveTrackCurrent = isWaveActive && nowIndexInWave >= 0;
  const isPlayerPlaying = state?.player?.status === "playing";
  const isPlayerBuffering = state?.player?.status === "buffering";
  const isWavePlaying = isWaveTrackCurrent && (isPlayerPlaying || isPlayerBuffering);

  useEffect(() => {
    isPlayingRef.current = isWavePlaying;
  }, [isWavePlaying]);

  // Синхронизируем индекс дуги, если трек переключили в Очереди / мини-плеере / автопереходом
  useEffect(() => {
    if (dragStateRef.current.active) return;
    if (pendingTargetKeyRef.current) {
      if (nowKey === pendingTargetKeyRef.current) {
        pendingTargetKeyRef.current = null;
        if (pendingTimerRef.current) {
          window.clearTimeout(pendingTimerRef.current);
          pendingTimerRef.current = null;
        }
      } else {
        return;
      }
    }
    if (isWaveActive && nowIndexInWave >= 0) {
      currentIndexRef.current = nowIndexInWave;
      setCurrentIndex(nowIndexInWave);
    }
  }, [isWaveActive, nowIndexInWave, nowKey]);

  // Защита индекса при перегенерации списка треков
  useEffect(() => {
    if (waveTracks.length === 0) {
      currentIndexRef.current = 0;
      setCurrentIndex(0);
    } else if (currentIndex >= waveTracks.length) {
      currentIndexRef.current = 0;
      setCurrentIndex(0);
    }
  }, [waveTracks.length, currentIndex]);

  const safeIndex = waveTracks.length > 0 ? Math.min(currentIndex, waveTracks.length - 1) : 0;
  currentIndexRef.current = safeIndex;
  const activeTrack: TrackRef | null = waveTracks[safeIndex] ?? null;
  const activeTrackKey = activeTrack ? trackKey(activeTrack) : null;

  const onAmbientChangeRef = useRef(onAmbientChange);
  onAmbientChangeRef.current = onAmbientChange;

  // Применяем палитру активного трека и извлекаем цвета из его обложки
  useEffect(() => {
    const emitAmbient = (artworkUrl: string | null, palette: Palette) => {
      onAmbientChangeRef.current?.({
        artworkUrl,
        palette: [
          clampWaveColor(palette[0], isLightThemeRef.current),
          clampWaveColor(palette[1], isLightThemeRef.current),
        ],
      });
    };

    if (!activeTrack || !activeTrackKey) {
      targetColor1Ref.current = [...FALLBACK_PALETTES[0][0]];
      targetColor2Ref.current = [...FALLBACK_PALETTES[0][1]];
      emitAmbient(null, FALLBACK_PALETTES[0]);
      return;
    }

    const resolvedArt = resolveArtworkUrl(activeTrack.artwork_url) ?? null;

    const cached = paletteCacheRef.current.get(activeTrackKey);
    if (cached) {
      targetColor1Ref.current = [...cached[0]];
      targetColor2Ref.current = [...cached[1]];
      emitAmbient(resolvedArt, cached);
      return;
    }

    const fallback = fallbackPaletteForKey(activeTrackKey);
    targetColor1Ref.current = [...fallback[0]];
    targetColor2Ref.current = [...fallback[1]];
    emitAmbient(resolvedArt, fallback);

    const corsUrl = corsSafeArtworkUrl(activeTrack.artwork_url);
    if (!corsUrl) return;

    if (!colorCanvasRef.current) {
      const c = document.createElement("canvas");
      c.width = 16;
      c.height = 16;
      colorCanvasRef.current = c.getContext("2d", { willReadFrequently: true });
    }
    const colorCtx = colorCanvasRef.current;
    if (!colorCtx) return;

    let cancelled = false;
    const img = new Image();
    img.crossOrigin = "anonymous";
    img.onload = () => {
      if (cancelled) return;
      const extracted = extractPaletteFromImage(img, colorCtx);
      if (extracted) {
        paletteCacheRef.current.set(activeTrackKey, extracted);
        targetColor1Ref.current = [...extracted[0]];
        targetColor2Ref.current = [...extracted[1]];
        emitAmbient(resolvedArt, extracted);
      }
    };
    img.src = corsUrl;

    return () => {
      cancelled = true;
    };
  }, [activeTrack, activeTrackKey, isLightTheme]);

  // Заранее извлекаем цвета соседних обложек в дуге, чтобы при переключении фон реагировал мгновенно
  useEffect(() => {
    if (waveTracks.length === 0) return;
    if (!colorCanvasRef.current) {
      const c = document.createElement("canvas");
      c.width = 16;
      c.height = 16;
      colorCanvasRef.current = c.getContext("2d", { willReadFrequently: true });
    }
    const colorCtx = colorCanvasRef.current;
    if (!colorCtx) return;

    const total = waveTracks.length;
    const offsets = [-2, -1, 1, 2];
    let cancelled = false;

    for (const off of offsets) {
      const idx = ((safeIndex + off) % total + total) % total;
      const tr = waveTracks[idx];
      if (!tr) continue;
      const key = trackKey(tr);
      if (paletteCacheRef.current.has(key)) continue;
      const corsUrl = corsSafeArtworkUrl(tr.artwork_url);
      if (!corsUrl) continue;

      const img = new Image();
      img.crossOrigin = "anonymous";
      img.onload = () => {
        if (cancelled) return;
        const extracted = extractPaletteFromImage(img, colorCtx);
        if (extracted) {
          paletteCacheRef.current.set(key, extracted);
        }
      };
      img.src = corsUrl;
    }

    return () => {
      cancelled = true;
    };
  }, [waveTracks, safeIndex]);

  // Движок многослойной шёлковой волны (Canvas Silk Ribbons, 1-в-1 с референсом, энергия «Спокойная» 0.6)
  useEffect(() => {
    const canvas = canvasRef.current;
    const widget = widgetRef.current;
    if (!canvas || !widget) return;

    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const resizeCanvas = () => {
      canvas.width = Math.max(1, Math.floor(canvas.offsetWidth / 2));
      canvas.height = Math.max(1, Math.floor(canvas.offsetHeight / 2));
    };
    resizeCanvas();

    const resizeObserver = new ResizeObserver(resizeCanvas);
    resizeObserver.observe(widget);

    let inView = true;
    const intersectionObserver = new IntersectionObserver(
      (entries) => {
        inView = entries[0]?.isIntersecting ?? true;
      },
      { threshold: 0.02 },
    );
    intersectionObserver.observe(widget);

    const currentColor1: RGB = [...targetColor1Ref.current];
    const currentColor2: RGB = [...targetColor2Ref.current];
    let time = 0;
    let currentAmp = 0.65 * WAVE_ENERGY;
    let animId = 0;

    const renderWaves = () => {
      animId = requestAnimationFrame(renderWaves);
      if (document.hidden || !inView) return;

      const target1 = targetColor1Ref.current;
      const target2 = targetColor2Ref.current;
      for (let i = 0; i < 3; i++) {
        currentColor1[i] = lerp(currentColor1[i], target1[i], 0.035);
        currentColor2[i] = lerp(currentColor2[i], target2[i], 0.035);
      }

      const playing = isPlayingRef.current;
      const targetAmp = (playing ? 1.0 : 0.45) * WAVE_ENERGY;
      currentAmp = lerp(currentAmp, targetAmp, 0.04);

      const speed = (playing ? 0.028 : 0.009) * WAVE_ENERGY;
      time += speed;

      const w = canvas.width;
      const h = canvas.height;
      ctx.clearRect(0, 0, w, h);

      const isLight = isLightThemeRef.current;
      ctx.globalCompositeOperation = isLight ? "source-over" : "screen";

      const clampLightColor = (c: RGB): string => {
        if (!isLight) return c.map(Math.round).join(",");
        const [r, g, b] = c;
        const luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        // Avoid painting white fog on light themes when cover art is predominantly white
        if (luma > 205) {
          return `${Math.round(r * 0.58)},${Math.round(g * 0.60)},${Math.round(b * 0.68)}`;
        }
        return c.map(Math.round).join(",");
      };

      const rgb1 = clampLightColor(currentColor1);
      const rgb2 = clampLightColor(currentColor2);

      // 1. Широкое мягкое свечение вдоль всей длины секции Моей волны
      ctx.save();
      const glowRadius = Math.max(1, w * 0.48);
      const glowScaleY = Math.min(0.56, (h * 0.44) / glowRadius);
      ctx.translate(w * 0.5, h * 0.52);
      ctx.scale(1, glowScaleY);
      const centerGlow = ctx.createRadialGradient(0, 0, 8, 0, 0, glowRadius);
      centerGlow.addColorStop(0, `rgba(${rgb1}, ${isLight ? 0.18 : 0.46})`);
      centerGlow.addColorStop(0.55, `rgba(${rgb2}, ${isLight ? 0.08 : 0.22})`);
      centerGlow.addColorStop(1, "transparent");
      ctx.fillStyle = centerGlow;
      ctx.fillRect(-w * 0.5, -h / glowScaleY, w, (h * 2) / glowScaleY);
      ctx.restore();

      // 2. 4 переплетающиеся энергетические ленты (волны) по всей ширине блока
      const hScale = Math.max(1, h / 230);
      for (let idx = 0; idx < RIBBONS.length; idx++) {
        const r = RIBBONS[idx];
        const color = r.primary ? rgb1 : rgb2;
        ctx.beginPath();

        const step = 10;
        const topPoints: { x: number; y: number }[] = [];
        const bottomPoints: { x: number; y: number }[] = [];

        for (let x = 0; x <= w; x += step) {
          const nx = x / w;
          const envelope = Math.pow(Math.sin(nx * Math.PI), 0.45);
          const diagonalTilt = (0.5 - nx) * 22 * hScale;
          const waveY =
            Math.sin(nx * r.freq1 + time * r.speed1 + idx) * r.amp * hScale * currentAmp +
            Math.cos(nx * r.freq2 + time * r.speed2) * (r.amp * 0.6) * hScale * currentAmp;

          const centerY = h * 0.52 + diagonalTilt * envelope + waveY * envelope;
          const halfThickness =
            r.thick * hScale * currentAmp * envelope * (0.72 + 0.28 * Math.sin(time * 2 + nx * 6));

          topPoints.push({ x, y: centerY - halfThickness });
          bottomPoints.push({ x, y: centerY + halfThickness });
        }

        if (topPoints.length === 0) continue;
        ctx.moveTo(topPoints[0].x, topPoints[0].y);
        for (let i = 1; i < topPoints.length; i++) {
          ctx.lineTo(topPoints[i].x, topPoints[i].y);
        }
        for (let i = bottomPoints.length - 1; i >= 0; i--) {
          ctx.lineTo(bottomPoints[i].x, bottomPoints[i].y);
        }
        ctx.closePath();

        const ribbonAlpha = isLight ? r.alpha * 0.52 : r.alpha;
        const grad = ctx.createLinearGradient(0, 0, w, 0);
        grad.addColorStop(0, "transparent");
        grad.addColorStop(0.12, `rgba(${color}, ${ribbonAlpha * 0.72})`);
        grad.addColorStop(0.35, `rgba(${color}, ${ribbonAlpha})`);
        grad.addColorStop(0.65, `rgba(${color}, ${ribbonAlpha})`);
        grad.addColorStop(0.88, `rgba(${color}, ${ribbonAlpha * 0.72})`);
        grad.addColorStop(1, "transparent");

        ctx.fillStyle = grad;
        ctx.fill();
      }
    };

    animId = requestAnimationFrame(renderWaves);

    return () => {
      cancelAnimationFrame(animId);
      resizeObserver.disconnect();
      intersectionObserver.disconnect();
    };
  }, []);

  // Очистка таймера спиннера переключения
  useEffect(() => {
    return () => {
      if (switchTimerRef.current) window.clearTimeout(switchTimerRef.current);
      if (pendingTimerRef.current) window.clearTimeout(pendingTimerRef.current);
    };
  }, []);

  const triggerSwitchSpinner = useCallback((key: string) => {
    setSwitchingKey(key);
    if (switchTimerRef.current) window.clearTimeout(switchTimerRef.current);
    switchTimerRef.current = window.setTimeout(() => {
      setSwitchingKey(null);
    }, 480);
  }, []);

  const markPendingTarget = useCallback((key: string) => {
    pendingTargetKeyRef.current = key;
    if (pendingTimerRef.current) window.clearTimeout(pendingTimerRef.current);
    pendingTimerRef.current = window.setTimeout(() => {
      pendingTargetKeyRef.current = null;
      pendingTimerRef.current = null;
    }, 4000);
  }, []);

  // Выбор и запуск трека из дуги
  const selectTrack = useCallback(
    (index: number) => {
      if (waveTracks.length === 0) return;
      const normalized = ((index % waveTracks.length) + waveTracks.length) % waveTracks.length;
      const chosen = waveTracks[normalized];
      if (!chosen) return;
      const chosenKey = trackKey(chosen);

      // Повторный клик по уже играющей обложке — пауза / продолжить
      if (normalized === nowIndexInWave && isWaveTrackCurrent) {
        void api.togglePlayback();
        return;
      }

      currentIndexRef.current = normalized;
      setCurrentIndex(normalized);
      markPendingTarget(chosenKey);
      triggerSwitchSpinner(chosenKey);
      setIsWaveActive(true);
      void playTracks(waveTracks, normalized, false, { preserveWave: true });
    },
    [
      waveTracks,
      nowIndexInWave,
      isWaveTrackCurrent,
      markPendingTarget,
      triggerSwitchSpinner,
      setIsWaveActive,
      playTracks,
    ],
  );

  // Центральная кнопка Play / Pause
  const handlePlayButtonClick = useCallback(() => {
    if (waveTracks.length === 0) {
      void regenerateWave({ force: true, autoplay: true });
      return;
    }
    if (isWaveTrackCurrent && safeIndex === nowIndexInWave) {
      void api.togglePlayback();
      return;
    }
    const chosen = waveTracks[safeIndex];
    if (chosen) {
      const chosenKey = trackKey(chosen);
      markPendingTarget(chosenKey);
      triggerSwitchSpinner(chosenKey);
    }
    setIsWaveActive(true);
    void playTracks(waveTracks, safeIndex, false, { preserveWave: true });
  }, [
    waveTracks,
    safeIndex,
    nowIndexInWave,
    isWaveTrackCurrent,
    regenerateWave,
    markPendingTarget,
    triggerSwitchSpinner,
    setIsWaveActive,
    playTracks,
  ]);

  // Листание ленты без запуска промежуточных треков при зажатии (pointer drag)
  const stepCarousel = useCallback(
    (deltaSteps: number) => {
      if (waveTracks.length < 2 || deltaSteps === 0) return;
      const next =
        ((currentIndexRef.current + deltaSteps) % waveTracks.length + waveTracks.length) %
        waveTracks.length;
      currentIndexRef.current = next;
      setCurrentIndex(next);
      if (next >= waveTracks.length - 4) {
        void loadMoreWaveArc();
      }
    },
    [waveTracks.length, loadMoreWaveArc],
  );

  const handleArcPointerDown = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      if (e.button !== 0 || waveTracks.length < 2) return;
      suppressClickRef.current = false;
      dragStateRef.current = {
        active: true,
        pointerId: e.pointerId,
        captured: false,
        startX: e.clientX,
        lastStepX: e.clientX,
        dragged: false,
      };
    },
    [waveTracks.length],
  );

  const handleArcPointerMove = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      const ds = dragStateRef.current;
      if (!ds.active || ds.pointerId !== e.pointerId) return;
      const totalDx = e.clientX - ds.startX;
      if (!ds.dragged && Math.abs(totalDx) >= 8) {
        ds.dragged = true;
        suppressClickRef.current = true;
        setIsDraggingArc(true);
        if (!ds.captured) {
          ds.captured = true;
          try {
            e.currentTarget.setPointerCapture(e.pointerId);
          } catch {}
        }
      }
      if (ds.dragged) {
        const stepThreshold = 60;
        const dx = e.clientX - ds.lastStepX;
        if (Math.abs(dx) >= stepThreshold) {
          const steps = Math.trunc(dx / stepThreshold);
          ds.lastStepX += steps * stepThreshold;
          // Свайп влево (dx < 0) двигает ленту вперёд (+1)
          stepCarousel(-steps);
        }
      }
    },
    [stepCarousel],
  );

  const handleArcPointerUp = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      const ds = dragStateRef.current;
      if (!ds.active || ds.pointerId !== e.pointerId) return;
      const wasDragged = ds.dragged;
      const wasCaptured = ds.captured;
      ds.active = false;
      ds.dragged = false;
      ds.captured = false;
      setIsDraggingArc(false);
      if (wasCaptured) {
        try {
          e.currentTarget.releasePointerCapture(e.pointerId);
        } catch {}
      }
      if (wasDragged) {
        const targetIdx = currentIndexRef.current;
        if (
          waveTracks.length > 0 &&
          (!isWaveTrackCurrent || targetIdx !== nowIndexInWave)
        ) {
          const chosen = waveTracks[targetIdx];
          if (chosen) {
            const chosenKey = trackKey(chosen);
            markPendingTarget(chosenKey);
            triggerSwitchSpinner(chosenKey);
          }
          setIsWaveActive(true);
          void playTracks(waveTracks, targetIdx, false, { preserveWave: true });
        }
        window.setTimeout(() => {
          suppressClickRef.current = false;
        }, 60);
      }
    },
    [
      waveTracks,
      isWaveTrackCurrent,
      nowIndexInWave,
      markPendingTarget,
      triggerSwitchSpinner,
      setIsWaveActive,
      playTracks,
    ],
  );

  // Горизонтальное пролистывание дуги (Shift+wheel или горизонтальный трекпад/колесо),
  // не перехватывая вертикальный скролл Главной страницы
  const handleWheel = useCallback(
    (e: React.WheelEvent<HTMLDivElement>) => {
      if (waveTracks.length < 2) return;
      const isHorizontal = Math.abs(e.deltaX) > Math.abs(e.deltaY) || e.shiftKey;
      if (!isHorizontal) return;
      e.preventDefault();
      if (wheelLockRef.current) return;
      wheelLockRef.current = true;
      const delta = Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY;
      if (delta > 0) selectTrack(safeIndex + 1);
      else selectTrack(safeIndex - 1);
      window.setTimeout(() => {
        wheelLockRef.current = false;
      }, 280);
    },
    [waveTracks.length, safeIndex, selectTrack],
  );

  // Видимое окно из 7 обложек вокруг активного индекса (-3..+3)
  const visibleCovers = useMemo(() => {
    const total = waveTracks.length;
    if (total === 0) return [];
    const half = Math.floor(total / 2);
    const items: { track: TrackRef; index: number; offset: number; key: string }[] = [];

    for (let i = 0; i < total; i++) {
      let offset = i - safeIndex;
      if (offset > half) offset -= total;
      if (offset < -half) offset += total;
      if (Math.abs(offset) <= 3) {
        items.push({
          track: waveTracks[i],
          index: i,
          offset,
          key: trackKey(waveTracks[i]),
        });
      }
    }
    return items;
  }, [waveTracks, safeIndex]);

  const isActiveBuffering =
    (waveLoading && waveTracks.length === 0) ||
    (activeTrackKey !== null && switchingKey === activeTrackKey) ||
    (isWaveTrackCurrent && isPlayerBuffering);

  const subtitleText = useMemo(() => {
    if (waveLoading && waveTracks.length === 0) {
      return lang === "ru" ? "Настраиваем под вас…" : "Tuning for you…";
    }
    if (waveOffline && waveTracks.length === 0) {
      return lang === "ru"
        ? "Нет сети — волна загрузится при подключении"
        : "Offline — wave will load when connected";
    }
    if (isWavePlaying && activeTrack) {
      const artists = artistLabel(activeTrack.artists);
      return artists ? `${artists} — ${activeTrack.title}` : activeTrack.title;
    }
    return lang === "ru"
      ? "Бесконечный поток любимых треков и открытий"
      : "Endless stream of favorite tracks and discoveries";
  }, [waveLoading, waveOffline, waveTracks.length, isWavePlaying, activeTrack, lang]);

  const stepX = Math.min(134, Math.max(58, stageWidth * 0.148));
  const compactArc = stageWidth < 540;

  return (
    <div
      className="wave-stream-widget"
      ref={widgetRef}
      onWheel={handleWheel}
    >
      <canvas ref={canvasRef} className="wave-stream-canvas" />
      <div className="wave-stream-vignette" />

      <div className="wave-stream-inner">
        {/* Левая панель запуска (компоновка Дуга) */}
        <div className="wave-stream-launch">
          <h1 className="wave-launch-title">
            {lang === "ru" ? "Моя волна" : "My Wave"}
          </h1>
          <p className="wave-launch-desc" title={subtitleText}>
            {subtitleText}
          </p>
          <div className="wave-btn-row">
            <button
              type="button"
              className={`wave-listen-pill${isActiveBuffering ? " loading" : ""}`}
              onClick={handlePlayButtonClick}
              aria-label={
                isWavePlaying
                  ? lang === "ru"
                    ? "Пауза Моей волны"
                    : "Pause My Wave"
                  : lang === "ru"
                    ? "Слушать Мою волну"
                    : "Listen to My Wave"
              }
            >
              <span className="wave-listen-icon-slot">
                <span className="wave-btn-spinner" />
                <MorphPlayIcon playing={isWavePlaying} size={18} />
              </span>
              <span className="wave-listen-label">
                {isWavePlaying
                  ? lang === "ru"
                    ? "Пауза"
                    : "Pause"
                  : lang === "ru"
                    ? "Слушать"
                    : "Listen"}
              </span>
            </button>
            <WaveTuneButton />
          </div>
        </div>

        {/* Правая зона: симметричная дуга из 7 кликабельных обложек с drag-скроллом */}
        <div
          className={`wave-arc-stage${isDraggingArc ? " dragging" : ""}`}
          ref={arcStageRef}
          onPointerDown={handleArcPointerDown}
          onPointerMove={handleArcPointerMove}
          onPointerUp={handleArcPointerUp}
          onPointerCancel={handleArcPointerUp}
        >
          {visibleCovers.length > 0
            ? visibleCovers.map(({ track, index, offset, key }) => {
                const abs = Math.abs(offset);
                const isCenter = offset === 0;
                const x = offset * stepX;
                const y = abs === 0 ? 22 : abs === 1 ? -18 : abs === 2 ? -64 : -108;
                const scale =
                  abs === 0
                    ? compactArc
                      ? 1.0
                      : 1.05
                    : abs === 1
                      ? 0.78
                      : abs === 2
                        ? 0.60
                        : 0.46;
                const opacity = abs === 0 ? 1 : abs === 1 ? 0.88 : abs === 2 ? 0.64 : 0.38;
                const zIndex = 20 - abs * 3;
                const filter = isCenter
                  ? "brightness(1.04)"
                  : isLightTheme
                    ? "brightness(0.97)"
                    : "brightness(0.88)";
                const coverSrc = resolveArtworkUrl(track.artwork_url);
                const itemLoading = isCenter && isActiveBuffering;

                return (
                  <div
                    key={key}
                    className={`wave-cover-item${isCenter ? " active" : ""}${itemLoading ? " loading" : ""}`}
                    style={{
                      transform: `translate3d(${x}px, ${y}px, 0) scale(${scale})`,
                      zIndex,
                      opacity,
                      filter,
                    }}
                    onClick={() => {
                      if (suppressClickRef.current) {
                        suppressClickRef.current = false;
                        return;
                      }
                      selectTrack(index);
                    }}
                    onContextMenu={(e) => {
                      e.preventDefault();
                      e.stopPropagation();
                      setCoverMenu({ track, index, x: e.clientX, y: e.clientY });
                    }}
                    title={`${artistLabel(track.artists)} — ${track.title}`}
                  >
                    {coverSrc ? (
                      <img src={coverSrc} alt={track.title} decoding="async" draggable={false} />
                    ) : (
                      <div className="wave-cover-fallback">
                        {track.title.charAt(0).toUpperCase()}
                      </div>
                    )}
                    <div className="wave-cover-loader">
                      <div className="wave-cover-spinner" />
                    </div>
                  </div>
                );
              })
            : [-3, -2, -1, 0, 1, 2, 3].map((offset) => {
                const abs = Math.abs(offset);
                const isCenter = offset === 0;
                const x = offset * stepX;
                const y = abs === 0 ? 22 : abs === 1 ? -18 : abs === 2 ? -64 : -108;
                const scale =
                  abs === 0
                    ? compactArc
                      ? 1.0
                      : 1.05
                    : abs === 1
                      ? 0.78
                      : abs === 2
                        ? 0.60
                        : 0.46;
                const opacity = Math.max(0.14, 0.55 - abs * 0.13);
                const zIndex = 20 - abs * 3;
                return (
                  <div
                    key={offset}
                    className={`wave-cover-item wave-cover-placeholder${isCenter ? " active" : ""}${isCenter && waveLoading ? " loading" : ""}`}
                    style={{
                      transform: `translate3d(${x}px, ${y}px, 0) scale(${scale})`,
                      zIndex,
                      opacity,
                      pointerEvents: "none",
                    }}
                  >
                    <div className="wave-cover-loader">
                      <div className="wave-cover-spinner" />
                    </div>
                  </div>
                );
              })}
        </div>
      </div>
      <MiniContextMenu
        menu={coverMenu}
        onClose={() => setCoverMenu(null)}
        lang={lang}
      />
    </div>
  );
}
