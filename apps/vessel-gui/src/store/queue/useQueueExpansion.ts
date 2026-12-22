import { useCallback, useEffect, useRef, type Dispatch, type MutableRefObject, type SetStateAction } from "react";
import type { FullState, QueueContext, TrackRef } from "../../api/types";
import type { Lang } from "../../i18n";
import { dedupe, trackKey } from "../../lib/utils";
import { STORAGE_KEYS } from "../../lib/storageKeys";
import * as api from "../../api/commands";
import type { MixContext, ToastAction } from "../storeTypes";
import { semanticTrackKey } from "../storeUtils";
import type { QueueRuntimeRefs, WaveRuntimeRefs } from "./queueRefs";

interface UseQueueExpansionProps {
  state: FullState | null;
  lang: Lang;
  refresh: () => Promise<void>;
  showToast: (message: string, error?: boolean, durationMs?: number, action?: ToastAction) => void;
  isWaveActive: boolean;
  activeMixContext: MixContext | null;
  smartShuffle: boolean;
  setWaveTracks: Dispatch<SetStateAction<TrackRef[]>>;
  setWaveOffline: Dispatch<SetStateAction<boolean>>;
  waveRefs: MutableRefObject<WaveRuntimeRefs>;
  queueRefs: MutableRefObject<QueueRuntimeRefs>;
}

