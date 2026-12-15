import { useEffect, useRef, useState } from "react";
import { usePlaybackRate } from "./usePlaybackRate";

export interface UseInterpolatedProgressOptions {
  positionMs: number;
  durationMs: number;
  isPlaying: boolean;
  intervalMs?: number;
}

/**
 * Единая интерполяция позиции воспроизведения между тиками ядра с учётом скорости (`playbackRate`).
 */
export function useInterpolatedProgress({
  positionMs,
  durationMs,
  isPlaying,
  intervalMs = 100,
}: UseInterpolatedProgressOptions) {
  const playbackRate = usePlaybackRate();
  const [posMs, setPosMs] = useState(positionMs);
  const syncRef = useRef({ pos: positionMs, time: Date.now(), rate: playbackRate });

  useEffect(() => {
    syncRef.current = { pos: positionMs, time: Date.now(), rate: playbackRate };
    setPosMs(positionMs);
  }, [positionMs, isPlaying]);

  useEffect(() => {
    const now = Date.now();
    const prevElapsed = (now - syncRef.current.time) * syncRef.current.rate;
    syncRef.current = {
      pos: syncRef.current.pos + (isPlaying ? prevElapsed : 0),
      time: now,
      rate: playbackRate,
    };
  }, [playbackRate, isPlaying]);

  useEffect(() => {
    if (!isPlaying) return;
    const timer = window.setInterval(() => {
      const elapsed = (Date.now() - syncRef.current.time) * syncRef.current.rate;
      const cur = syncRef.current.pos + elapsed;
      const max = durationMs || Infinity;
      setPosMs(Math.min(max, cur));
    }, intervalMs);
    return () => window.clearInterval(timer);
  }, [isPlaying, durationMs, playbackRate, intervalMs]);

  const setImmediatePosMs = (nextMs: number) => {
    syncRef.current = { pos: nextMs, time: Date.now(), rate: playbackRate };
    setPosMs(nextMs);
  };

  return { posMs, setImmediatePosMs, playbackRate };
}
