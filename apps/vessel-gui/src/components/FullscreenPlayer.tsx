import React, { useCallback, useEffect, useRef, useState } from "react";
import {
  useLibrary,
  useNavigation,
  usePlaybackProgress,
  usePlaybackState,
  useRoom,
  useSession,
  useToastActions,
} from "../store";
import { ThemeSlot } from "../themes/ThemeSlot";
import {
  useCustomization,
  resolveEffectiveTrackArt,
  type FullscreenLayoutMode,
} from "../customization";
import { resolveArtworkUrl, safeCssUrl, trackKey } from "../lib/utils";
import { isRoomGuestLocked } from "../lib/roomPermissions";
import { usePlaybackControls } from "./player/usePlaybackControls";
import { useEscapeLayer } from "../lib/escapeStack";
import type { TrackRef } from "../api/types";
import { t, type Lang } from "../i18n";
import {
  FullscreenHeader,
  FullscreenControls,
  FullscreenLyrics,
  useFullscreenLyrics,
  KawarpBackground,
} from "./fullscreen";

type FullscreenLyricsStatus = "loading" | "has_lyrics" | "instrumental" | "not_found";

function FullscreenLyricsPane({
  track,
  playerStatus,
  playerPositionMs,
  playerDurationMs,
  followTrack,
  refresh,
  showToast,
  lang,
  guestLocked,
  onWordSyncChange,
  onStatusChange,
}: {
  track: TrackRef;
  playerStatus: string | undefined;
  playerPositionMs: number | undefined;
  playerDurationMs: number | undefined;
  followTrack: boolean;
  refresh: () => Promise<void>;
  showToast: (msg: string, isError?: boolean) => void;
  lang: Lang;
  guestLocked: boolean;
  onWordSyncChange: (hasWordSync: boolean) => void;
  onStatusChange: (status: FullscreenLyricsStatus) => void;
}) {
  const progress = usePlaybackProgress();
  const lyrics = useFullscreenLyrics({
    track,
    playerStatus,
    playerPositionMs,
    playerDurationMs,
    progressPositionMs: progress.position_ms,
    progressDurationMs: progress.duration_ms,
    followTrack,
    refresh,
    showToast,
    lang,
    defaultProvider: "Vessel",
    guestLocked,
  });

  const hasWordSync = Boolean(lyrics.lyricsData?.hasWordSync);
  useEffect(() => {
    onWordSyncChange(hasWordSync);
  }, [hasWordSync, onWordSyncChange]);

  const expectedKey = `${track.provider}:${track.id}`;
  const isSettledForTrack =
    !lyrics.loadingLyrics && lyrics.settledTrackKey === expectedKey;
  const hasActualLyrics = Boolean(
    lyrics.lyricsData &&
      !lyrics.lyricsData.instrumental &&
      ((lyrics.lyricsData.braccatoLyrics && lyrics.lyricsData.braccatoLyrics.length > 0) ||
        (lyrics.lyricsData.lines && lyrics.lyricsData.lines.length > 0) ||
        Boolean(lyrics.lyricsData.plain?.trim())),
  );
  const status: FullscreenLyricsStatus = !isSettledForTrack
    ? "loading"
    : lyrics.lyricsData?.instrumental
      ? "instrumental"
      : hasActualLyrics
        ? "has_lyrics"
        : "not_found";

  useEffect(() => {
    onStatusChange(status);
  }, [status, onStatusChange]);

  return (
    <FullscreenLyrics
      track={track}
      playerStatus={playerStatus}
      lang={lang}
      lyrics={lyrics}
    />
  );
}

export function FullscreenPlayer({ onExited }: { onExited?: () => void } = {}) {
  const { fullscreenOpen } = useNavigation();
  const [isRendered, setIsRendered] = useState(fullscreenOpen);
  const [isClosing, setIsClosing] = useState(false);

  useEffect(() => {
    if (fullscreenOpen) {
      setIsRendered(true);
      setIsClosing(false);
    } else if (isRendered && !isClosing) {
      setIsClosing(true);
    }
  }, [fullscreenOpen, isRendered, isClosing]);

  // Fallback-таймер на случай prefers-reduced-motion / отключённого CSS transition
  useEffect(() => {
    if (!isClosing) return;
    const id = window.setTimeout(() => {
      setIsRendered(false);
      setIsClosing(false);
      onExited?.();
    }, 320);
    return () => window.clearTimeout(id);
  }, [isClosing, onExited]);

  if (!isRendered) return null;

  return (
    <FullscreenPlayerInner
      isClosing={isClosing}
      onCloseAnimationDone={() => {
        setIsRendered(false);
        setIsClosing(false);
        onExited?.();
      }}
    />
  );
}

