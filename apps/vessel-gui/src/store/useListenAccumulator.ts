import { useCallback, useEffect, useRef } from "react";
import type { TrackRef } from "../api/types";
import * as api from "../api/commands";
import { getLatestPlaybackProgress } from "./PlaybackProgressContext";

interface ListenAccumulatorState {
  key: string | null;
  accumulatedMs: number;
  reported: boolean;
  sawPastThreshold: boolean;
  lastTick: number | null;
}

const EMPTY_ACCUMULATOR: ListenAccumulatorState = {
  key: null,
  accumulatedMs: 0,
  reported: false,
  sawPastThreshold: false,
  lastTick: null,
};

/**
 * Live-лента платформы «Сейчас популярно в Vessel»:
 * аккумулирует чистое время воспроизведения (15с или 50% для коротких треков)
 * и отправляет `reportNowPlaying` на сервер.
 *
 * Позиция трека читается из живого `PlaybackProgressContext` (через `getPositionMs`),
 * а не из `playbackSlice` (где `position_ms` не обновляется на `progress`-событиях).
 */
export function useListenAccumulator(params: {
  nowPlaying: TrackRef | null;
  playerStatus: string | undefined;
  serverOffline: boolean;
  getPositionMs?: () => number;
}) {
  const { nowPlaying, playerStatus, serverOffline, getPositionMs } = params;

  const accumulatorRef = useRef<ListenAccumulatorState>({ ...EMPTY_ACCUMULATOR });
  const nowPlayingRef = useRef(nowPlaying);
  nowPlayingRef.current = nowPlaying;
  const serverOfflineRef = useRef(serverOffline);
  serverOfflineRef.current = serverOffline;
  const getPosRef = useRef(getPositionMs ?? (() => getLatestPlaybackProgress().position_ms));
  getPosRef.current = getPositionMs ?? (() => getLatestPlaybackProgress().position_ms);

  const currentTrackKey = nowPlaying ? `${nowPlaying.provider}:${nowPlaying.id}` : null;

  const resetListenAccumulator = useCallback(() => {
    accumulatorRef.current = { ...EMPTY_ACCUMULATOR };
  }, []);

  useEffect(() => {
    const track = nowPlayingRef.current;
    const isPlaying = playerStatus === "playing";

    if (!track || !currentTrackKey) {
      accumulatorRef.current = { ...EMPTY_ACCUMULATOR };
      return;
    }

    if (accumulatorRef.current.key !== currentTrackKey) {
      accumulatorRef.current = {
        key: currentTrackKey,
        accumulatedMs: 0,
        reported: false,
        sawPastThreshold: false,
        lastTick: isPlaying ? performance.now() : null,
      };
    }

    if (!isPlaying) {
      accumulatorRef.current.lastTick = null;
      return;
    }

    if (accumulatorRef.current.lastTick === null) {
      accumulatorRef.current.lastTick = performance.now();
    }

    const interval = setInterval(() => {
      const activeTrack = nowPlayingRef.current;
      if (!activeTrack) return;
      const now = performance.now();
      const livePosMs = getPosRef.current();
      const durMs =
        typeof activeTrack.duration_ms === "number" && activeTrack.duration_ms > 0
          ? activeTrack.duration_ms
          : null;
      const pastThresholdMs = durMs !== null ? Math.min(5000, Math.max(1000, durMs * 0.4)) : 5000;
      const restartThresholdMs = durMs !== null ? Math.min(2000, Math.max(400, durMs * 0.15)) : 2000;

      if (livePosMs >= pastThresholdMs) {
        accumulatorRef.current.sawPastThreshold = true;
      }

      if (accumulatorRef.current.reported) {
        // Сбрасываем только при реальном повторе трека (с масштабированием порога для коротких скитов)
        if (accumulatorRef.current.sawPastThreshold && livePosMs < restartThresholdMs) {
          accumulatorRef.current.accumulatedMs = 0;
          accumulatorRef.current.reported = false;
          accumulatorRef.current.sawPastThreshold = false;
          accumulatorRef.current.lastTick = now;
        }
        return;
      }

      const last = accumulatorRef.current.lastTick ?? now;
      accumulatorRef.current.lastTick = now;
      const delta = now - last;
      if (delta > 0 && delta < 2000) {
        accumulatorRef.current.accumulatedMs += delta;
      }

      const targetMs =
        durMs !== null && durMs < 30_000
          ? Math.max(1000, Math.min(15_000, durMs * 0.5))
          : 15_000;

      if (accumulatorRef.current.accumulatedMs >= targetMs && !serverOfflineRef.current) {
        accumulatorRef.current.reported = true;
        void api.reportNowPlaying(activeTrack).catch(() => {});
      }
    }, 500);

    return () => {
      clearInterval(interval);
    };
  }, [currentTrackKey, playerStatus]);

  return { resetListenAccumulator };
}
