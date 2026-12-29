import { useEffect, type MutableRefObject, type RefObject } from "react";
import { ambientLoop } from "../../lib/ambientMotion";
import { lerp, RIBBONS, WAVE_ENERGY, type RGB } from "./waveColors";

interface UseWaveCanvasArgs {
  canvasRef: RefObject<HTMLCanvasElement>;
  widgetRef: RefObject<HTMLDivElement>;
  isPlayingRef: MutableRefObject<boolean>;
  isLightThemeRef: MutableRefObject<boolean>;
  targetColor1Ref: MutableRefObject<RGB>;
  targetColor2Ref: MutableRefObject<RGB>;
}

/**
 * Движок многослойной шёлковой волны (Canvas Silk Ribbons, энергия «Спокойная» 0.6).
 * Работает полностью на refs без перезапуска при тиках или смене цвета.
 */
export function useWaveCanvas({
  canvasRef,
  widgetRef,
  isPlayingRef,
  isLightThemeRef,
  targetColor1Ref,
  targetColor2Ref,
}: UseWaveCanvasArgs) {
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

    const currentColor1: RGB = [...targetColor1Ref.current];
    const currentColor2: RGB = [...targetColor2Ref.current];
    let time = 0;
    let currentAmp = 0.65 * WAVE_ENERGY;

    const renderWaves = (deltaMs: number) => {
      // Скорости заданы на кадр 60 Гц, поэтому пересчитываются на прошедшее время
      const frames = deltaMs / (1000 / 60);
      const ease = (perFrame: number) => 1 - Math.pow(1 - perFrame, frames);
      const colorEase = ease(0.035);

      const target1 = targetColor1Ref.current;
      const target2 = targetColor2Ref.current;
      for (let i = 0; i < 3; i++) {
        currentColor1[i] = lerp(currentColor1[i], target1[i], colorEase);
        currentColor2[i] = lerp(currentColor2[i], target2[i], colorEase);
      }

      const playing = isPlayingRef.current;
      const targetAmp = (playing ? 1.0 : 0.45) * WAVE_ENERGY;
      currentAmp = lerp(currentAmp, targetAmp, ease(0.04));

      const speed = (playing ? 0.028 : 0.009) * WAVE_ENERGY;
      time += speed * frames;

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
          return `${Math.round(r * 0.58)},${Math.round(g * 0.6)},${Math.round(b * 0.68)}`;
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

    // На паузе волна за десятую долю секунды сдвигается меньше чем на точку, а размыта на 28
    const isCalm = () => {
      const reached = (now: RGB, target: RGB) => now.every((value, i) => Math.abs(value - target[i]) < 1);
      return (
        !isPlayingRef.current &&
        Math.abs(currentAmp - 0.45 * WAVE_ENERGY) < 0.01 &&
        reached(currentColor1, targetColor1Ref.current) &&
        reached(currentColor2, targetColor2Ref.current)
      );
    };

    const stopLoop = ambientLoop(canvas, renderWaves, isCalm);

    return () => {
      stopLoop();
      resizeObserver.disconnect();
    };
  }, [canvasRef, widgetRef, isPlayingRef, isLightThemeRef, targetColor1Ref, targetColor2Ref]);
}
