import { useCallback, useEffect, useRef, useState } from "react";
import type { TrackRef } from "../../api/types";
import { filterValidArtists } from "../../lib/utils";
import {
  fetchLyricsMulti,
  parseCandidateToLyricsData,
  type LyricsCandidateOption,
  type LyricsData,
} from "../../lib/lyrics";
import {
  LYRICS_SETTINGS_EVENT,
  getLyricsTrackKey,
  loadTrackLyricOffset,
} from "../fullscreen/lyricsTypography";

import { computeLyricLineIndex as computeLineIdx } from "./lyricIndex";

export interface LyricsClockRef {
  pos: number;
  time: number;
  rate: number;
}

export function computeLyricLineIndex(
  lyrics: LyricsData | null,
  posMs: number,
  offsetMs: number,
): number {
  return computeLineIdx(lyrics?.lines, Boolean(lyrics?.synced), posMs, offsetMs);
}

/**
 * Единый хук загрузки, синхронизации, автоскролла и смещения текста для Fullscreen и QueueDrawer.
 * Ноль `setState` в `requestAnimationFrame` по позиции: React перерендеривается только при смене
 * активной строки (`activeIndex`), а плавная заливка слов/строки обновляется через DOM-refs.
 */
export function useSyncedLyrics({
  track,
  playerStatus,
  progressPositionMs,
  playerPositionMs,
  durationMs,
  playbackRate,
  followTrack = true,
  scrollTimeoutMs = 4500,
  preferMetaCandidate = false,
  defaultProvider = "",
  onAutoProviderLoaded,
}: {
  track: TrackRef | null | undefined;
  playerStatus: string | undefined;
  progressPositionMs: number;
  playerPositionMs: number;
  durationMs: number;
  playbackRate: number;
  followTrack?: boolean;
  scrollTimeoutMs?: number;
  preferMetaCandidate?: boolean;
  defaultProvider?: string;
  onAutoProviderLoaded?: (lyrics: LyricsData | null) => void;
}) {
  const [lyricsData, setLyricsData] = useState<LyricsData | null>(null);
  const [candidates, setCandidates] = useState<LyricsCandidateOption[]>([]);
  const [activeProvider, setActiveProvider] = useState<string>("");
  const [loadingLyrics, setLoadingLyrics] = useState(() => Boolean(track));
  const [settledTrackKey, setSettledTrackKey] = useState<string>("");
  const [userScrolled, setUserScrolled] = useState(false);
  const [scrolledTop, setScrolledTop] = useState(false);
  const [activeIndex, setActiveIndex] = useState(-1);
  const [seekEpoch, setSeekEpoch] = useState(0);

  const userScrollTimeoutRef = useRef<number | null>(null);
  const activeLineRef = useRef<HTMLDivElement | null>(null);
  const lyricsContainerRef = useRef<HTMLDivElement | null>(null);
  const loadedTrackKeyRef = useRef<string>("");
  const activeReqRef = useRef<string>("");

  const currentTrackKey = getLyricsTrackKey(track);
  const [trackOffsetMs, setTrackOffsetMs] = useState<number>(() =>
    loadTrackLyricOffset(currentTrackKey),
  );

  useEffect(() => {
    setTrackOffsetMs(loadTrackLyricOffset(currentTrackKey));
  }, [currentTrackKey]);

  useEffect(() => {
    const onSettingsChanged = () => {
      setTrackOffsetMs(loadTrackLyricOffset(currentTrackKey));
    };
    window.addEventListener(LYRICS_SETTINGS_EVENT, onSettingsChanged);
    return () => window.removeEventListener(LYRICS_SETTINGS_EVENT, onSettingsChanged);
  }, [currentTrackKey]);

  const initialPos = progressPositionMs || playerPositionMs || 0;
  const syncRef = useRef<LyricsClockRef>({
    pos: initialPos,
    time: Date.now(),
    rate: playbackRate,
  });
  const curPosMsRef = useRef<number>(initialPos);

  const isPlaying = playerStatus === "playing";
  const durSecs = track?.duration_ms
    ? track.duration_ms / 1000
    : durationMs > 0
      ? durationMs / 1000
      : undefined;

  useEffect(() => {
    const cur = progressPositionMs || playerPositionMs || 0;
    syncRef.current = { pos: cur, time: Date.now(), rate: playbackRate };
    curPosMsRef.current = cur;
    const nextIdx = computeLyricLineIndex(lyricsData, cur, trackOffsetMs);
    setActiveIndex((prev) => (prev === nextIdx ? prev : nextIdx));
  }, [progressPositionMs, playerPositionMs, playerStatus, playbackRate, lyricsData, trackOffsetMs]);

  // Планировщик переключения активной строки по setTimeout вместо 60 FPS setState в rAF.
  useEffect(() => {
    if (!isPlaying || !lyricsData?.synced || lyricsData.lines.length === 0) return;
    let timerId: number | null = null;
    let disposed = false;

    const scheduleNext = () => {
      if (disposed) return;
      const elapsed = (Date.now() - syncRef.current.time) * syncRef.current.rate;
      const posNow = Math.min(durationMs || Infinity, syncRef.current.pos + elapsed);
      curPosMsRef.current = posNow;
      const idx = computeLyricLineIndex(lyricsData, posNow, trackOffsetMs);
      setActiveIndex((prev) => (prev === idx ? prev : idx));

      const nextLine = lyricsData.lines[idx + 1];
      if (!nextLine) return;
      const targetAudioMs = nextLine.time * 1000 - trackOffsetMs;
      const deltaMs = (targetAudioMs - posNow) / Math.max(0.25, syncRef.current.rate);
      const waitMs = Math.max(40, Math.min(2000, Math.ceil(deltaMs) + 12));
      timerId = window.setTimeout(scheduleNext, waitMs);
    };

    scheduleNext();
    return () => {
      disposed = true;
      if (timerId !== null) window.clearTimeout(timerId);
    };
  }, [isPlaying, playbackRate, lyricsData, trackOffsetMs, durationMs, seekEpoch]);

  useEffect(() => {
    if (!track) {
      setLyricsData(null);
      setCandidates([]);
      setActiveProvider("");
      setLoadingLyrics(false);
      setSettledTrackKey("");
      setActiveIndex(-1);
      loadedTrackKeyRef.current = "";
      activeReqRef.current = "";
      return;
    }

    if (loadedTrackKeyRef.current === currentTrackKey) return;

    loadedTrackKeyRef.current = currentTrackKey;
    activeReqRef.current = currentTrackKey;
    setLoadingLyrics(true);
    setLyricsData(null);
    setUserScrolled(false);
    setScrolledTop(false);
    setActiveIndex(-1);

    const validArtists = filterValidArtists(track.artists);
    const primaryArtist = validArtists[0] ?? "";

    fetchLyricsMulti(track.title, primaryArtist, durSecs, track.album_title || undefined)
      .then((res) => {
        if (activeReqRef.current !== currentTrackKey) return;
        setCandidates(res.candidates);
        let chosenProvider = res.activeProvider;
        let chosenLyrics = res.initialLyrics;
        if (res.candidates.length > 0) {
          const explicitProvider =
            defaultProvider && defaultProvider !== "Vessel"
              ? res.candidates.find((c) => c.provider === defaultProvider)
              : undefined;
          const bestMetaWord = res.candidates.find(
            (c) => (c.provider === "Vessel" || c.isMeta) && c.syncLevel === "word_level",
          );
          const anyWord = res.candidates.find((c) => c.syncLevel === "word_level");
          const metaCandidate = res.candidates.find(
            (c) => c.provider === "Vessel" || c.isMeta,
          );
          const candidate =
            explicitProvider ??
            bestMetaWord ??
            (preferMetaCandidate ? metaCandidate ?? anyWord : anyWord ?? metaCandidate) ??
            res.candidates[0];
          if (candidate) {
            chosenProvider = candidate.provider;
            chosenLyrics = parseCandidateToLyricsData(candidate, durSecs);
          }
        }
        setActiveProvider(chosenProvider);
        setLyricsData(chosenLyrics);
        setSettledTrackKey(currentTrackKey);
        setLoadingLyrics(false);
        onAutoProviderLoaded?.(chosenLyrics);
      })
      .catch(() => {
        if (activeReqRef.current !== currentTrackKey) return;
        setLyricsData(null);
        setCandidates([]);
        setActiveProvider("");
        setSettledTrackKey(currentTrackKey);
        setLoadingLyrics(false);
      });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [currentTrackKey, track?.id, track?.title]);

  const scrollToActive = useCallback(() => {
    const container = lyricsContainerRef.current;
    const line = activeLineRef.current;
    if (container && line) {
      const lineRect = line.getBoundingClientRect();
      const containerRect = container.getBoundingClientRect();
      const relativeTop = lineRect.top - containerRect.top + container.scrollTop;
      const targetScroll = relativeTop - container.clientHeight * 0.42 + lineRect.height / 2;
      container.scrollTo({
        top: Math.max(0, targetScroll),
        behavior: "smooth",
      });
    }
  }, []);

  useEffect(() => {
    if (!followTrack || userScrolled || activeIndex < 0) return;
    const raf = requestAnimationFrame(scrollToActive);
    return () => cancelAnimationFrame(raf);
  }, [activeIndex, userScrolled, followTrack, scrollToActive, lyricsData]);

  const handleUserScrollInteraction = useCallback(
    (e?: React.SyntheticEvent) => {
      if (e && "deltaY" in e && Math.abs((e as React.WheelEvent).deltaY) < 2) {
        return;
      }
      setUserScrolled(true);
      if (userScrollTimeoutRef.current !== null) {
        window.clearTimeout(userScrollTimeoutRef.current);
      }
      userScrollTimeoutRef.current = window.setTimeout(() => {
        userScrollTimeoutRef.current = null;
        setUserScrolled(false);
      }, scrollTimeoutMs);
    },
    [scrollTimeoutMs],
  );

  useEffect(() => {
    return () => {
      if (userScrollTimeoutRef.current !== null) {
        window.clearTimeout(userScrollTimeoutRef.current);
        userScrollTimeoutRef.current = null;
      }
    };
  }, []);

  const handleContainerScroll = useCallback((e: React.UIEvent<HTMLDivElement>) => {
    setScrolledTop(e.currentTarget.scrollTop > 8);
  }, []);

  const markSeeked = useCallback(
    (ms: number) => {
      syncRef.current = { pos: ms, time: Date.now(), rate: playbackRate };
      curPosMsRef.current = ms;
      const nextIdx = computeLyricLineIndex(lyricsData, ms, trackOffsetMs);
      setActiveIndex((prev) => (prev === nextIdx ? prev : nextIdx));
      setSeekEpoch((n) => n + 1);
      setUserScrolled(false);
    },
    [lyricsData, playbackRate, trackOffsetMs],
  );

  return {
    lyricsData,
    setLyricsData,
    candidates,
    activeProvider,
    setActiveProvider,
    loadingLyrics,
    settledTrackKey,
    userScrolled,
    setUserScrolled,
    scrolledTop,
    activeIndex,
    activeLineRef,
    lyricsContainerRef,
    syncRef,
    curPosMsRef,
    trackOffsetMs,
    durSecs,
    scrollToActive,
    handleUserScrollInteraction,
    handleContainerScroll,
    markSeeked,
  };
}
