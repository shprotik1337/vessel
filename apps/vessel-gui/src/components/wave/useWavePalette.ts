import { useEffect, useRef, type MutableRefObject } from "react";
import { resolveArtworkUrl, trackKey } from "../../lib/utils";
import type { TrackRef } from "../../api/types";
import type { WaveAmbientInfo } from "../WaveSection";
import {
  clampWaveColor,
  corsSafeArtworkUrl,
  extractPaletteFromImage,
  FALLBACK_PALETTES,
  fallbackPaletteForKey,
  type Palette,
  type RGB,
} from "./waveColors";

/**
 * Палитры живут дольше страницы: иначе каждый возврат на Главную заново распаковывал бы пять
 * обложек целиком ради тех же двух цветов.
 */
const paletteCache = new Map<string, Palette>();
const MAX_PALETTES = 300;

function rememberPalette(key: string, palette: Palette) {
  if (paletteCache.size >= MAX_PALETTES) paletteCache.delete(paletteCache.keys().next().value!);
  paletteCache.set(key, palette);
}

interface UseWavePaletteArgs {
  activeTrack: TrackRef | null;
  activeTrackKey: string | null;
  waveTracks: TrackRef[];
  safeIndex: number;
  isLightTheme: boolean;
  isLightThemeRef: MutableRefObject<boolean>;
  targetColor1Ref: MutableRefObject<RGB>;
  targetColor2Ref: MutableRefObject<RGB>;
  onAmbientChange?: (info: WaveAmbientInfo) => void;
}

/**
 * Extracts and caches the 2-color wave palette for the active track and
 * prefetches neighbors (-2..+2) in the arc for instant ambient transitions.
 */
export function useWavePalette({
  activeTrack,
  activeTrackKey,
  waveTracks,
  safeIndex,
  isLightTheme,
  isLightThemeRef,
  targetColor1Ref,
  targetColor2Ref,
  onAmbientChange,
}: UseWavePaletteArgs) {
  const colorCanvasRef = useRef<CanvasRenderingContext2D | null>(null);
  const onAmbientChangeRef = useRef(onAmbientChange);
  onAmbientChangeRef.current = onAmbientChange;

  const ensureColorCtx = () => {
    if (!colorCanvasRef.current) {
      const c = document.createElement("canvas");
      c.width = 16;
      c.height = 16;
      colorCanvasRef.current = c.getContext("2d", { willReadFrequently: true });
    }
    return colorCanvasRef.current;
  };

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

    const cached = paletteCache.get(activeTrackKey);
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

    const colorCtx = ensureColorCtx();
    if (!colorCtx) return;

    let cancelled = false;
    const img = new Image();
    img.crossOrigin = "anonymous";
    img.onload = () => {
      if (cancelled) return;
      const extracted = extractPaletteFromImage(img, colorCtx);
      if (extracted) {
        rememberPalette(activeTrackKey, extracted);
        targetColor1Ref.current = [...extracted[0]];
        targetColor2Ref.current = [...extracted[1]];
        emitAmbient(resolvedArt, extracted);
      }
    };
    img.src = corsUrl;

    return () => {
      cancelled = true;
    };
  }, [activeTrack, activeTrackKey, isLightTheme, isLightThemeRef, targetColor1Ref, targetColor2Ref]);

  useEffect(() => {
    if (waveTracks.length === 0) return;
    const colorCtx = ensureColorCtx();
    if (!colorCtx) return;

    const total = waveTracks.length;
    const offsets = [-2, -1, 1, 2];
    let cancelled = false;

    for (const off of offsets) {
      const idx = (((safeIndex + off) % total) + total) % total;
      const tr = waveTracks[idx];
      if (!tr) continue;
      const key = trackKey(tr);
      if (paletteCache.has(key)) continue;
      const corsUrl = corsSafeArtworkUrl(tr.artwork_url);
      if (!corsUrl) continue;

      const img = new Image();
      img.crossOrigin = "anonymous";
      img.onload = () => {
        if (cancelled) return;
        const extracted = extractPaletteFromImage(img, colorCtx);
        if (extracted) {
          rememberPalette(key, extracted);
        }
      };
      img.src = corsUrl;
    }

    return () => {
      cancelled = true;
    };
  }, [waveTracks, safeIndex]);
}
