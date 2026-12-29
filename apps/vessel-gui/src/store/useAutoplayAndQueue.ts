import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { FullState, TrackRef } from "../api/types";
import type { Lang } from "../i18n";
import { trackKey } from "../lib/utils";
import { onAppEvent } from "../lib/appEvents";
import * as api from "../api/commands";
import type { MixContext, PlayTracksOptions, ToastAction } from "./storeTypes";
import { cancelWaveOnAccountChange } from "../lib/waveLifecycle";
import {
  clearLegacyWaveStyle,
  readInitialSmartShuffle,
  readInitialWaveLanguage,
  readInitialWaveNovelty,
  writeSmartShuffle,
} from "./queue/waveStorage";
import {
  createQueueRuntimeRefs,
  createWaveRuntimeRefs,
  type QueueRuntimeRefs,
  type WaveRuntimeRefs,
  type WaveStateSetters,
} from "./queue/queueRefs";
import { useQueueExpansion } from "./queue/useQueueExpansion";
import { useShuffleControls } from "./queue/useShuffleControls";
import { useWaveControls } from "./queue/useWaveControls";

interface UseAutoplayAndQueueProps {
  state: FullState | null;
  lang: Lang;
  refresh: () => Promise<void>;
  showToast: (message: string, error?: boolean, durationMs?: number, action?: ToastAction) => void;
  setHasEverPlayed: React.Dispatch<React.SetStateAction<boolean>>;
}

