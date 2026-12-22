import { useCallback, useRef, type Dispatch, type SetStateAction } from "react";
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
  showToast,
  smartShuffle,
  setSmartShuffle,
  smartTrackKeys,
  setSmartTrackKeys,
}: UseShuffleControlsProps) {
  const stateRef = useRef<FullState | null>(state);
  stateRef.current = state;
  const smartShuffleRef = useRef(smartShuffle);
  smartShuffleRef.current = smartShuffle;
  const smartTrackKeysRef = useRef(smartTrackKeys);
  smartTrackKeysRef.current = smartTrackKeys;
  const langRef = useRef(lang);
  langRef.current = lang;

  const toggleShuffle = useCallback(async () => {
    const curState = stateRef.current;
    if (!curState) return;
    const nextVal = !curState.player.shuffle;
    const curLang = langRef.current;
    try {
      await api.setShuffle(nextVal);
      showToast(
        curLang === "ru"
          ? (nextVal ? "Случайный порядок включён" : "Случайный порядок выключен")
          : (nextVal ? "Shuffle on" : "Shuffle off"),
      );
    } catch (e) {
      showToast(String(e), true);
    }
  }, [showToast]);

  const toggleSmartShuffle = useCallback(async () => {
    const curState = stateRef.current;
    if (!curState) return;
    const curLang = langRef.current;
    const curSmartKeys = smartTrackKeysRef.current;
    if (smartShuffleRef.current) {
      // Выключаем умное перемешивание для текущей очереди
      setSmartShuffle(false);
      try {
        const fresh = await api.getState().catch(() => stateRef.current);
        if (fresh && fresh.queue_index !== null) {
          const curIdx = fresh.queue_index;
          const played = fresh.queue.slice(0, curIdx + 1);
          const unplayedClean = fresh.queue.slice(curIdx + 1).filter(
            (t) => t.origin !== "smart_shuffle" && !curSmartKeys.has(trackKey(t)),
          );
          const newQueue = [...played, ...unplayedClean];
          if (newQueue.length !== fresh.queue.length) {
            await api.reorderQueue(newQueue);
          }
        }
        setSmartTrackKeys(new Set());
      } catch (e) {
        showToast(String(e), true);
      }
    } else {
      // Включаем умное перемешивание для текущей очереди
      try {
        if (!curState.player.shuffle) {
          await api.setShuffle(true);
        }
        const fresh = await api.getState().catch(() => stateRef.current);
        const currentQueue = fresh?.queue ?? curState.queue ?? [];
        const currentIndex = fresh?.queue_index ?? curState.queue_index ?? 0;
        if (currentQueue.length === 0) {
          showToast(curLang === "ru" ? "Очередь пуста" : "Queue is empty");
          return;
        }
        showToast(curLang === "ru" ? "Умное перемешивание очереди…" : "Applying Smart Shuffle…", false, 1500);
        const rawProviders = await api.getRecommendationProviders().catch(() => "all");
        const res = await api.applySmartShuffle(currentQueue, currentIndex, rawProviders);
        if (res && res.interleaved_queue.length > 0) {
          setSmartTrackKeys(new Set(res.injected_track_keys));
          setSmartShuffle(true);
        }
      } catch (e) {
        showToast(String(e), true);
      }
    }
  }, [showToast, setSmartShuffle, setSmartTrackKeys]);

  const cycleShuffleMode = useCallback(async () => {
    const curState = stateRef.current;
    if (!curState) return;
    const curLang = langRef.current;
    const curSmart = smartShuffleRef.current;
    const curSmartKeys = smartTrackKeysRef.current;
    const isStandardShuffle = !!curState.player.shuffle && !curSmart;
    const isSmartShuffle = curSmart;

    if (!isStandardShuffle && !isSmartShuffle) {
      // 1. Off -> Standard Shuffle
      setSmartShuffle(false);
      try {
        await api.setShuffle(true);
        showToast(curLang === "ru" ? "Случайный порядок" : "Shuffle on");
      } catch (e) {
        showToast(String(e), true);
      }
    } else if (isStandardShuffle) {
      // 2. Standard Shuffle -> Smart Shuffle (очередь остаётся перемешанной + добавляются рекомендации)
      try {
        if (!curState.player.shuffle) {
          await api.setShuffle(true);
        }
        const fresh = await api.getState().catch(() => stateRef.current);
        const currentQueue = fresh?.queue ?? curState.queue ?? [];
        const currentIndex = fresh?.queue_index ?? curState.queue_index ?? 0;
        if (currentQueue.length === 0) {
          showToast(curLang === "ru" ? "Очередь пуста" : "Queue is empty");
          return;
        }
        showToast(curLang === "ru" ? "Умное перемешивание…" : "Applying Smart Shuffle…", false, 1500);
        const rawProviders = await api.getRecommendationProviders().catch(() => "all");
        const res = await api.applySmartShuffle(currentQueue, currentIndex, rawProviders);
        if (res && res.interleaved_queue.length > 0) {
          setSmartTrackKeys(new Set(res.injected_track_keys));
          setSmartShuffle(true);
        }
      } catch (e) {
        showToast(String(e), true);
      }
    } else {
      // 3. Smart Shuffle -> Off
      setSmartShuffle(false);
      try {
        await api.setShuffle(false);
        const fresh = await api.getState().catch(() => stateRef.current);
        if (fresh && fresh.queue_index !== null) {
          const curIdx = fresh.queue_index;
          const played = fresh.queue.slice(0, curIdx + 1);
          const unplayedClean = fresh.queue.slice(curIdx + 1).filter(
            (t) => t.origin !== "smart_shuffle" && !curSmartKeys.has(trackKey(t)),
          );
          const newQueue = [...played, ...unplayedClean];
          if (newQueue.length !== fresh.queue.length) {
            await api.reorderQueue(newQueue);
          }
        }
        setSmartTrackKeys(new Set());
        showToast(curLang === "ru" ? "Случайный порядок выключен" : "Shuffle off");
      } catch (e) {
        showToast(String(e), true);
      }
    }
  }, [showToast, setSmartShuffle, setSmartTrackKeys]);

  return { toggleShuffle, toggleSmartShuffle, cycleShuffleMode };
}