function FullscreenPlayerInner({
  isClosing,
  onCloseAnimationDone,
}: {
  isClosing: boolean;
  onCloseAnimationDone: () => void;
}) {
  const {
    player,
    nowPlaying: track,
    queueIndex,
    smartShuffle,
    cycleShuffleMode,
    playNextTrack,
  } = usePlaybackState();
  const { favoriteKeysSet } = useLibrary();
  const { lang, accountState, refresh } = useSession();
  const { activeRoom } = useRoom();
  const { navigateTo, fullscreenOpen, setFullscreenOpen } = useNavigation();
  const { showToast } = useToastActions();
  const { config } = useCustomization();
  const [hasWordSync, setHasWordSync] = useState(false);
  const [lyricsStatus, setLyricsStatus] = useState<FullscreenLyricsStatus>("loading");
  const [centeredCache, setCenteredCache] = useState(false);
  const [isEntered, setIsEntered] = useState(false);

  const overlayRef = useRef<HTMLDivElement | null>(null);

  // Double-rAF синхронизация входа: сначала коммит/вёрстка/декод обложки на кадре 0,
  // затем плавный GPU-переход без единого потерянного кадра даже на первом открытии.
  useEffect(() => {
    if (isClosing) {
      setIsEntered(false);
      return;
    }
    let raf2: number | null = null;
    const raf1 = requestAnimationFrame(() => {
      raf2 = requestAnimationFrame(() => {
        setIsEntered(true);
      });
    });
    return () => {
      cancelAnimationFrame(raf1);
      if (raf2 !== null) cancelAnimationFrame(raf2);
    };
  }, [isClosing]);

  const handleTransitionEnd = (e: React.TransitionEvent) => {
    if (e.target === overlayRef.current && e.propertyName === "opacity" && isClosing) {
      onCloseAnimationDone();
    }
  };

  const followTrack = config.player?.fullscreenFollowTrack !== false;
  const lyricsPosition = config.player?.fullscreenLyricsPosition || "right";
  const layoutMode: FullscreenLayoutMode =
    config.player?.fullscreenLayoutMode ?? "cover_and_lyrics";

  const currentTrackKey = track ? `${track.provider}:${track.id}` : "";
  const fav = track ? favoriteKeysSet.has(trackKey(track)) : false;
  const myUserId = accountState?.kind === "authenticated" ? accountState.user_id : null;
  const guestLocked = isRoomGuestLocked(activeRoom, myUserId);
  const playing = player?.status === "playing" || player?.status === "buffering";

  const handleWordSyncChange = useCallback((next: boolean) => {
    setHasWordSync(next);
  }, []);

  const handleLyricsStatusChange = useCallback((next: FullscreenLyricsStatus) => {
    setLyricsStatus(next);
    if (next === "has_lyrics") {
      setCenteredCache(false);
    } else if (next === "not_found" || next === "instrumental") {
      setCenteredCache(true);
    }
  }, []);

  useEffect(() => {
    setLyricsStatus("loading");
  }, [currentTrackKey]);

  // При переключении из cover_only обратно в cover_and_lyrics сразу даём плавно раскрыться в split
  useEffect(() => {
    if (layoutMode === "cover_and_lyrics") {
      setCenteredCache(false);
    }
  }, [layoutMode]);

  // Escape закрывает плеер, если над ним нет слоя выше (очередь, поповер); остальные клавиши слушает src/hotkeys
  useEscapeLayer(fullscreenOpen, () => setFullscreenOpen(false), true);

  const {
    handleToggle,
    handlePrev,
    handleNext,
    handleRepeat,
    handleFav,
    handleCycleShuffle,
  } = usePlaybackControls({
    track,
    player,
    guestLocked,
    refresh,
    showToast,
    playNextTrack,
    cycleShuffleMode,
  });

  const handleNavigateArtist = (artist: string, provider?: string, artistId?: string | null) => {
    const resolvedProvider = provider || track?.provider;
    if (resolvedProvider === "local") return;
    setFullscreenOpen(false);
    navigateTo("artist", {
      artist,
      provider: resolvedProvider,
      artistId: artistId ?? undefined,
    });
  };

  if (!track || !player) return null;

  const effectiveTrackArt = resolveEffectiveTrackArt(
    track?.artwork_url,
    config.theme?.customTrackArt,
    config.theme?.customTrackArtMode,
  );
  const resolvedCoverUrl = resolveArtworkUrl(effectiveTrackArt);

  const isCoverOnly = layoutMode === "cover_only";
  const isLyricsOnly = layoutMode === "lyrics_only";
  const isAutoCentered =
    layoutMode === "cover_and_lyrics" &&
    (lyricsStatus === "not_found" ||
      lyricsStatus === "instrumental" ||
      (lyricsStatus === "loading" && centeredCache));
  const isCenteredCover = isCoverOnly || isAutoCentered;

  const visualState: "centered" | "split" | "lyrics" = isLyricsOnly
    ? "lyrics"
    : isCenteredCover
      ? "centered"
      : "split";

  const statusNotice =
    layoutMode === "cover_and_lyrics" && lyricsStatus === "not_found"
      ? lang === "ru"
        ? "Текст песни не найден"
        : "Lyrics not found"
      : layoutMode === "cover_and_lyrics" && lyricsStatus === "instrumental"
        ? t(lang, "fullscreen.instrumental")
        : null;

  const renderControls = (compact = false) => (
    <FullscreenControls
      signal={<ThemeSlot name="player.signal" playing={playing} position={queueIndex ?? null} />}
      track={track}
      player={player}
      customTrackArt={effectiveTrackArt === track?.artwork_url ? null : effectiveTrackArt}
      fav={fav}
      playing={playing}
      smartShuffle={smartShuffle}
      guestLocked={guestLocked}
      compact={compact}
      lang={lang}
      onToggle={handleToggle}
      onPrev={handlePrev}
      onNext={handleNext}
      onRepeat={handleRepeat}
      onFav={handleFav}
      onCycleShuffle={handleCycleShuffle}
      onNavigateArtist={handleNavigateArtist}
      refresh={refresh}
      showToast={showToast}
    />
  );

  return (
    <div
      ref={overlayRef}
      className={`fs-overlay ${isEntered ? "is-entered" : ""} ${isClosing ? "is-closing" : ""}`}
      onTransitionEnd={handleTransitionEnd}
    >
      {/* Лёгкая уменьшенная CSS-подложка на кадре 0 (в 16x дешевле полного 1080p blur) */}
      {resolvedCoverUrl && (
        <div
          className="fs-cover-fallback"
          style={{ backgroundImage: safeCssUrl(resolvedCoverUrl) }}
          aria-hidden="true"
        />
      )}
      {/* Living fluid animated background — стартует строго ПОСЛЕ завершения 440ms входного перехода */}
      <KawarpBackground coverUrl={resolvedCoverUrl} deferMs={480} paused={isClosing} />
      <div className="fs-backdrop-scrim" />

      {/* Top Header Bar (draggable window strip) */}
      <FullscreenHeader
        onClose={() => setFullscreenOpen(false)}
        lang={lang}
        trackKey={currentTrackKey}
        hasWordSync={hasWordSync}
        statusNotice={statusNotice}
      />

      {/* Unified GPU-morphing stage: zero DOM tear-down or layout reflow between states */}
      <div
        className={`fs-container ${lyricsPosition === "left" ? "lyrics-left" : ""}`}
        data-fs-state={visualState}
      >
        <div className="fs-stage">
          {renderControls(false)}
          {!isCoverOnly ? (
            <FullscreenLyricsPane
              track={track}
              playerStatus={player.status}
              playerPositionMs={player.position_ms}
              playerDurationMs={player.duration_ms}
              followTrack={followTrack}
              refresh={refresh}
              showToast={showToast}
              lang={lang}
              guestLocked={guestLocked}
              onWordSyncChange={handleWordSyncChange}
              onStatusChange={handleLyricsStatusChange}
            />
          ) : (
            <div className="fs-right no-lyrics-blur" aria-hidden="true" />
          )}
          {isLyricsOnly && (
            <div className="fs-compact-dock">
              {renderControls(true)}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
