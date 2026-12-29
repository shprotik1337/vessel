import { useEffect, useRef, useState } from "react";
import { usePlaybackRate } from "./usePlaybackRate";
import { isMotionAsleep, untilSharedTick } from "../../lib/ambientMotion";
import { isPageOpening } from "../../lib/pageOpening";

export interface UseInterpolatedProgressOptions {
  positionMs: number;
  durationMs: number;
  isPlaying: boolean;
}

/** Расхождение с ядром меньше этого выравниваем понемногу: иначе полоса дёргается на каждой позиции. */
const SOFT_DRIFT_MS = 300;
const DRIFT_SHARE = 0.2;

/**
 * Единая интерполяция позиции воспроизведения между тиками ядра с учётом скорости (`playbackRate`).
 */
export function useInterpolatedProgress({
  positionMs,
  durationMs,
  isPlaying,
}: UseInterpolatedProgressOptions) {
  const playbackRate = usePlaybackRate();
  const [posMs, setPosMs] = useState(positionMs);
  const syncRef = useRef({ pos: positionMs, time: Date.now(), rate: playbackRate });

  const wasPlayingRef = useRef(false);

  useEffect(() => {
    const now = Date.now();
    const { pos, time, rate } = syncRef.current;
    const expected = pos + (now - time) * rate;
    const drift = positionMs - expected;
    const isSoft = isPlaying && wasPlayingRef.current && !isMotionAsleep() && Math.abs(drift) < SOFT_DRIFT_MS;
    wasPlayingRef.current = isPlaying;
    syncRef.current = { pos: isSoft ? expected + drift * DRIFT_SHARE : positionMs, time: now, rate: playbackRate };
    // При мягкой поправке полосу передвинет ближайший такт
    if (!isSoft) setPosMs(positionMs);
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
    let timer = 0;
    const tick = () => {
      timer = window.setTimeout(tick, untilSharedTick());
      if (isMotionAsleep() || isPageOpening()) return;
      const elapsed = (Date.now() - syncRef.current.time) * syncRef.current.rate;
      const cur = syncRef.current.pos + elapsed;
      const max = durationMs || Infinity;
      setPosMs(Math.min(max, cur));
    };
    timer = window.setTimeout(tick, untilSharedTick());
    return () => window.clearTimeout(timer);
  }, [isPlaying, durationMs, playbackRate]);

  const setImmediatePosMs = (nextMs: number) => {
    syncRef.current = { pos: nextMs, time: Date.now(), rate: playbackRate };
    setPosMs(nextMs);
  };

  return { posMs, setImmediatePosMs, playbackRate };
}
