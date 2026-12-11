import { useCallback, useEffect, useRef, useState } from "react";
import type { FullState, Playlist, QueueContext, TrackRef } from "../api/types";
import type { Lang } from "../i18n";
import { trackKey, dedupe } from "../lib/utils";
import * as api from "../api/commands";
import type { MixContext, PlayTracksOptions, ToastAction } from "./storeTypes";
import { semanticTrackKey } from "./storeUtils";

interface UseAutoplayAndQueueProps {
  state: FullState | null;
  lang: Lang;
  refresh: () => Promise<void>;
  showToast: (message: string, error?: boolean, durationMs?: number, action?: ToastAction) => void;
  setHasEverPlayed: React.Dispatch<React.SetStateAction<boolean>>;
}

const WAVE_CACHE_STORAGE_KEY = "vessel_wave_cache_v1";
const WAVE_CACHE_TTL_MS = 6 * 60 * 60 * 1000;

function readPersistedWave(accountKey: string): { sessionId: string | null; tracks: TrackRef[] } | null {
  try {
    const raw = localStorage.getItem(WAVE_CACHE_STORAGE_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw);
    if (
      !parsed ||
      parsed.accountKey !== accountKey ||
      !Array.isArray(parsed.tracks) ||
      parsed.tracks.length === 0 ||
      typeof parsed.ts !== "number" ||
      Date.now() - parsed.ts > WAVE_CACHE_TTL_MS
    ) {
      return null;
    }
    return {
      sessionId: typeof parsed.sessionId === "string" ? parsed.sessionId : null,
      tracks: parsed.tracks,
    };
  } catch {
    return null;
  }
}