export function useQueueExpansion({
  state,
  lang,
  showToast,
  isWaveActive,
  activeMixContext,
  smartShuffle,
  setWaveTracks,
  setWaveOffline,
  waveRefs,
  queueRefs,
}: UseQueueExpansionProps) {
  const stateRef = useRef<FullState | null>(state);
  stateRef.current = state;
  const isWaveActiveRef = useRef(isWaveActive);
  isWaveActiveRef.current = isWaveActive;
  const activeMixContextRef = useRef(activeMixContext);
  activeMixContextRef.current = activeMixContext;
  const smartShuffleRef = useRef(smartShuffle);
  smartShuffleRef.current = smartShuffle;
  const langRef = useRef(lang);
  langRef.current = lang;
  useEffect(() => {
    queueRefs.current.lastExpandedIndex = null;
    queueRefs.current.lastEndedHandledKey = null;
  }, [activeMixContext, isWaveActive, queueRefs]);

  // При включении повтора ("all" / "one") отменяем летящие autoplay-запросы и
  // при необходимости убираем уже предзагруженный непроигранный хвост autoplay-треков.
  useEffect(() => {
    const curState = stateRef.current;
    const curRepeat = curState?.player?.repeat ?? null;
    if (!curRepeat) return;
    const qr = queueRefs.current;
    const prevRepeat = qr.prevRepeatMode;
    qr.prevRepeatMode = curRepeat;
    if (prevRepeat === "off" && curRepeat !== "off") {
      qr.generation += 1;
      qr.lastExpandedIndex = null;
      if (
        !isWaveActive &&
        !activeMixContext &&
        !waveRefs.current.stationSessionId &&
        curState &&
        curState.queue_index !== null
      ) {
        const curIdx = curState.queue_index;
        const curTrack = curState.queue[curIdx];
        if (curTrack && curTrack.origin !== "autoplay") {
          let trimEnd = curState.queue.length;
          while (trimEnd > curIdx + 1 && curState.queue[trimEnd - 1]?.origin === "autoplay") {
            trimEnd -= 1;
          }
          if (trimEnd < curState.queue.length) {
            const trimmed = curState.queue.slice(0, trimEnd);
            void api
              .reorderQueue(trimmed)
              .catch(() => {});
          }
        }
      }
    }
  }, [state?.player?.repeat, isWaveActive, activeMixContext, queueRefs, waveRefs]);

  useEffect(() => {
    if (!state || state.queue_index === null) return;
    const curTrack = state.queue[state.queue_index];
    if (!curTrack) return;
    const curKey = semanticTrackKey(curTrack);
    const qr = queueRefs.current;

    if (qr.lastTrackKey !== curKey) {
      if (qr.lastTrackKey) {
        qr.lastEndedHandledKey = null;
        const timeSpentMs = Date.now() - qr.lastTrackStartTime;
        // Если предыдущий трек играл меньше 15 секунд при не остановленном плеере — это явный skip
        if (timeSpentMs < 15000 && state.player?.status !== "stopped") {
          qr.sessionSkips.add(qr.lastTrackKey);
        } else {
          qr.sessionPlayedKeys.add(qr.lastTrackKey);
        }
      }
      qr.lastTrackKey = curKey;
      qr.lastTrackStartTime = Date.now();
    }
  }, [state?.queue_index, state?.player?.status, queueRefs]);

  const expandQueueTracks = useCallback(
    async (count = 8, force = false): Promise<TrackRef[]> => {
      const qr = queueRefs.current;
      const wr = waveRefs.current;
      if (qr.repeatMode !== "off") return [];
      const startGeneration = qr.generation;
      if (qr.expandingGen === startGeneration) return [];
      if (!force && Date.now() - qr.lastExpandedTime < 3000) return [];
      qr.expandingGen = startGeneration;
      qr.lastExpandedTime = Date.now();
      try {
        const rawProviders = await api
          .getRecommendationProviders()
          .catch(() => api.getWaveProviders().catch(() => "all"));
        if (qr.generation !== startGeneration || qr.repeatMode !== "off") {
          return [];
        }

        const fresh = await api.getState().catch(() => stateRef.current);
        if (
          qr.generation !== startGeneration ||
          (fresh?.player?.repeat ?? qr.repeatMode) !== "off"
        ) {
          return [];
        }

        const currentQueue = fresh?.queue ?? stateRef.current?.queue ?? [];
        const currentIndex = fresh?.queue_index ?? stateRef.current?.queue_index ?? 0;
        const waveActive = isWaveActiveRef.current;

        if (waveActive || wr.stationSessionId) {
          const activeSid = waveActive ? wr.waveSessionId : wr.stationSessionId;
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
              if (qr.generation !== startGeneration || qr.repeatMode !== "off") {
                return [];
              }
              if (waveActive) {
                wr.waveSessionId = resp.session_id;
              } else {
                wr.stationSessionId = resp.session_id;
              }
              more = resp.tracks;
              setWaveOffline(false);
            } else {
              const resp = await api.startServerWave({
                mood: wr.mood,
                language: wr.language,
                styleClusterId: wr.styleClusterId,
                novelty: wr.novelty,
                size: 20,
                providers: rawProviders,
                excludeCanonicalKeys: existingKeys.slice(-80),
              });
              if (qr.generation !== startGeneration || qr.repeatMode !== "off") {
                return [];
              }
              wr.waveSessionId = resp.session_id;
              more = resp.tracks;
              setWaveOffline(false);
            }
          } catch {
            if (waveActive) {
              try {
                const resp = await api.startServerWave({
                  mood: wr.mood,
                  language: wr.language,
                  styleClusterId: wr.styleClusterId,
                  novelty: wr.novelty,
                  size: 20,
                  providers: rawProviders,
                  excludeCanonicalKeys: existingKeys.slice(-80),
                });
                if (qr.generation !== startGeneration || qr.repeatMode !== "off") {
                  return [];
                }
                wr.waveSessionId = resp.session_id;
                more = resp.tracks;
                setWaveOffline(false);
              } catch {
                if (qr.generation !== startGeneration) return [];
                setWaveOffline(true);
                more = [];
              }
            } else if (wr.stationSessionId) {
              // Сессия станции истекла или недоступна — сбрасываем, чтобы не биться в мёртвый ID
              wr.stationSessionId = null;
            }
          }
          if (qr.generation !== startGeneration || qr.repeatMode !== "off") {
            return [];
          }

          const byKey = dedupe(more).filter((t) => !existingSet.has(trackKey(t)));
          const strictNew = byKey.filter((t) => !existingSemantics.has(semanticTrackKey(t)));
          const chunk = (strictNew.length >= Math.min(4, count) ? strictNew : byKey).slice(0, count);
          if (chunk.length > 0) {
            if (waveActive) {
              setWaveTracks((prev) => dedupe([...prev, ...chunk]));
            }
            if (qr.generation !== startGeneration || qr.repeatMode !== "off") {
              return [];
            }
            await api.addToQueueBatch(chunk);
            if (qr.generation !== startGeneration) return [];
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
          session_played_keys: Array.from(qr.sessionPlayedKeys),
          feedback_skips: Array.from(qr.sessionSkips),
          feedback_likes: Array.from(qr.sessionLikes),
        };

        const chunk = await api.getNextAutoplayChunk(context, count, rawProviders).catch((err) => {
          console.warn("Autoplay chunk error:", err);
          return [];
        });
        if (qr.generation !== startGeneration || qr.repeatMode !== "off") {
          return [];
        }

        if (chunk.length > 0) {
          await api.addToQueueBatch(chunk);
          if (qr.generation !== startGeneration) return [];
        }
        return chunk;
      } catch (e) {
        console.warn("expandQueueTracks error:", e);
        return [];
      } finally {
        if (qr.expandingGen === startGeneration) {
          qr.expandingGen = null;
        }
      }
    },
    [queueRefs, waveRefs, setWaveOffline, setWaveTracks],
  );

  const playNextTrack = useCallback(async () => {
    const curState = stateRef.current;
    if (!curState) return;
    const qIndex = curState.queue_index ?? 0;
    const qLen = curState.queue.length;
    const repeatMode = curState.player?.repeat ?? "off";
    const waveActive = isWaveActiveRef.current;
    const mixCtx = activeMixContextRef.current;
    const smart = smartShuffleRef.current;
    const curLang = langRef.current;

    const isAutoSimilarEnabled = localStorage.getItem(STORAGE_KEYS.AUTO_SIMILAR) !== "false";
    const hasActiveStation = Boolean(waveRefs.current.stationSessionId);
    const isInfiniteMode = waveActive || !!mixCtx || hasActiveStation || isAutoSimilarEnabled;

    // При включённом повторе ("all" или "one") НЕ расширяем очередь —
    // отдаём переключение Rust-ядру (повтор очереди с 0 / переход по очереди).
    if (repeatMode === "off" && qIndex >= qLen - 1) {
      if (isInfiniteMode || smart) {
        const startGen = queueRefs.current.generation;
        showToast(
          waveActive
            ? (curLang === "ru" ? "Генерация волны..." : "Generating wave...")
            : mixCtx
              ? (curLang === "ru" ? "Продолжение микса..." : "Continuing mix...")
              : smart
                ? (curLang === "ru" ? "Подбор треков (Smart Shuffle)..." : "Generating Smart Shuffle tracks...")
                : (curLang === "ru" ? "Автопродолжение очереди..." : "Autoplaying next tracks..."),
          false,
          2000,
        );
        const added = await expandQueueTracks(8, true);
        if (queueRefs.current.generation !== startGen) {
          return;
        }
        if (added.length > 0) {
          await api.next();
          return;
        }
      }
    }

    try {
      await api.next();
    } catch (err) {
      showToast(String(err), true);
    }
  }, [expandQueueTracks, showToast, waveRefs]);

  useEffect(() => {
    const qr = queueRefs.current;
    const curStatus = state?.player?.status ?? null;
    const prevStatus = qr.prevPlayerStatus;
    qr.prevPlayerStatus = curStatus;

    if (!state || state.queue.length === 0 || state.queue_index === null) return;
    const repeatMode = state.player?.repeat ?? "off";
    // Повтор ("all" или "one") полностью отключает бесконечное докидывание треков
    if (repeatMode !== "off") return;

    const isAutoSimilarEnabled = localStorage.getItem(STORAGE_KEYS.AUTO_SIMILAR) !== "false";
    const hasActiveStation = Boolean(waveRefs.current.stationSessionId);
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
      qr.expandingGen !== qr.generation &&
      qr.lastExpandedIndex !== state.queue_index
    ) {
      qr.lastExpandedIndex = state.queue_index;
      void expandQueueTracks(isInfiniteStream ? 12 : 8).then((added) => {
        if (!added || added.length === 0) {
          qr.lastExpandedIndex = null;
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
      qr.lastTrackKey &&
      qr.lastEndedHandledKey !== qr.lastTrackKey &&
      qr.expandingGen !== qr.generation
    ) {
      qr.lastEndedHandledKey = qr.lastTrackKey;
      void (async () => {
        try {
          const added = await expandQueueTracks(8, true);
          if (added.length > 0 && qr.repeatMode === "off") {
            await api.next();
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
    queueRefs,
    waveRefs,
  ]);

  return { expandQueueTracks, playNextTrack };
}
