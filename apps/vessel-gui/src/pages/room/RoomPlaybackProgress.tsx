import { useEffect, useMemo, useRef, useState } from "react";
import { usePlaybackProgress } from "../../store";
import { PlatformSwitchMenu } from "../../components/PlatformSwitchMenu";
import { formatTime } from "../../lib/utils";
import * as api from "../../api/commands";
import type { RoomPlaybackState, TrackRef } from "../../api/types";

export function RoomPlaybackProgress({
  isHost,
  roomTrack,
  roomPlayback,
  playerPositionMs,
  playerDurationMs,
  clockOffsetMs,
  refresh,
  showToast,
}: {
  isHost: boolean;
  roomTrack: TrackRef;
  roomPlayback: RoomPlaybackState | null | undefined;
  playerPositionMs: number | undefined;
  playerDurationMs: number | undefined;
  clockOffsetMs: number;
  refresh: () => Promise<void>;
  showToast: (msg: string, isError?: boolean) => void;
}) {
  const progress = usePlaybackProgress();
  const [nowTick, setNowTick] = useState(() => Date.now());
  const [dragPercent, setDragPercent] = useState<number | null>(null);
  const seekBarRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (isHost || !roomPlayback?.is_playing) return;
    const id = window.setInterval(() => setNowTick(Date.now()), 300);
    return () => window.clearInterval(id);
  }, [isHost, roomPlayback?.is_playing]);

  const durationMs = isHost
    ? progress.duration_ms || roomTrack.duration_ms || playerDurationMs || 0
    : roomTrack.duration_ms || progress.duration_ms || 0;

  const displayedPosMs = useMemo(() => {
    if (isHost) {
      return progress.position_ms ?? playerPositionMs ?? 0;
    }
    if (!roomPlayback) return 0;
    let raw = roomPlayback.anchor_pos_ms;
    if (roomPlayback.is_playing) {
      const serverNow = nowTick + clockOffsetMs;
      raw = roomPlayback.anchor_pos_ms + Math.max(0, serverNow - roomPlayback.anchor_server_ts_ms);
    }
    return durationMs > 0 ? Math.min(durationMs, raw) : raw;
  }, [isHost, progress.position_ms, playerPositionMs, roomPlayback, nowTick, clockOffsetMs, durationMs]);

  const progressPct =
    durationMs > 0 ? Math.min(100, Math.max(0, (displayedPosMs / durationMs) * 100)) : 0;
  const shownPercent = dragPercent ?? progressPct;
  const shownMs =
    dragPercent != null && durationMs > 0 ? (dragPercent / 100) * durationMs : displayedPosMs;

  const seekFromEvent = async (clientX: number, commit: boolean) => {
    if (!isHost || !seekBarRef.current) return;
    const rect = seekBarRef.current.getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
    const pct = ratio * 100;
    if (!commit) {
      setDragPercent(pct);
      return;
    }
    if (durationMs <= 0) {
      setDragPercent(null);
      return;
    }
    try {
      await api.seek(Math.round(ratio * durationMs));
      await refresh();
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setDragPercent(null);
    }
  };

  const handleHostSeekPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!isHost) return;
    e.preventDefault();
    void seekFromEvent(e.clientX, false);
    const onMove = (ev: PointerEvent) => {
      ev.preventDefault();
      void seekFromEvent(ev.clientX, false);
    };
    const onCancel = () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onCancel);
      setDragPercent(null);
    };
    const onUp = (ev: PointerEvent) => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onCancel);
      void seekFromEvent(ev.clientX, true);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onCancel);
  };

  return (
    <div style={{ marginBottom: 18 }}>
      <div
        ref={seekBarRef}
        onPointerDown={isHost ? handleHostSeekPointerDown : undefined}
        className={`room-progress-bar${isHost ? " seekable" : ""}`}
        style={{
          width: "100%",
          height: 5,
          borderRadius: 3,
          position: "relative",
          cursor: isHost ? "pointer" : "default",
          marginBottom: 7,
        }}
      >
        <div
          className="room-progress-fill"
          style={{
            width: `${shownPercent}%`,
            height: "100%",
            background: "var(--text)",
            borderRadius: 3,
            transition: dragPercent == null ? "width 0.1s linear" : "none",
          }}
        />
      </div>
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          fontSize: 12,
          color: "var(--text3)",
          fontVariantNumeric: "tabular-nums",
        }}
      >
        <span>{formatTime(shownMs)}</span>
        <span>{formatTime(durationMs)}</span>
      </div>
    </div>
  );
}

export function RoomPlatformSwitchButton({
  track,
  isHost,
  playerPositionMs,
  anchorPosMs,
}: {
  track: TrackRef;
  isHost: boolean;
  playerPositionMs: number | undefined;
  anchorPosMs: number | undefined;
}) {
  const progress = usePlaybackProgress();
  const positionMs = isHost
    ? progress.position_ms ?? playerPositionMs ?? 0
    : anchorPosMs ?? 0;

  return (
    <div style={!isHost ? { opacity: 0.4, pointerEvents: "none" } : undefined}>
      <PlatformSwitchMenu track={track} positionMs={positionMs} size={42} />
    </div>
  );
}