function writePersistedWave(accountKey: string, sessionId: string | null, tracks: TrackRef[]) {
  try {
    localStorage.setItem(
      WAVE_CACHE_STORAGE_KEY,
      JSON.stringify({
        accountKey,
        sessionId,
        tracks: tracks.slice(0, 60),
        ts: Date.now(),
      }),
    );
  } catch {}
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
  const [waveLanguage, setWaveLanguageState] = useState<string>(() => {
    try {
      return localStorage.getItem("vessel_wave_language") || "any";
    } catch {
      return "any";
    }
  });
  const [waveStyleClusterId, setWaveStyleClusterIdState] = useState<string | null>(() => {
    try {
      localStorage.removeItem("vessel_wave_style");
    } catch {}
    return null;
  });
  const [waveNovelty, setWaveNoveltyState] = useState<"familiar" | "balance" | "fresh">(() => {
    try {
      const saved = localStorage.getItem("vessel_wave_novelty");
      return saved === "familiar" || saved === "fresh" ? saved : "balance";
    } catch {
      return "balance";
    }
  });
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
  const waveRequestIdRef = useRef<number>(0);

  const setIsWaveActive = useCallback((active: boolean) => {
    if (active) {
      waveActivatedAtRef.current = Date.now();
    }
    setIsWaveActiveState(active);
  }, []);
  const [activeMixContext, setActiveMixContext] = useState<MixContext | null>(null);
  const [externalPlaylist, setExternalPlaylist] = useState<Playlist | null>(null);
  const [smartTrackKeys, setSmartTrackKeys] = useState<Set<string>>(() => new Set());
  const [smartShuffle, setSmartShuffleState] = useState<boolean>(() => {
    try {
      return localStorage.getItem("vessel_smart_shuffle") === "true";
    } catch {
      return false;
    }
  });

  const setSmartShuffle = useCallback((val: boolean) => {
    setSmartShuffleState(val);
    try {
      if (val) {
        localStorage.setItem("vessel_smart_shuffle", "true");
      } else {
        localStorage.removeItem("vessel_smart_shuffle");
      }
    } catch {
      // ignore
    }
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

  useEffect(() => {
    lastExpandedIndexRef.current = null;
    lastEndedHandledKeyRef.current = null;
  }, [activeMixContext, isWaveActive]);

  // При включении повтора ("all" / "one") отменяем летящие autoplay-запросы и
  // при необходимости убираем уже предзагруженный непроигранный хвост autoplay-треков.
  useEffect(() => {
    const curRepeat = state?.player?.repeat ?? null;
    if (!curRepeat) return;
    const prevRepeat = prevRepeatModeRef.current;
    prevRepeatModeRef.current = curRepeat;
    if (prevRepeat === "off" && curRepeat !== "off") {
      queueGenerationRef.current += 1;
      lastExpandedIndexRef.current = null;
      if (
        !isWaveActive &&
        !activeMixContext &&
        !stationSessionIdRef.current &&
        state &&
        state.queue_index !== null
      ) {
        const curIdx = state.queue_index;
        const curTrack = state.queue[curIdx];
        if (curTrack && curTrack.origin !== "autoplay") {
          let trimEnd = state.queue.length;
          while (trimEnd > curIdx + 1 && state.queue[trimEnd - 1]?.origin === "autoplay") {
            trimEnd -= 1;
          }
          if (trimEnd < state.queue.length) {
            const trimmed = state.queue.slice(0, trimEnd);
            void api
              .reorderQueue(trimmed)
              .then(() => refresh())
              .catch(() => {});
          }
        }
      }
    }
  }, [state?.player?.repeat, isWaveActive, activeMixContext, refresh]);

  useEffect(() => {
    if (!state || state.queue_index === null) return;
    const curTrack = state.queue[state.queue_index];
    if (!curTrack) return;
    const curKey = semanticTrackKey(curTrack);

    if (lastTrackKeyRef.current !== curKey) {
      if (lastTrackKeyRef.current) {
        lastEndedHandledKeyRef.current = null;
        const timeSpentMs = Date.now() - lastTrackStartTimeRef.current;
        // Если предыдущий трек играл меньше 15 секунд при не остановленном плеере — это явный skip
        if (timeSpentMs < 15000 && state.player?.status !== "stopped") {
          sessionSkipsRef.current.add(lastTrackKeyRef.current);
        } else {
          sessionPlayedKeysRef.current.add(lastTrackKeyRef.current);
        }
      }
      lastTrackKeyRef.current = curKey;
      lastTrackStartTimeRef.current = Date.now();
    }
  }, [state?.queue_index, state?.player?.status]);

  const expandQueueTracks = useCallback(
    async (count = 8, force = false): Promise<TrackRef[]> => {
      if (repeatModeRef.current !== "off") return [];
      if (expandingQueueRef.current) return [];
      if (!force && Date.now() - lastExpandedTimeRef.current < 3000) return [];
      const startGeneration = queueGenerationRef.current;
      expandingQueueRef.current = true;
      lastExpandedTimeRef.current = Date.now();
      try {
        const rawProviders = await api
          .getRecommendationProviders()
          .catch(() => api.getWaveProviders().catch(() => "all"));
        if (queueGenerationRef.current !== startGeneration || repeatModeRef.current !== "off") {
          return [];
        }

        const fresh = await api.getState().catch(() => state);
        if (
          queueGenerationRef.current !== startGeneration ||
          (fresh?.player?.repeat ?? repeatModeRef.current) !== "off"
        ) {
          return [];
        }

        const currentQueue = fresh?.queue ?? state?.queue ?? [];
        const currentIndex = fresh?.queue_index ?? state?.queue_index ?? 0;

        if (isWaveActive || stationSessionIdRef.current) {
          const activeSid = isWaveActive ? waveSessionIdRef.current : stationSessionIdRef.current;
          // Серверная «Моя волна» или Станция по треку
          const existingKeys = currentQueue.map(trackKey);
          const existingSemantics = new Set(currentQueue.map(semanticTrackKey));
          const existingSet = new Set(existingKeys);
          let more: TrackRef[] = [];
          try {
            if (activeSid) {
              const resp = await api.nextServerWave({
                sessionId: activeSid,
                size: Math.max(count * 2, 16),
                excludeCanonicalKeys: existingKeys.slice(-80),
              });
              if (queueGenerationRef.current !== startGeneration || repeatModeRef.current !== "off") {
                return [];
              }
              if (isWaveActive) {
                waveSessionIdRef.current = resp.session_id;
              } else {
                stationSessionIdRef.current = resp.session_id;
              }
              more = resp.tracks;
              setWaveOffline(false);
            } else {
              const resp = await api.startServerWave({
                mood: waveMoodRef.current,
                language: waveLanguageRef.current,
                styleClusterId: waveStyleRef.current,
                novelty: waveNoveltyRef.current,
                size: 20,
                providers: rawProviders,
                excludeCanonicalKeys: existingKeys.slice(-80),
              });
              if (queueGenerationRef.current !== startGeneration || repeatModeRef.current !== "off") {
                return [];
              }
              waveSessionIdRef.current = resp.session_id;
              more = resp.tracks;
              setWaveOffline(false);
            }
          } catch {
            if (isWaveActive) {
              try {
                const resp = await api.startServerWave({
                  mood: waveMoodRef.current,
                  language: waveLanguageRef.current,
                  styleClusterId: waveStyleRef.current,
                  novelty: waveNoveltyRef.current,
                  size: 20,
                  providers: rawProviders,
                  excludeCanonicalKeys: existingKeys.slice(-80),
                });
                if (queueGenerationRef.current !== startGeneration || repeatModeRef.current !== "off") {
                  return [];
                }
                waveSessionIdRef.current = resp.session_id;
                more = resp.tracks;
                setWaveOffline(false);
              } catch {
                if (queueGenerationRef.current !== startGeneration) return [];
                setWaveOffline(true);
                more = [];
              }
            }
          }
          if (queueGenerationRef.current !== startGeneration || repeatModeRef.current !== "off") {
            return [];
          }

          const byKey = dedupe(more).filter((t) => !existingSet.has(trackKey(t)));
          const strictNew = byKey.filter((t) => !existingSemantics.has(semanticTrackKey(t)));
          const chunk = (strictNew.length >= Math.min(4, count) ? strictNew : byKey).slice(0, count);
          if (chunk.length > 0) {
            if (isWaveActive) {
              setWaveTracks((prev) => dedupe([...prev, ...chunk]));
            }
            for (const t of chunk) {
              if (queueGenerationRef.current !== startGeneration || repeatModeRef.current !== "off") {
                return [];
              }
              await api.addToQueue(t);
            }
            if (queueGenerationRef.current !== startGeneration) return [];
            await refresh();
          }
          return chunk;
        }

        // Единый бэкенд Autoplay / Infinite Queue / Smart Shuffle:
        const currentTrack = currentQueue[currentIndex] ?? null;
        const recentPlayed = currentQueue.slice(Math.max(0, currentIndex - 15), currentIndex);
        const remainingQueue = currentQueue.slice(currentIndex + 1);

        const context: QueueContext = {
          current_track: currentTrack,
          recent_played: recentPlayed,
          remaining_queue: remainingQueue,
          session_played_keys: Array.from(sessionPlayedKeysRef.current),
          feedback_skips: Array.from(sessionSkipsRef.current),
          feedback_likes: Array.from(sessionLikesRef.current),
        };

        const chunk = await api.getNextAutoplayChunk(context, count, rawProviders).catch((err) => {
          console.warn("Autoplay chunk error:", err);
          return [];
        });
        if (queueGenerationRef.current !== startGeneration || repeatModeRef.current !== "off") {
          return [];
        }

        if (chunk.length > 0) {
          for (const track of chunk) {
            if (queueGenerationRef.current !== startGeneration || repeatModeRef.current !== "off") {
              return [];
            }
            await api.addToQueue(track);
          }
          if (queueGenerationRef.current !== startGeneration) return [];
          await refresh();
        }
        return chunk;
      } catch (e) {
        console.warn("expandQueueTracks error:", e);
        return [];
      } finally {
        expandingQueueRef.current = false;
      }
    },
    [activeMixContext, isWaveActive, state, refresh],
  );

  const playNextTrack = useCallback(async () => {
    if (!state) return;
    const qIndex = state.queue_index ?? 0;
    const qLen = state.queue.length;
    const repeatMode = state.player?.repeat ?? "off";

    const isAutoSimilarEnabled = localStorage.getItem("vessel_auto_similar") !== "false";
    const hasActiveStation = Boolean(stationSessionIdRef.current);
    const isInfiniteMode = isWaveActive || !!activeMixContext || hasActiveStation || isAutoSimilarEnabled;

    // При включённом повторе ("all" или "one") НЕ расширяем очередь —
    // отдаём переключение Rust-ядру (повтор очереди с 0 / переход по очереди).
    if (repeatMode === "off" && qIndex >= qLen - 1) {
      if (isInfiniteMode || smartShuffle) {
        showToast(
          isWaveActive
            ? (lang === "ru" ? "Генерация волны..." : "Generating wave...")
            : activeMixContext
              ? (lang === "ru" ? "Продолжение микса..." : "Continuing mix...")
              : smartShuffle
                ? (lang === "ru" ? "Подбор треков (Smart Shuffle)..." : "Generating Smart Shuffle tracks...")
                : (lang === "ru" ? "Автопродолжение очереди..." : "Autoplaying next tracks..."),
          false,
          2000
        );
        const added = await expandQueueTracks(8, true);
        if (added.length > 0) {
          await api.next();
          await refresh();
          return;
        }
      }
    }

    try {
      await api.next();
      await refresh();
    } catch (err) {
      showToast(String(err), true);
    }
  }, [state, isWaveActive, activeMixContext, smartShuffle, expandQueueTracks, refresh, lang, showToast]);

  useEffect(() => {
    const curStatus = state?.player?.status ?? null;
    const prevStatus = prevPlayerStatusRef.current;
    prevPlayerStatusRef.current = curStatus;

    if (!state || state.queue.length === 0 || state.queue_index === null) return;
    const repeatMode = state.player?.repeat ?? "off";
    // Повтор ("all" или "one") полностью отключает бесконечное докидывание треков
    if (repeatMode !== "off") return;

    const isAutoSimilarEnabled = localStorage.getItem("vessel_auto_similar") !== "false";
    const hasActiveStation = Boolean(stationSessionIdRef.current);
    const shouldAutoplay = isWaveActive || !!activeMixContext || hasActiveStation || isAutoSimilarEnabled;
    if (!shouldAutoplay) return;

    const remaining = state.queue.length - 1 - state.queue_index;
    const isInfiniteStream = isWaveActive || !!activeMixContext || hasActiveStation;
    // Для бесконечной Волны, станций и миксов заранее держим буфер >= 6 треков вперёд;
    // для обычных альбомов/плейлистов подбираем похожие на последнем треке (при длине > 1)
    const isNearEnd = isInfiniteStream
      ? remaining <= 6
      : remaining === 0 && state.queue.length > 1;
    const isPlayingOrBuffering = curStatus === "playing" || curStatus === "buffering";

    // 1. Упреждающий префетч бесконечного потока
    if (
      isPlayingOrBuffering &&
      isNearEnd &&
      !expandingQueueRef.current &&
      lastExpandedIndexRef.current !== state.queue_index
    ) {
      lastExpandedIndexRef.current = state.queue_index;
      void expandQueueTracks(isInfiniteStream ? 12 : 8).then((added) => {
        // Если запрос не смог добавить треки (пустой ответ или сетевой сбой),
        // сбрасываем блокировку, чтобы после throttling backoff (через 3 с)
        // была возможность повторить попытку до того, как трек закончится
        if (!added || added.length === 0) {
          lastExpandedIndexRef.current = null;
        }
      });
      return;
    }

    // 2. Естественное окончание очереди: срабатываем ТОЛЬКО при реальном переходе
    // из playing -> stopped (не при холодном старте приложения или ошибке/остановке).
    const transitionedFromPlaying = prevStatus === "playing";
    if (
      curStatus === "stopped" &&
      transitionedFromPlaying &&
      remaining === 0 &&
      lastTrackKeyRef.current &&
      lastEndedHandledKeyRef.current !== lastTrackKeyRef.current &&
      !expandingQueueRef.current
    ) {
      lastEndedHandledKeyRef.current = lastTrackKeyRef.current;
      void (async () => {
        try {
          const added = await expandQueueTracks(8, true);
          if (added.length > 0 && repeatModeRef.current === "off") {
            await api.next();
            await refresh();
          }
        } catch (e) {
          console.warn("Autoplay natural end recovery error:", e);
        }
      })();
    }
  }, [
    state?.queue_index,
    state?.queue.length,
    state?.player?.status,
    state?.player?.repeat,
    activeMixContext,
    isWaveActive,
    expandQueueTracks,
    refresh,
  ]);

  const toggleShuffle = useCallback(async () => {
    if (!state) return;
    const nextVal = !state.player.shuffle;
    try {
      await api.setShuffle(nextVal);
      await refresh();
      showToast(
        lang === "ru"
          ? (nextVal ? "Случайный порядок включён" : "Случайный порядок выключен")
          : (nextVal ? "Shuffle on" : "Shuffle off")
      );
    } catch (e) {
      showToast(String(e), true);
    }
  }, [state, lang, refresh, showToast]);

  const toggleSmartShuffle = useCallback(async () => {
    if (!state) return;
    if (smartShuffle) {
      // Выключаем умное перемешивание для текущей очереди
      setSmartShuffle(false);
      try {
        const fresh = await api.getState().catch(() => state);
        if (fresh && fresh.queue_index !== null) {
          const curIdx = fresh.queue_index;
          const played = fresh.queue.slice(0, curIdx + 1);
          const unplayedClean = fresh.queue.slice(curIdx + 1).filter(
            (t) => t.origin !== "smart_shuffle" && !smartTrackKeys.has(trackKey(t))
          );
          const newQueue = [...played, ...unplayedClean];
          if (newQueue.length !== fresh.queue.length) {
            await api.reorderQueue(newQueue);
          }
        }
        setSmartTrackKeys(new Set());
        await refresh();
      } catch (e) {
        showToast(String(e), true);
      }
    } else {
      // Включаем умное перемешивание для текущей очереди
      try {
        if (!state.player.shuffle) {
          await api.setShuffle(true);
        }
        const fresh = await api.getState().catch(() => state);
        const currentQueue = fresh?.queue ?? state.queue ?? [];
        const currentIndex = fresh?.queue_index ?? state.queue_index ?? 0;
        if (currentQueue.length === 0) {
          showToast(lang === "ru" ? "Очередь пуста" : "Queue is empty");
          return;
        }
        showToast(lang === "ru" ? "Умное перемешивание очереди…" : "Applying Smart Shuffle…", false, 1500);
        const rawProviders = await api.getRecommendationProviders().catch(() => "all");
        const res = await api.applySmartShuffle(currentQueue, currentIndex, rawProviders);
        if (res && res.interleaved_queue.length > 0) {
          setSmartTrackKeys(new Set(res.injected_track_keys));
          setSmartShuffle(true);
          await refresh();
        }
      } catch (e) {
        showToast(String(e), true);
      }
    }
  }, [state, smartShuffle, smartTrackKeys, lang, refresh, showToast, setSmartShuffle]);

  const cycleShuffleMode = useCallback(async () => {
    if (!state) return;
    const isStandardShuffle = !!state.player.shuffle && !smartShuffle;
    const isSmartShuffle = smartShuffle;

    if (!isStandardShuffle && !isSmartShuffle) {
      // 1. Off -> Standard Shuffle
      setSmartShuffle(false);
      try {
        await api.setShuffle(true);
        await refresh();
        showToast(lang === "ru" ? "Случайный порядок" : "Shuffle on");
      } catch (e) {
        showToast(String(e), true);
      }
    } else if (isStandardShuffle) {
      // 2. Standard Shuffle -> Smart Shuffle (очередь остаётся перемешанной + добавляются рекомендации)
      try {
        if (!state.player.shuffle) {
          await api.setShuffle(true);
        }
        const fresh = await api.getState().catch(() => state);
        const currentQueue = fresh?.queue ?? state.queue ?? [];
        const currentIndex = fresh?.queue_index ?? state.queue_index ?? 0;
        if (currentQueue.length === 0) {
          showToast(lang === "ru" ? "Очередь пуста" : "Queue is empty");
          return;
        }
        showToast(lang === "ru" ? "Умное перемешивание…" : "Applying Smart Shuffle…", false, 1500);
        const rawProviders = await api.getRecommendationProviders().catch(() => "all");
        const res = await api.applySmartShuffle(currentQueue, currentIndex, rawProviders);
        if (res && res.interleaved_queue.length > 0) {
          setSmartTrackKeys(new Set(res.injected_track_keys));
          setSmartShuffle(true);
          await refresh();
        }
      } catch (e) {
        showToast(String(e), true);
      }
    } else {
      // 3. Smart Shuffle -> Off
      setSmartShuffle(false);
      try {
        await api.setShuffle(false);
        const fresh = await api.getState().catch(() => state);
        if (fresh && fresh.queue_index !== null) {
          const curIdx = fresh.queue_index;
          const played = fresh.queue.slice(0, curIdx + 1);
          const unplayedClean = fresh.queue.slice(curIdx + 1).filter(
            (t) => t.origin !== "smart_shuffle" && !smartTrackKeys.has(trackKey(t))
          );
          const newQueue = [...played, ...unplayedClean];
          if (newQueue.length !== fresh.queue.length) {
            await api.reorderQueue(newQueue);
          }
        }
        setSmartTrackKeys(new Set());
        await refresh();
        showToast(lang === "ru" ? "Случайный порядок выключен" : "Shuffle off");
      } catch (e) {
        showToast(String(e), true);
      }
    }
  }, [state, smartShuffle, smartTrackKeys, lang, refresh, showToast, setSmartShuffle]);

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

  const regenerateWave = useCallback(
    async (opts?: { force?: boolean; autoplay?: boolean }): Promise<TrackRef[]> => {
      const force = opts?.force ?? false;
      const autoplay = opts?.autoplay ?? false;
      if (waveBuildingRef.current && !force) return [];

      const reqId = ++waveRequestIdRef.current;
      waveBuildingRef.current = true;
      setWaveLoading(true);
      try {
        const rawProviders = await api
          .getRecommendationProviders()
          .catch(() => api.getWaveProviders().catch(() => "all"));
        const filter = rawProviders && rawProviders.trim().length > 0 ? rawProviders : "all";
        const resp = await api.startServerWave({
          mood: waveMoodRef.current,
          language: waveLanguageRef.current,
          styleClusterId: waveStyleRef.current,
          novelty: waveNoveltyRef.current,
          size: 20,
          providers: filter,
        });

        // Игнорируем устаревший ответ, если за это время стартовала более новая генерация
        if (reqId !== waveRequestIdRef.current) {
          return resp.tracks;
        }

        waveSessionIdRef.current = resp.session_id;
        setWaveOffline(false);
        const unique = dedupe(resp.tracks);
        setWaveTracks(unique);
        if (unique.length > 0) {
          writePersistedWave(accountKeyRef.current, resp.session_id, unique);
        }
        waveInitializedRef.current = true;
        waveDirtyRef.current = false;

        if (autoplay) {
          if (unique.length > 0) {
            setIsWaveActive(true);
            await playTracks(unique, 0, true, { preserveWave: true });
          } else {
            showToast(
              lang === "ru"
                ? "В выбранных сервисах нет треков для Моей волны"
                : "No tracks found for My Wave in selected services",
              true,
            );
          }
        }
        return unique;
      } catch (err) {
        if (reqId === waveRequestIdRef.current) {
          setWaveOffline(true);
          if (!isWaveActive) {
            setWaveTracks([]);
          }
        }
        if (autoplay) {
          showToast(
            lang === "ru"
              ? "Нет подключения к серверу — Моя волна загрузится при появлении сети"
              : "Server unavailable — My Wave will load when online",
            true,
          );
        }
        return [];
      } finally {
        if (reqId === waveRequestIdRef.current) {
          waveBuildingRef.current = false;
          setWaveLoading(false);
        }
      }
    },
    [isWaveActive, lang, playTracks, setIsWaveActive, showToast],
  );

  const setWaveMood = useCallback(
    (mood: string) => {
      const normalized = mood.trim() || "ordinary";
      waveMoodRef.current = normalized;
      setWaveMoodState(normalized);
      try {
        localStorage.setItem("vessel_wave_mood", normalized);
      } catch {
        // ignore
      }
      if (waveRegenTimerRef.current) window.clearTimeout(waveRegenTimerRef.current);
      waveRegenTimerRef.current = window.setTimeout(() => {
        void regenerateWave({ force: true, autoplay: false });
      }, 150);
    },
    [regenerateWave],
  );

  const setWaveLanguage = useCallback(
    (language: string) => {
      const normalized = language.trim() || "any";
      waveLanguageRef.current = normalized;
      setWaveLanguageState(normalized);
      try {
        localStorage.setItem("vessel_wave_language", normalized);
      } catch {
        // ignore
      }
      if (waveRegenTimerRef.current) window.clearTimeout(waveRegenTimerRef.current);
      waveRegenTimerRef.current = window.setTimeout(() => {
        void regenerateWave({ force: true, autoplay: false });
      }, 150);
    },
    [regenerateWave],
  );

  const applyWaveTuning = useCallback(
    async (opts: {
      styleClusterId: string | null;
      novelty: "familiar" | "balance" | "fresh";
      language: string;
      autoplay?: boolean;
    }): Promise<TrackRef[]> => {
      const nextStyle =
        opts.styleClusterId && opts.styleClusterId !== "auto"
          ? opts.styleClusterId.trim()
          : null;
      const nextNovelty = opts.novelty;
      const nextLang = opts.language.trim() || "any";

      waveStyleRef.current = nextStyle;
      waveNoveltyRef.current = nextNovelty;
      waveLanguageRef.current = nextLang;

      setWaveStyleClusterIdState(nextStyle);
      setWaveNoveltyState(nextNovelty);
      setWaveLanguageState(nextLang);

      try {
        if (nextStyle) {
          localStorage.setItem("vessel_wave_style", nextStyle);
        } else {
          localStorage.removeItem("vessel_wave_style");
        }
        localStorage.setItem("vessel_wave_novelty", nextNovelty);
        localStorage.setItem("vessel_wave_language", nextLang);
        localStorage.removeItem(WAVE_CACHE_STORAGE_KEY);
      } catch {}

      if (waveRegenTimerRef.current) {
        window.clearTimeout(waveRegenTimerRef.current);
        waveRegenTimerRef.current = null;
      }
      return regenerateWave({ force: true, autoplay: opts.autoplay ?? false });
    },
    [regenerateWave],
  );

  useEffect(() => {
    const onOnline = () => {
      if (waveOffline) {
        void regenerateWave({ force: true, autoplay: false });
      }
    };
    const onServerReconnected = () => {
      setWaveOffline(false);
      void regenerateWave({ force: true, autoplay: false });
    };
    window.addEventListener("online", onOnline);
    window.addEventListener("vessel:server-reconnected", onServerReconnected);
    if (!waveOffline) {
      return () => {
        window.removeEventListener("online", onOnline);
        window.removeEventListener("vessel:server-reconnected", onServerReconnected);
      };
    }
    const timer = window.setInterval(() => {
      if (!waveBuildingRef.current && !state?.server_offline) {
        void regenerateWave({ force: true, autoplay: false });
      }
    }, 15000);
    return () => {
      window.removeEventListener("online", onOnline);
      window.removeEventListener("vessel:server-reconnected", onServerReconnected);
      window.clearInterval(timer);
    };
  }, [waveOffline, state?.server_offline, regenerateWave]);

  // Сигнатура подключённых провайдеров (чтобы дождаться авторизации / гостевого доступа при старте)
  const connectedProvidersSig = state?.providers
    ? state.providers
        .filter((p) => p.connected)
        .map((p) => p.kind)
        .sort()
        .join(",")
    : "";
  const lastConnectedSigRef = useRef<string>("");

  // 1. Автоматическая предгенерация Моей волны при запуске приложения (без автозапуска воспроизведения)
  useEffect(() => {
    if (!state || !connectedProvidersSig) return;
    if (!waveInitializedRef.current && !waveBuildingRef.current) {
      lastConnectedSigRef.current = connectedProvidersSig;
      const persisted = readPersistedWave(accountKey);
      if (persisted && persisted.tracks.length > 0) {
        waveSessionIdRef.current = persisted.sessionId;
        setWaveTracks(persisted.tracks);
        setWaveOffline(false);
        waveInitializedRef.current = true;
        return;
      }
      void regenerateWave({ force: false, autoplay: false });
      return;
    }
    // Если после старта подтянулся абсолютно новый набор провайдеров (например, при первом запуске)
    // и при этом в волне ещё нет треков — мягко подгружаем
    if (
      lastConnectedSigRef.current &&
      lastConnectedSigRef.current !== connectedProvidersSig &&
      !isWaveActive &&
      waveTracks.length === 0
    ) {
      lastConnectedSigRef.current = connectedProvidersSig;
      if (waveRegenTimerRef.current) window.clearTimeout(waveRegenTimerRef.current);
      waveRegenTimerRef.current = window.setTimeout(() => {
        void regenerateWave({ force: true, autoplay: false });
      }, 600);
    } else {
      lastConnectedSigRef.current = connectedProvidersSig;
    }
  }, [state, accountKey, connectedProvidersSig, isWaveActive, waveTracks.length, regenerateWave]);

  // 2. Перегенерация только по явному изменению платформ в Настройках → Общие → Платформа
  // (лайки и плейлисты НЕ пересобирают волну заново — они учитываются телеметрией в /wave/next)
  useEffect(() => {
    const onProvidersChanged = () => {
      try {
        localStorage.removeItem(WAVE_CACHE_STORAGE_KEY);
      } catch {}
      if (waveRegenTimerRef.current) window.clearTimeout(waveRegenTimerRef.current);
      waveRegenTimerRef.current = window.setTimeout(() => {
        void regenerateWave({ force: true, autoplay: false });
      }, 450);
    };
    window.addEventListener("vessel:providers-changed", onProvidersChanged);
    window.addEventListener("vessel:wave-providers-changed", onProvidersChanged);
    return () => {
      window.removeEventListener("vessel:providers-changed", onProvidersChanged);
      window.removeEventListener("vessel:wave-providers-changed", onProvidersChanged);
    };
  }, [regenerateWave]);

  // При смене аккаунта сбрасываем флаг инициализации и отменяем летящие запросы волны/очереди
  useEffect(() => {
    const onAccountChanged = () => {
      queueGenerationRef.current += 1;
      waveRequestIdRef.current += 1;
      waveInitializedRef.current = false;
      waveSessionIdRef.current = null;
      stationSessionIdRef.current = null;
      lastExpandedIndexRef.current = null;
      lastEndedHandledKeyRef.current = null;
      prevPlayerStatusRef.current = null;
      sessionPlayedKeysRef.current.clear();
      sessionSkipsRef.current.clear();
      sessionLikesRef.current.clear();
      setIsWaveActiveState(false);
      setActiveMixContext(null);
      setSmartShuffle(false);
      setSmartTrackKeys(new Set());
    };
    window.addEventListener("vessel:account-changed", onAccountChanged);
    return () => window.removeEventListener("vessel:account-changed", onAccountChanged);
  }, [setSmartShuffle]);

  // 5. Автосброс флага isWaveActive, если пользователь переключился на трек вне Моей волны
  useEffect(() => {
    if (!isWaveActive || !state?.now_playing || waveTracks.length === 0) return;
    if (Date.now() - waveActivatedAtRef.current < 2500) return;
    const nowKey = trackKey(state.now_playing);
    const inWave = waveTracks.some((t) => trackKey(t) === nowKey);
    if (!inWave) {
      setIsWaveActiveState(false);
    }
  }, [isWaveActive, state?.now_playing, waveTracks]);

  const loadMoreWaveArc = useCallback(async () => {
    if (waveBuildingRef.current || !waveSessionIdRef.current) return;
    waveBuildingRef.current = true;
    try {
      const existingKeys = waveTracks.map(trackKey);
      const resp = await api.nextServerWave({
        sessionId: waveSessionIdRef.current,
        size: 16,
        excludeCanonicalKeys: existingKeys.slice(-80),
      });
      waveSessionIdRef.current = resp.session_id;
      const existingSet = new Set(existingKeys);
      const fresh = dedupe(resp.tracks).filter((t) => !existingSet.has(trackKey(t)));
      if (fresh.length > 0) {
        setWaveTracks((prev) => {
          const merged = dedupe([...prev, ...fresh]);
          writePersistedWave(accountKeyRef.current, resp.session_id, merged);
          return merged;
        });
      }
    } catch {
      // ignore offline
    } finally {
      waveBuildingRef.current = false;
    }
  }, [waveTracks]);

  const startTrackStation = useCallback(
    async (seedTrack: TrackRef) => {
      try {
        showToast(
          lang === "ru" ? `Запуск станции: ${seedTrack.title}…` : `Starting station: ${seedTrack.title}…`,
        );
        const rawProviders = await api
          .getRecommendationProviders()
          .catch(() => api.getWaveProviders().catch(() => "all"));
        const filter = rawProviders && rawProviders.trim().length > 0 ? rawProviders : "all";
        const resp = await api.startTrackStation({
          seedTrack,
          size: 20,
          providers: filter,
        });
        stationSessionIdRef.current = resp.session_id;
        setIsWaveActiveState(false);
        const seedK = trackKey(seedTrack);
        const stationTracks = dedupe(resp.tracks).filter((t) => trackKey(t) !== seedK);
        const queue = [seedTrack, ...stationTracks];
        const playContext = "wave";
        await playTracks(queue, 0, true, { preserveStation: true, context: playContext });
        showToast(
          lang === "ru"
            ? `Станция по треку: ${seedTrack.title}`
            : `Station started: ${seedTrack.title}`,
        );
      } catch (e) {
        showToast(String(e), true);
      }
    },
    [lang, playTracks, showToast],
  );

  const excludeTrackFromTaste = useCallback(
    async (target: TrackRef) => {
      try {
        const res = await api.excludeTrackFromTaste(target);
        const targetKey = trackKey(target);
        const targetSem = semanticTrackKey(target);

        setWaveTracks((prev) => {
          const next = prev.filter(
            (t) => trackKey(t) !== targetKey && semanticTrackKey(t) !== targetSem,
          );
          if (waveSessionIdRef.current) {
            writePersistedWave(accountKeyRef.current, waveSessionIdRef.current, next);
          }
          return next;
        });

        try {
          localStorage.removeItem(WAVE_CACHE_STORAGE_KEY);
          localStorage.removeItem("vessel_home_recs_v1");
          if (res.artist_auto_suppressed) {
            localStorage.removeItem("vessel_home_explore_v1");
          }
        } catch {}

        window.dispatchEvent(
          new CustomEvent("vessel:track-excluded", {
            detail: {
              key: targetKey,
              semanticKey: targetSem,
              artistNorm: res.artist_norm,
              artistAutoSuppressed: res.artist_auto_suppressed,
            },
          }),
        );

        const cur = state?.now_playing;
        if (cur && (trackKey(cur) === targetKey || semanticTrackKey(cur) === targetSem)) {
          void playNextTrack();
        }

        const msg = res.artist_auto_suppressed
          ? lang === "ru"
            ? `Трек и исполнитель исключены из вкуса`
            : `Track and artist excluded from taste`
          : lang === "ru"
            ? `Исключено из вкуса: ${target.title}`
            : `Excluded from taste: ${target.title}`;

        showToast(msg, false, 5000, {
          label: lang === "ru" ? "Отменить" : "Undo",
          onClick: () => {
            void api
              .unexcludeTrackFromTaste(target)
              .then(() => {
                window.dispatchEvent(new CustomEvent("vessel:taste-changed"));
                showToast(lang === "ru" ? "Трек возвращён во вкус" : "Restored to taste");
              })
              .catch(() => {});
          },
        });
      } catch (e) {
        showToast(String(e), true);
      }
    },
    [lang, playNextTrack, showToast, state?.now_playing],
  );

  // Очистка таймера при размонтировании
  useEffect(() => {
    return () => {
      if (waveRegenTimerRef.current) {
        window.clearTimeout(waveRegenTimerRef.current);
      }
    };
  }, []);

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
