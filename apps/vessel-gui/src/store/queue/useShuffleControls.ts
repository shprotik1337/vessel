import { useCallback, type Dispatch, type SetStateAction } from "react";
import type { FullState } from "../../api/types";
import type { Lang } from "../../i18n";
import { trackKey } from "../../lib/utils";
import * as api from "../../api/commands";
import type { ToastAction } from "../storeTypes";

interface UseShuffleControlsProps {
  state: FullState | null;
  lang: Lang;
  refresh: () => Promise<void>;
  showToast: (message: string, error?: boolean, durationMs?: number, action?: ToastAction) => void;
  smartShuffle: boolean;
  setSmartShuffle: (val: boolean) => void;
  smartTrackKeys: Set<string>;
  setSmartTrackKeys: Dispatch<SetStateAction<Set<string>>>;
}

export function useShuffleControls({
  state,
  lang,
  refresh,
  showToast,
  smartShuffle,
  setSmartShuffle,
  smartTrackKeys,
  setSmartTrackKeys,
}: UseShuffleControlsProps) {
  const toggleShuffle = useCallback(async () => {
    if (!state) return;
    const nextVal = !state.player.shuffle;
    try {
      await api.setShuffle(nextVal);
      await refresh();
      showToast(
        lang === "ru"
          ? (nextVal ? "Случайный порядок включён" : "Случайный порядок выключен")
          : (nextVal ? "Shuffle on" : "Shuffle off"),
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
            (t) => t.origin !== "smart_shuffle" && !smartTrackKeys.has(trackKey(t)),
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
  }, [state, smartShuffle, smartTrackKeys, lang, refresh, showToast, setSmartShuffle, setSmartTrackKeys]);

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
            (t) => t.origin !== "smart_shuffle" && !smartTrackKeys.has(trackKey(t)),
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
  }, [state, smartShuffle, smartTrackKeys, lang, refresh, showToast, setSmartShuffle, setSmartTrackKeys]);

  return { toggleShuffle, toggleSmartShuffle, cycleShuffleMode };
}
