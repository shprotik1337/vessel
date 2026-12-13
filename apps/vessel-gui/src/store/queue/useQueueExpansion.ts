import { useCallback, useEffect, type Dispatch, type MutableRefObject, type SetStateAction } from "react";
import type { FullState, QueueContext, TrackRef } from "../../api/types";
import type { Lang } from "../../i18n";
import { dedupe, trackKey } from "../../lib/utils";
import * as api from "../../api/commands";
import type { MixContext, ToastAction } from "../storeTypes";
import { semanticTrackKey } from "../storeUtils";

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
  waveSessionIdRef: MutableRefObject<string | null>;
  stationSessionIdRef: MutableRefObject<string | null>;
  waveMoodRef: MutableRefObject<string>;
  waveLanguageRef: MutableRefObject<string>;
  waveStyleRef: MutableRefObject<string | null>;
  waveNoveltyRef: MutableRefObject<"familiar" | "balance" | "fresh">;
  expandingQueueRef: MutableRefObject<boolean>;
  queueGenerationRef: MutableRefObject<number>;
  lastExpandedIndexRef: MutableRefObject<number | null>;
  lastExpandedTimeRef: MutableRefObject<number>;
  sessionPlayedKeysRef: MutableRefObject<Set<string>>;
  sessionSkipsRef: MutableRefObject<Set<string>>;
  sessionLikesRef: MutableRefObject<Set<string>>;
  lastTrackStartTimeRef: MutableRefObject<number>;
  lastTrackKeyRef: MutableRefObject<string | null>;
  lastEndedHandledKeyRef: MutableRefObject<string | null>;
  prevPlayerStatusRef: MutableRefObject<string | null>;
  repeatModeRef: MutableRefObject<string>;
  prevRepeatModeRef: MutableRefObject<string | null>;
}

export function useQueueExpansion({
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
}: UseQueueExpansionProps) {
  useEffect(() => {
    lastExpandedIndexRef.current = null;
    lastEndedHandledKeyRef.current = null;
  }, [activeMixContext, isWaveActive, lastEndedHandledKeyRef, lastExpandedIndexRef]);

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
          2000,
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

  return { expandQueueTracks, playNextTrack };
}
