import { useEffect, useRef, useState } from "react";
import { usePlaybackProgress } from "../../store";
import { formatTime } from "../../lib/utils";
import { useInterpolatedProgress } from "./useInterpolatedProgress";
import * as api from "../../api/commands";

export function useBottomPlayerProgress({
  playerStatus,
  playerPositionMs,
  playerDurationMs,
  trackDurationMs,
}: {
  playerStatus: string | undefined;
  playerPositionMs: number | undefined;
  playerDurationMs: number | undefined;
  trackDurationMs: number | null | undefined;
}) {
  const progress = usePlaybackProgress();
  const durationMs = progress.duration_ms || playerDurationMs || trackDurationMs || 0;
  const currentPosMs = progress.position_ms ?? playerPositionMs ?? 0;
  const { posMs: interpolatedPos } = useInterpolatedProgress({
    positionMs: currentPosMs,
    durationMs,
    isPlaying: playerStatus === "playing",
    intervalMs: 60,
  });

  const activePosMs = playerStatus === "playing" ? interpolatedPos : currentPosMs;
  const percent =
    durationMs > 0 ? Math.min(100, Math.max(0, (activePosMs / durationMs) * 100)) : 0;

  return { durationMs, activePosMs, percent };
}

export function BottomPlayerProgressFill({
  playerStatus,
  playerPositionMs,
  playerDurationMs,
  trackDurationMs,
  dragPercent,
}: {
  playerStatus: string | undefined;
  playerPositionMs: number | undefined;
  playerDurationMs: number | undefined;
  trackDurationMs: number | null | undefined;
  dragPercent: number | null;
}) {
  const { percent } = useBottomPlayerProgress({
    playerStatus,
    playerPositionMs,
    playerDurationMs,
    trackDurationMs,
  });
  const shownRatio = Math.min(1, Math.max(0, (dragPercent ?? percent) / 100));

  return (
    <div
      className="pl-progress-fill-bg"
      style={{
        transform: `scaleX(${shownRatio})`,
        transformOrigin: "left center",
        transition: dragPercent != null ? "none" : undefined,
      }}
    />
  );
}

export function BottomPlayerSeekBar({
  playerStatus,
  playerPositionMs,
  playerDurationMs,
  trackDurationMs,
  guestLocked,
  showToast,
}: {
  playerStatus: string | undefined;
  playerPositionMs: number | undefined;
  playerDurationMs: number | undefined;
  trackDurationMs: number | null | undefined;
  guestLocked: boolean;
  refresh: () => Promise<void>;
  showToast: (msg: string, isError?: boolean) => void;
}) {
  const seekBarRef = useRef<HTMLDivElement>(null);
  const cleanupDragRef = useRef<(() => void) | null>(null);
  const [dragPercent, setDragPercent] = useState<number | null>(null);
  const { durationMs, activePosMs, percent } = useBottomPlayerProgress({
    playerStatus,
    playerPositionMs,
    playerDurationMs,
    trackDurationMs,
  });

  useEffect(() => {
    return () => {
      cleanupDragRef.current?.();
      cleanupDragRef.current = null;
    };
  }, []);

  const shownPercent = dragPercent ?? percent;
  const shownRatio = Math.min(1, Math.max(0, shownPercent / 100));
  const shownMs = dragPercent != null && durationMs > 0 ? (dragPercent / 100) * durationMs : activePosMs;

  const seekFromEvent = async (clientX: number, commit: boolean) => {
    if (!seekBarRef.current) return;
    const rect = seekBarRef.current.getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
    const pct = ratio * 100;
    if (!commit) {
      setDragPercent(pct);
      return;
    }
    if (!durationMs) {
      setDragPercent(null);
      return;
    }
    const ms = Math.round(ratio * durationMs);
    try {
      await api.seek(ms);
    } catch (error) {
      showToast(String(error), true);
    } finally {
      setDragPercent(null);
    }
  };

  const onSeekPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (guestLocked) return;
    e.preventDefault();
    cleanupDragRef.current?.();
    void seekFromEvent(e.clientX, false);
    const move = (ev: PointerEvent) => {
      ev.preventDefault();
      void seekFromEvent(ev.clientX, false);
    };
    const cleanup = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", cancel);
      if (cleanupDragRef.current === cleanup) {
        cleanupDragRef.current = null;
      }
    };
    const cancel = () => {
      cleanup();
      setDragPercent(null);
    };
    const up = async (ev: PointerEvent) => {
      cleanup();
      await seekFromEvent(ev.clientX, true);
    };
    cleanupDragRef.current = cleanup;
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", cancel);
  };

  return (
    <div className="pl-progress">
      <span className="pl-time">{formatTime(shownMs)}</span>
      <div
        ref={seekBarRef}
        className="pl-bar"
        style={guestLocked ? { cursor: "not-allowed" } : undefined}
        onPointerDown={onSeekPointerDown}
      >
        <div
          className="fill"
          style={{
            width: "100%",
            transform: `scaleX(${shownRatio})`,
            transformOrigin: "left center",
          }}
        />
        <div className="knob" style={{ left: `${shownPercent}%` }} />
      </div>
      <span className="pl-time">{formatTime(durationMs)}</span>
    </div>
  );
}
