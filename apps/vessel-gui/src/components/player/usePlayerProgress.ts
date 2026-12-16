import { useRef, useState } from "react";
import * as api from "../../api/commands";
import { useInterpolatedProgress } from "./useInterpolatedProgress";

interface UsePlayerProgressOptions {
  positionMs: number;
  durationMs: number;
  playerStatus?: string;
  refresh: () => Promise<void>;
  showToast: (msg: string, isError?: boolean) => void;
}

export function usePlayerProgress({
  positionMs,
  durationMs,
  playerStatus,
  refresh,
  showToast,
}: UsePlayerProgressOptions) {
  const { posMs, setImmediatePosMs } = useInterpolatedProgress({
    positionMs,
    durationMs,
    isPlaying: playerStatus === "playing",
    intervalMs: 100,
  });
  const [dragPercent, setDragPercent] = useState<number | null>(null);
  const seekBarRef = useRef<HTMLDivElement>(null);

  const rawPercent = durationMs > 0 ? Math.min(100, Math.max(0, (posMs / durationMs) * 100)) : 0;
  const shownPercent = dragPercent ?? rawPercent;
  const shownMs = dragPercent != null && durationMs > 0 ? (dragPercent / 100) * durationMs : posMs;

  const onSeekPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (durationMs <= 0) return;
    e.preventDefault();
    const bar = seekBarRef.current;
    if (!bar) return;
    bar.setPointerCapture(e.pointerId);

    const updateSeek = (clientX: number) => {
      const rect = bar.getBoundingClientRect();
      const pct = Math.min(100, Math.max(0, ((clientX - rect.left) / rect.width) * 100));
      setDragPercent(pct);
      return pct;
    };

    updateSeek(e.clientX);

    const onPointerMove = (ev: PointerEvent) => {
      updateSeek(ev.clientX);
    };

    const cleanup = (pointerId: number) => {
      try {
        bar.releasePointerCapture(pointerId);
      } catch {}
      bar.removeEventListener("pointermove", onPointerMove);
      bar.removeEventListener("pointerup", onPointerUp);
      bar.removeEventListener("pointercancel", onPointerCancel);
    };

    const onPointerCancel = (ev: PointerEvent) => {
      setDragPercent(null);
      cleanup(ev.pointerId);
    };

    const onPointerUp = async (ev: PointerEvent) => {
      const finalPct = updateSeek(ev.clientX);
      setDragPercent(null);
      cleanup(ev.pointerId);

      const targetMs = Math.round((finalPct / 100) * durationMs);
      try {
        await api.seek(targetMs);
        setImmediatePosMs(targetMs);
        await refresh();
      } catch (err) {
        showToast(String(err), true);
      }
    };

    bar.addEventListener("pointermove", onPointerMove);
    bar.addEventListener("pointerup", onPointerUp);
    bar.addEventListener("pointercancel", onPointerCancel);
  };

  return {
    posMs,
    dragPercent,
    shownPercent,
    shownMs,
    seekBarRef,
    onSeekPointerDown,
  };
}
