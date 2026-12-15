import { useEffect, useState } from "react";
import {
  EQ_STORAGE_UPDATED_EVENT,
  PLAYBACK_RATE_EVENT,
  getStoredPlaybackRate,
  isAudioEffectsActive,
  loadStoredEqualizer,
} from "./equalizerData";

export function usePlaybackRate(): number {
  const [rate, setRate] = useState<number>(() => getStoredPlaybackRate());

  useEffect(() => {
    const sync = () => setRate(getStoredPlaybackRate());
    const onRateEvent = (e: Event) => {
      const next = (e as CustomEvent<{ rate?: number }>).detail?.rate;
      if (typeof next === "number" && Number.isFinite(next)) {
        setRate(next);
      } else {
        sync();
      }
    };
    window.addEventListener(PLAYBACK_RATE_EVENT, onRateEvent);
    window.addEventListener("storage", sync);
    return () => {
      window.removeEventListener(PLAYBACK_RATE_EVENT, onRateEvent);
      window.removeEventListener("storage", sync);
    };
  }, []);

  return rate;
}

export function useAudioEffectsActive(): boolean {
  const [active, setActive] = useState<boolean>(() =>
    isAudioEffectsActive(loadStoredEqualizer()),
  );

  useEffect(() => {
    const sync = () => setActive(isAudioEffectsActive(loadStoredEqualizer()));
    window.addEventListener(EQ_STORAGE_UPDATED_EVENT, sync);
    window.addEventListener(PLAYBACK_RATE_EVENT, sync);
    window.addEventListener("storage", sync);
    return () => {
      window.removeEventListener(EQ_STORAGE_UPDATED_EVENT, sync);
      window.removeEventListener(PLAYBACK_RATE_EVENT, sync);
      window.removeEventListener("storage", sync);
    };
  }, []);

  return active;
}
