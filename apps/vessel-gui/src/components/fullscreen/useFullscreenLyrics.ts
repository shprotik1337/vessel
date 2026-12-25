import { useCallback } from "react";
import type { TrackRef } from "../../api/types";
import { parseCandidateToLyricsData } from "../../lib/lyrics";
import * as api from "../../api/commands";
import { usePlaybackRate } from "../player/usePlaybackRate";
import {
  applyLyricsTypography,
  loadLyricsTypography,
  saveLyricsTypography,
  type LyricsSyncMode,
} from "./lyricsTypography";
import { useSyncedLyrics } from "../lyrics/useSyncedLyrics";
import type { Lang } from "../../i18n";

export interface UseFullscreenLyricsOptions {
  track: TrackRef | null | undefined;
  playerStatus: string | undefined;
  playerPositionMs: number | undefined;
  playerDurationMs: number | undefined;
  progressPositionMs: number | undefined;
  progressDurationMs: number | undefined;
  followTrack: boolean;
  refresh: () => Promise<void>;
  showToast: (msg: string, isError?: boolean) => void;
  lang?: Lang;
  defaultProvider?: string;
  guestLocked?: boolean;
}

export function useFullscreenLyrics({
  track,
  playerStatus,
  playerPositionMs,
  playerDurationMs,
  progressPositionMs,
  progressDurationMs,
  followTrack,
  showToast,
  lang = "ru",
  defaultProvider,
  guestLocked = false,
}: UseFullscreenLyricsOptions) {
  const playbackRate = usePlaybackRate();
  const effectiveDuration = progressDurationMs || playerDurationMs || track?.duration_ms || 0;

  const synced = useSyncedLyrics({
    track,
    playerStatus,
    progressPositionMs: progressPositionMs ?? 0,
    playerPositionMs: playerPositionMs ?? 0,
    durationMs: effectiveDuration,
    playbackRate,
    followTrack,
    scrollTimeoutMs: 4500,
    defaultProvider,
    onAutoProviderLoaded: (chosenLyrics) => {
      if (chosenLyrics) {
        const curTypo = loadLyricsTypography();
        const desiredSync: LyricsSyncMode = chosenLyrics.hasWordSync ? "word" : "line";
        if (curTypo.syncMode !== desiredSync) {
          const updated = { ...curTypo, syncMode: desiredSync };
          saveLyricsTypography(updated);
          applyLyricsTypography(updated);
        }
      }
    },
  });

  const selectProvider = useCallback(
    (providerName: string) => {
      if (providerName === synced.activeProvider) return;
      const found = synced.candidates.find(
        (c) => c.provider === providerName || (providerName === "Vessel" && c.isMeta),
      );
      if (found) {
        synced.setActiveProvider(found.provider);
        const parsed = parseCandidateToLyricsData(found, synced.durSecs);
        synced.setLyricsData(parsed);
        synced.setUserScrolled(false);
      } else {
        showToast?.(
          lang === "ru"
            ? `В базе ${providerName} текст для этого трека не найден`
            : `No lyrics found in ${providerName} for this track`,
        );
      }
    },
    [synced, showToast, lang],
  );

  const nextProvider = useCallback(() => {
    if (synced.candidates.length <= 1) return;
    const curIdx = Math.max(
      0,
      synced.candidates.findIndex((c) => c.provider === synced.activeProvider),
    );
    const nextIdx = (curIdx + 1) % synced.candidates.length;
    selectProvider(synced.candidates[nextIdx].provider);
  }, [synced.candidates, synced.activeProvider, selectProvider]);

  const prevProvider = useCallback(() => {
    if (synced.candidates.length <= 1) return;
    const curIdx = Math.max(
      0,
      synced.candidates.findIndex((c) => c.provider === synced.activeProvider),
    );
    const prevIdx = (curIdx - 1 + synced.candidates.length) % synced.candidates.length;
    selectProvider(synced.candidates[prevIdx].provider);
  }, [synced.candidates, synced.activeProvider, selectProvider]);

  const handleSeekToLyric = useCallback(
    async (timeSecs: number) => {
      if (guestLocked) return;
      try {
        const audioTargetSecs = Math.max(0, timeSecs - synced.trackOffsetMs / 1000);
        const ms = Math.floor(audioTargetSecs * 1000);
        await api.seek(ms);
        synced.markSeeked(ms);
      } catch (err) {
        showToast(String(err), true);
      }
    },
    [guestLocked, synced, showToast],
  );

  const curSeconds = Math.max(
    0,
    ((progressPositionMs || playerPositionMs || 0) + synced.trackOffsetMs) / 1000,
  );

  return {
    lyricsData: synced.lyricsData,
    loadingLyrics: synced.loadingLyrics,
    settledTrackKey: synced.settledTrackKey,
    userScrolled: synced.userScrolled,
    scrolledTop: synced.scrolledTop,
    activeIndex: synced.activeIndex,
    activeLineRef: synced.activeLineRef,
    lyricsContainerRef: synced.lyricsContainerRef,
    scrollToActive: synced.scrollToActive,
    setUserScrolled: synced.setUserScrolled,
    handleUserScrollInteraction: synced.handleUserScrollInteraction,
    handleContainerScroll: synced.handleContainerScroll,
    handleSeekToLyric,
    syncRef: synced.syncRef,
    curSeconds,
    playbackRate,
    trackOffsetMs: synced.trackOffsetMs,
    availableProviders: synced.candidates,
    activeProvider: synced.activeProvider,
    selectProvider,
    nextProvider,
    prevProvider,
  };
}
