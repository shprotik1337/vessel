import { useCallback, useEffect, useRef, useState } from "react";
import type { FullState, Playlist, TrackRef } from "../api/types";
import type { Lang } from "../i18n";
import { trackKey } from "../lib/utils";
import * as api from "../api/commands";
import type { MixContext, PlayTracksOptions, ToastAction } from "./storeTypes";
import {
  cancelWaveOnAccountChange,
  createWaveLifecycleState,
  type WaveLifecycleState,
} from "../lib/waveLifecycle";
import {
  clearLegacyWaveStyle,
  readInitialSmartShuffle,
  readInitialWaveLanguage,
  readInitialWaveNovelty,
  writeSmartShuffle,
} from "./queue/waveStorage";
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
  const accountKeyRef = useRef<string>(accountKey);
  accountKeyRef.current = accountKey;

  const [isWaveActive, setIsWaveActiveState] = useState<boolean>(false);
  const [waveLoading, setWaveLoading] = useState<boolean>(false);
  const [waveOffline, setWaveOffline] = useState<boolean>(false);
  const [waveMood, setWaveMoodState] = useState<string>("ordinary");
  const [waveLanguage, setWaveLanguageState] = useState<string>(readInitialWaveLanguage);
  const [waveStyleClusterId, setWaveStyleClusterIdState] = useState<string | null>(clearLegacyWaveStyle);
  const [waveNovelty, setWaveNoveltyState] = useState<"familiar" | "balance" | "fresh">(readInitialWaveNovelty);

  const waveMoodRef = useRef<string>("ordinary");
  const waveLanguageRef = useRef<string>(waveLanguage);
  const waveStyleRef = useRef<string | null>(waveStyleClusterId);
  const waveNoveltyRef = useRef<"familiar" | "balance" | "fresh">(waveNovelty);
  const waveSessionIdRef = useRef<string | null>(null);
  const stationSessionIdRef = useRef<string | null>(null);
  const waveActivatedAtRef = useRef<number>(0);
  const waveInitializedRef = useRef<boolean>(false);
  const waveBuildingRef = useRef<boolean>(false);
  const waveDirtyRef = useRef<boolean>(false);
  const waveRegenTimerRef = useRef<number | null>(null);
  const waveLifecycleRef = useRef<WaveLifecycleState>(createWaveLifecycleState());

  const setIsWaveActive = useCallback((active: boolean) => {
    if (active) {
      waveActivatedAtRef.current = Date.now();
    }
    setIsWaveActiveState(active);
  }, []);

  const [activeMixContext, setActiveMixContext] = useState<MixContext | null>(null);
  const [externalPlaylist, setExternalPlaylist] = useState<Playlist | null>(null);
  const [smartTrackKeys, setSmartTrackKeys] = useState<Set<string>>(() => new Set());
  const [smartShuffle, setSmartShuffleState] = useState<boolean>(readInitialSmartShuffle);

  const setSmartShuffle = useCallback((val: boolean) => {
    setSmartShuffleState(val);
    writeSmartShuffle(val);
  }, []);

  const expandingQueueRef = useRef(false);
  const queueGenerationRef = useRef<number>(0);
  const lastExpandedIndexRef = useRef<number | null>(null);
  const lastExpandedTimeRef = useRef<number>(0);
  const sessionPlayedKeysRef = useRef<Set<string>>(new Set());
  const sessionSkipsRef = useRef<Set<string>>(new Set());
  const sessionLikesRef = useRef<Set<string>>(new Set());
  const lastTrackStartTimeRef = useRef<number>(Date.now());
  const lastTrackKeyRef = useRef<string | null>(null);
  const lastEndedHandledKeyRef = useRef<string | null>(null);
  const prevPlayerStatusRef = useRef<string | null>(null);
  const repeatModeRef = useRef<string>(state?.player?.repeat ?? "off");
  const prevRepeatModeRef = useRef<string | null>(null);
  repeatModeRef.current = state?.player?.repeat ?? "off";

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
    waveSessionIdRef,
    stationSessionIdRef,
    waveMoodRef,
    waveLanguageRef,
    waveStyleRef,
    waveNoveltyRef,
    expandingQueueRef,
    queueGenerationRef,
    lastExpandedIndexRef,
    lastExpandedTimeRef,
    sessionPlayedKeysRef,
    sessionSkipsRef,
    sessionLikesRef,
    lastTrackStartTimeRef,
    lastTrackKeyRef,
    lastEndedHandledKeyRef,
    prevPlayerStatusRef,
    repeatModeRef,
    prevRepeatModeRef,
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
      setHasEverPlayed(true);

      const targetTrack = tracks[start];

      // Если кликнутый трек уже в текущей очереди того же контекста (не Волны/микса, если не запрошено явно),
      // плавно переключаемся без пересоздания очереди.
      if (
        !forceNewQueue &&
        targetTrack &&
        state?.queue &&
        state.queue.length > 0 &&
        (opts?.preserveWave || !isWaveActive) &&
        (opts?.preserveMix || !activeMixContext) &&
        (tracks.length > 1 || state.queue.length === 1) &&
        tracks.every((orig) => state.queue.some((q) => trackKey(q) === trackKey(orig)))
      ) {
        const existingIdx = state.queue.findIndex((t) => trackKey(t) === trackKey(targetTrack));
        if (existingIdx >= 0) {
          try {
            const playContext = opts?.preserveWave ? "wave" : (opts?.context ?? "other");
            const waveSid = opts?.preserveWave ? (waveSessionIdRef.current ?? undefined) : undefined;
            await api.setPlaybackContext(playContext, waveSid, opts?.collection).catch(() => {});
            await api.playQueueIndex(existingIdx, playContext, waveSid);
            await refresh();
            return;
          } catch (e) {
            console.warn("playQueueIndex error, falling back to full playTracks:", e);
          }
        }
      }

      const gen = ++queueGenerationRef.current;
      lastExpandedIndexRef.current = null;
      lastEndedHandledKeyRef.current = null;
      if (!opts?.preserveWave) {
        setIsWaveActiveState(false);
      }
      if (!opts?.preserveStation) {
        stationSessionIdRef.current = null;
      }
      if (!opts?.preserveMix) {
        setActiveMixContext(null);
      }

      if (smartShuffle && tracks.length > 0) {
        // Умное перемешивание остаётся включённым!
        try {
          // 1. Формируем перемешанный базовый плейлист с выбранным стартовым треком на первой позиции
          const pool = [...tracks];
          const safeStart = Math.max(0, Math.min(start, pool.length - 1));
          const selected = pool.splice(safeStart, 1)[0];
          if (!selected) return;
          // Честный Fisher-Yates shuffle для оставшихся треков
          for (let i = pool.length - 1; i > 0; i--) {
            const j = Math.floor(Math.random() * (i + 1));
            [pool[i], pool[j]] = [pool[j], pool[i]];
          }
          const baseShuffledQueue = [selected, ...pool];

          // 2. ДО старта воспроизведения запрашиваем рекомендации и интерливим очередь
          const rawProviders = await api.getRecommendationProviders().catch(() => "all");
          const res = await api.applySmartShuffle(baseShuffledQueue, 0, rawProviders).catch(() => null);
          if (queueGenerationRef.current !== gen) return;

          const finalQueue = res && res.interleaved_queue && res.interleaved_queue.length > 0
            ? res.interleaved_queue
            : baseShuffledQueue;

          if (res && res.injected_track_keys) {
            setSmartTrackKeys(new Set(res.injected_track_keys));
          }

          // 3. Запускаем уже готовую собранную очередь сразу с рекомендациями
          if (state?.player?.shuffle) {
            await api.setShuffle(false);
          }
          if (queueGenerationRef.current !== gen) return;
          const playContext = opts?.preserveWave ? "wave" : (opts?.context ?? "other");
          const waveSid = opts?.preserveWave ? (waveSessionIdRef.current ?? undefined) : undefined;
          await api.playTracks(finalQueue, 0, playContext, waveSid, opts?.collection);
          await refresh();
          return;
        } catch (error) {
          console.warn("Smart shuffle playTracks error:", error);
        }
      }

      // Обычный запуск (без Smart Shuffle)
      try {
        if (!opts?.preserveShuffle) {
          await api.setShuffle(false).catch(() => {});
        }
        if (queueGenerationRef.current !== gen) return;
        const playContext = opts?.preserveWave ? "wave" : (opts?.context ?? "other");
        const waveSid = opts?.preserveWave ? (waveSessionIdRef.current ?? undefined) : undefined;
        await api.playTracks(tracks, start, playContext, waveSid, opts?.collection);
        await refresh();
      } catch (error) {
        showToast(String(error), true);
      }
    },
    [
      activeMixContext,
      isWaveActive,
      refresh,
      showToast,
      smartShuffle,
      state?.player?.shuffle,
      state?.queue,
      setHasEverPlayed,
    ],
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
    setWaveTracks,
    isWaveActive,
    setIsWaveActive,
    setIsWaveActiveState,
    waveOffline,
    setWaveOffline,
    setWaveLoading,
    setWaveMoodState,
    setWaveLanguageState,
    setWaveStyleClusterIdState,
    setWaveNoveltyState,
    accountKeyRef,
    waveMoodRef,
    waveLanguageRef,
    waveStyleRef,
    waveNoveltyRef,
    waveSessionIdRef,
    stationSessionIdRef,
    waveActivatedAtRef,
    waveInitializedRef,
    waveBuildingRef,
    waveDirtyRef,
    waveRegenTimerRef,
    waveLifecycleRef,
  });

  // При смене аккаунта сбрасываем флаг инициализации и отменяем летящие запросы волны/очереди (BUG-1)
  useEffect(() => {
    const onAccountChanged = () => {
      if (waveRegenTimerRef.current !== null) {
        window.clearTimeout(waveRegenTimerRef.current);
        waveRegenTimerRef.current = null;
      }
      queueGenerationRef.current += 1;
      waveLifecycleRef.current = cancelWaveOnAccountChange(waveLifecycleRef.current);
      waveBuildingRef.current = false;
      waveInitializedRef.current = false;
      waveSessionIdRef.current = null;
      stationSessionIdRef.current = null;
      lastExpandedIndexRef.current = null;
      lastEndedHandledKeyRef.current = null;
      prevPlayerStatusRef.current = null;
      sessionPlayedKeysRef.current.clear();
      sessionSkipsRef.current.clear();
      sessionLikesRef.current.clear();
      setWaveLoading(false);
      setWaveOffline(false);
      setIsWaveActiveState(false);
      setActiveMixContext(null);
      setSmartShuffle(false);
      setSmartTrackKeys(new Set());
    };
    window.addEventListener("vessel:account-changed", onAccountChanged);
    return () => window.removeEventListener("vessel:account-changed", onAccountChanged);
  }, [setSmartShuffle]);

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
    externalPlaylist,
    setExternalPlaylist,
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
