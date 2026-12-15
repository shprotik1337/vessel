import {
  createContext,
  useContext,
  useEffect,
  useState,
  type ReactNode,
} from "react";
import { listen } from "@tauri-apps/api/event";

import type { ProgressPayload } from "../api/types";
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
    let cancelled = false;
    let unlistenFn: (() => void) | null = null;
    void listen<ProgressPayload>("progress", (event) => {
      latestPlaybackProgress = event.payload;
      if (!cancelled) {
        setProgress(event.payload);
      }
    }).then((unlisten) => {
      if (cancelled) {
        unlisten();
      } else {
        unlistenFn = unlisten;
      }
    });

    return () => {
      cancelled = true;
      if (unlistenFn) unlistenFn();
    };
  }, []);

  return (
    <PlaybackProgressContext.Provider value={progress}>
      {children}
    </PlaybackProgressContext.Provider>
  );
}