export function useAutoplayAndQueue({
  state,
  lang,
  refresh,
  showToast,
  setHasEverPlayed,
}: UseAutoplayAndQueueProps) {
  const [waveTracks, setWaveTracks] = useState<TrackRef[]>([]);
  const accountKey =
    state?.account_state?.kind === "authenticated"
      ? state.account_state.user_id
      : state?.account_state?.kind || "signed_out";

  const [isWaveActive, setIsWaveActiveState] = useState<boolean>(false);
  const [waveLoading, setWaveLoading] = useState<boolean>(false);
  const [waveOffline, setWaveOffline] = useState<boolean>(false);
  const [waveMood, setWaveMoodState] = useState<string>("ordinary");
  const [waveLanguage, setWaveLanguageState] = useState<string>(readInitialWaveLanguage);
  const [waveStyleClusterId, setWaveStyleClusterIdState] = useState<string | null>(clearLegacyWaveStyle);
  const [waveNovelty, setWaveNoveltyState] = useState<"familiar" | "balance" | "fresh">(readInitialWaveNovelty);

  const waveRefs = useRef<WaveRuntimeRefs | null>(null);
  if (!waveRefs.current) {
    waveRefs.current = createWaveRuntimeRefs({
      accountKey,
      language: waveLanguage,
      styleClusterId: waveStyleClusterId,
      novelty: waveNovelty,
    });
  }
  waveRefs.current.accountKey = accountKey;

  const queueRefs = useRef<QueueRuntimeRefs | null>(null);
  if (!queueRefs.current) {
    queueRefs.current = createQueueRuntimeRefs(state?.player?.repeat ?? "off");
  }
  queueRefs.current.repeatMode = state?.player?.repeat ?? "off";

  const stateRef = useRef<FullState | null>(state);
  stateRef.current = state;
  const isWaveActiveRef = useRef(isWaveActive);
  isWaveActiveRef.current = isWaveActive;
  const activeMixContextRef = useRef<MixContext | null>(null);
  const smartShuffleRef = useRef(false);

  const setIsWaveActive = useCallback((active: boolean) => {
    if (active && waveRefs.current) {
      waveRefs.current.activatedAt = Date.now();
    }
    setIsWaveActiveState(active);
  }, []);

  const [activeMixContext, setActiveMixContext] = useState<MixContext | null>(null);
  activeMixContextRef.current = activeMixContext;
  const [smartTrackKeys, setSmartTrackKeys] = useState<Set<string>>(() => new Set());
  const [smartShuffle, setSmartShuffleState] = useState<boolean>(readInitialSmartShuffle);
  smartShuffleRef.current = smartShuffle;

  const setSmartShuffle = useCallback((val: boolean) => {
    setSmartShuffleState(val);
    writeSmartShuffle(val);
  }, []);

  const waveRefsNonNull = waveRefs as React.MutableRefObject<WaveRuntimeRefs>;
  const queueRefsNonNull = queueRefs as React.MutableRefObject<QueueRuntimeRefs>;

  const { expandQueueTracks, playNextTrack } = useQueueExpansion({
    state,
    lang,
    refresh,
    showToast,
    isWaveActive,
    activeMixContext,
    smartShuffle,
    setWaveTracks,
    setWaveOffline,
    waveRefs: waveRefsNonNull,
    queueRefs: queueRefsNonNull,
  });

  const { toggleShuffle, toggleSmartShuffle, cycleShuffleMode } = useShuffleControls({
    state,
    lang,
    refresh,
    showToast,
    smartShuffle,
    setSmartShuffle,
    smartTrackKeys,
    setSmartTrackKeys,
  });

  const playTracks = useCallback(
    async (
      tracks: TrackRef[],
      start = 0,
      forceNewQueue = false,
      opts?: PlayTracksOptions,
    ) => {
      const wr = waveRefsNonNull.current;
      const qr = queueRefsNonNull.current;
      setHasEverPlayed(true);

      const targetTrack = tracks[start];

      const curState = stateRef.current;
      const curIsWaveActive = isWaveActiveRef.current;
      const curMixContext = activeMixContextRef.current;
      const curSmartShuffle = smartShuffleRef.current;

      // Если кликнутый трек уже в текущей очереди того же контекста (не Волны/микса, если не запрошено явно),
      // плавно переключаемся без пересоздания очереди.
      if (
        !forceNewQueue &&
        targetTrack &&
        curState?.queue &&
        curState.queue.length > 0 &&
        (opts?.preserveWave || !curIsWaveActive) &&
        (opts?.preserveMix || !curMixContext) &&
        (tracks.length > 1 || curState.queue.length === 1)
      ) {
        const queueKeyIndex = new Map<string, number>();
        for (let qi = 0; qi < curState.queue.length; qi += 1) {
          const k = trackKey(curState.queue[qi]);
          if (!queueKeyIndex.has(k)) queueKeyIndex.set(k, qi);
        }
        const allInQueue = tracks.every((orig) => queueKeyIndex.has(trackKey(orig)));
        const existingIdx = allInQueue ? (queueKeyIndex.get(trackKey(targetTrack)) ?? -1) : -1;
        if (existingIdx >= 0) {
          try {
            const playContext =
              opts?.preserveWave || opts?.preserveStation ? "wave" : (opts?.context ?? "other");
            const waveSid = opts?.preserveWave
              ? (wr.waveSessionId ?? undefined)
              : opts?.preserveStation
                ? (wr.stationSessionId ?? undefined)
                : undefined;
            qr.playbackContext = playContext;
            await api.setPlaybackContext(playContext, waveSid, opts?.collection).catch(() => {});
            await api.playQueueIndex(existingIdx, playContext, waveSid);
            return;
          } catch (e) {
            console.warn("playQueueIndex error, falling back to full playTracks:", e);
          }
        }
      }

      const gen = ++qr.generation;
      qr.lastExpandedIndex = null;
      qr.lastEndedHandledKey = null;
      qr.failedExpandIndex = null;
      qr.failedExpandAttempts = 0;
      qr.backoffUntilMs = 0;
      if (!opts?.preserveWave) {
        setIsWaveActiveState(false);
      }
      if (!opts?.preserveStation) {
        wr.stationSessionId = null;
        wr.stationSeedTrack = null;
      }
      if (!opts?.preserveMix) {
        setActiveMixContext(null);
      }
      const resolvedContext =
        opts?.preserveWave || opts?.preserveStation ? "wave" : (opts?.context ?? "other");
      qr.playbackContext = resolvedContext;
      const preserveOrigin = Boolean(opts?.preserveWave || opts?.preserveStation);
      const normalizedTracks: TrackRef[] = preserveOrigin
        ? tracks
        : tracks.map((t) =>
            t.origin && t.origin !== "original" ? { ...t, origin: "original" } : t,
          );

      if (curSmartShuffle && normalizedTracks.length > 0) {
        // Умное перемешивание остаётся включённым!
        try {
          const pool = [...normalizedTracks];
          const safeStart = Math.max(0, Math.min(start, pool.length - 1));
          const selected = pool.splice(safeStart, 1)[0];
          if (!selected) return;
          for (let i = pool.length - 1; i > 0; i--) {
            const j = Math.floor(Math.random() * (i + 1));
            [pool[i], pool[j]] = [pool[j], pool[i]];
          }
          const baseShuffledQueue = [selected, ...pool];

          const rawProviders = await api.getRecommendationProviders().catch(() => "all");
          const res = await api
            .applySmartShuffle(baseShuffledQueue, 0, rawProviders, false)
            .catch(() => null);
          if (qr.generation !== gen) return;

          const finalQueue = res && res.interleaved_queue && res.interleaved_queue.length > 0
            ? res.interleaved_queue
            : baseShuffledQueue;

          if (res && res.injected_track_keys) {
            setSmartTrackKeys(new Set(res.injected_track_keys));
          }

          if (stateRef.current?.player?.shuffle) {
            await api.setShuffle(false).catch(() => {});
          }
          if (qr.generation !== gen) return;
          const playContext = resolvedContext;
          const waveSid = opts?.preserveWave
            ? (wr.waveSessionId ?? undefined)
            : opts?.preserveStation
              ? (wr.stationSessionId ?? undefined)
              : undefined;
          await api.playTracks(finalQueue, 0, playContext, waveSid, opts?.collection);
          return;
        } catch (error) {
          showToast(String(error), true);
          return;
        }
      }

      // Обычный запуск (без Smart Shuffle)
      setSmartTrackKeys((prev) => (prev.size > 0 ? new Set() : prev));
      try {
        if (!opts?.preserveShuffle) {
          await api.setShuffle(false).catch(() => {});
        }
        if (qr.generation !== gen) return;
        const playContext = resolvedContext;
        const waveSid = opts?.preserveWave
          ? (wr.waveSessionId ?? undefined)
          : opts?.preserveStation
            ? (wr.stationSessionId ?? undefined)
            : undefined;
        await api.playTracks(normalizedTracks, start, playContext, waveSid, opts?.collection);
      } catch (error) {
        showToast(String(error), true);
      }
    },
    [
      showToast,
      setHasEverPlayed,
      waveRefsNonNull,
      queueRefsNonNull,
    ],
  );

  const waveSetters = useMemo<WaveStateSetters>(
    () => ({
      setWaveTracks,
      setIsWaveActive,
      setIsWaveActiveState,
      setWaveOffline,
      setWaveLoading,
      setWaveMoodState,
      setWaveLanguageState,
      setWaveStyleClusterIdState,
      setWaveNoveltyState,
    }),
    [setIsWaveActive],
  );

  const {
    regenerateWave,
    setWaveMood,
    setWaveLanguage,
    applyWaveTuning,
    loadMoreWaveArc,
    startTrackStation,
    excludeTrackFromTaste,
  } = useWaveControls({
    state,
    accountKey,
    lang,
    showToast,
    playTracks,
    playNextTrack,
    waveTracks,
    isWaveActive,
    waveOffline,
    waveSetters,
    waveRefs: waveRefsNonNull,
  });

  // При смене аккаунта сбрасываем флаг инициализации и отменяем летящие запросы волны/очереди (BUG-1)
  useEffect(() => {
    return onAppEvent("vessel:account-changed", () => {
      const wr = waveRefsNonNull.current;
      const qr = queueRefsNonNull.current;
      if (wr.regenTimer !== null) {
        window.clearTimeout(wr.regenTimer);
        wr.regenTimer = null;
      }
      qr.generation += 1;
      qr.expandingGen = null;
      wr.lifecycle = cancelWaveOnAccountChange(wr.lifecycle);
      wr.building = false;
      wr.initialized = false;
      wr.waveSessionId = null;
      wr.stationSessionId = null;
      wr.stationSeedTrack = null;
      qr.lastExpandedIndex = null;
      qr.failedExpandIndex = null;
      qr.failedExpandAttempts = 0;
      qr.backoffUntilMs = 0;
      qr.playbackContext = null;
      qr.lastEndedHandledKey = null;
      qr.prevPlayerStatus = null;
      qr.sessionPlayedKeys.clear();
      qr.sessionSkips.clear();
      qr.sessionLikes.clear();
      setWaveLoading(false);
      setWaveTracks([]);
      setIsWaveActiveState(false);
      setSmartTrackKeys((prev) => (prev.size > 0 ? new Set() : prev));
    });
  }, [waveRefsNonNull, queueRefsNonNull]);

  return {
    waveTracks,
    setWaveTracks,
    isWaveActive,
    setIsWaveActive,
    waveLoading,
    waveOffline,
    waveMood,
    setWaveMood,
    waveLanguage,
    setWaveLanguage,
    waveStyleClusterId,
    waveNovelty,
    applyWaveTuning,
    regenerateWave,
    loadMoreWaveArc,
    startTrackStation,
    excludeTrackFromTaste,
    activeMixContext,
    setActiveMixContext,
    smartTrackKeys,
    smartShuffle,
    setSmartShuffle,
    expandQueueTracks,
    playNextTrack,
    toggleShuffle,
    toggleSmartShuffle,
    cycleShuffleMode,
    playTracks,
  };
}
