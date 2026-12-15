import { useCallback } from "react";
import * as api from "../../api/commands";
import type { PlayerState, TrackRef } from "../../api/types";

export interface UsePlaybackControlsOptions {
  track: TrackRef | null | undefined;
  player: PlayerState | null | undefined;
  guestLocked: boolean;
  refresh: () => Promise<void>;
  showToast: (msg: string, isError?: boolean) => void;
  playNextTrack: () => Promise<void>;
  cycleShuffleMode: () => Promise<void>;
}

/**
 * Единые транспортные обработчики воспроизведения (toggle / prev / next / repeat / fav / shuffle)
 * с проверкой `guestLocked` для комнат.
 */
export function usePlaybackControls({
  track,
  player,
  guestLocked,
  refresh,
  showToast,
  playNextTrack,
  cycleShuffleMode,
}: UsePlaybackControlsOptions) {
  const handleToggle = useCallback(async () => {
    if (guestLocked) return;
    try {
      await api.togglePlayback();
      await refresh();
    } catch (err) {
      showToast(String(err), true);
    }
  }, [guestLocked, refresh, showToast]);

  const handlePrev = useCallback(async () => {
    if (guestLocked) return;
    try {
      await api.previous();
      await refresh();
    } catch (err) {
      showToast(String(err), true);
    }
  }, [guestLocked, refresh, showToast]);

  const handleNext = useCallback(async () => {
    if (guestLocked) return;
    await playNextTrack();
  }, [guestLocked, playNextTrack]);

  const handleRepeat = useCallback(async () => {
    if (!player || guestLocked) return;
    const nextMode = player.repeat === "off" ? "all" : player.repeat === "all" ? "one" : "off";
    try {
      await api.setRepeat(nextMode);
      await refresh();
    } catch (err) {
      showToast(String(err), true);
    }
  }, [player, guestLocked, refresh, showToast]);

  const handleFav = useCallback(async () => {
    if (!track) return;
    try {
      await api.toggleFavorite(track);
      await refresh();
    } catch (err) {
      showToast(String(err), true);
    }
  }, [track, refresh, showToast]);

  const handleCycleShuffle = useCallback(() => {
    if (guestLocked) return;
    void cycleShuffleMode();
  }, [guestLocked, cycleShuffleMode]);

  return {
    handleToggle,
    handlePrev,
    handleNext,
    handleRepeat,
    handleFav,
    handleCycleShuffle,
  };
}
