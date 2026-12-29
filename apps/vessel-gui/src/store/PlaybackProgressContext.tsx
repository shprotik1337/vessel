import {
  createContext,
  useContext,
  useEffect,
  useState,
  type ReactNode,
} from "react";
import { subscribeTauriEvent } from "../api/events";
import { mayPaintProgress, onMotionWake } from "../lib/ambientMotion";
import { isPageOpening, onPageOpened } from "../lib/pageOpening";

import type { PlaybackProgress } from "./storeTypes";

const INITIAL_PROGRESS: PlaybackProgress = {
  status: "stopped",
  position_ms: 0,
  buffered_ms: 0,
  duration_ms: 0,
};

let latestPlaybackProgress: PlaybackProgress = INITIAL_PROGRESS;

/**
 * Читает актуальный прогресс воспроизведения без подписки React-компонента
 * на 4–5 обновлений в секунду (например, для Hotkeys при seek).
 */
export function getLatestPlaybackProgress(): PlaybackProgress {
  return latestPlaybackProgress;
}

const PlaybackProgressContext = createContext<PlaybackProgress>(INITIAL_PROGRESS);

export function usePlaybackProgress(): PlaybackProgress {
  return useContext(PlaybackProgressContext);
}

export function PlaybackProgressProvider({ children }: { children: ReactNode }) {
  const [progress, setProgress] = useState<PlaybackProgress>(INITIAL_PROGRESS);

  useEffect(() => {
    const unsubProgress = subscribeTauriEvent("progress", (payload) => {
      latestPlaybackProgress = payload;
      // Окно свёрнуто: полосу никто не видит, при возвращении она сразу встанет на место
      if (!isPageOpening() && mayPaintProgress()) setProgress(payload);
    });
    const unsubPlayback = subscribeTauriEvent("state:playback", (slice) => {
      if (slice.player?.status === "stopped" && !slice.now_playing) {
        latestPlaybackProgress = INITIAL_PROGRESS;
        setProgress(INITIAL_PROGRESS);
      }
    });
    const catchUp = () => setProgress(latestPlaybackProgress);
    const offWake = onMotionWake(catchUp);
    const offOpened = onPageOpened(catchUp);
    return () => {
      offWake();
      offOpened();
      unsubProgress();
      unsubPlayback();
    };
  }, []);

  return (
    <PlaybackProgressContext.Provider value={progress}>
      {children}
    </PlaybackProgressContext.Provider>
  );
}
