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
import { useCustomization, resolveEffectiveTrackArt } from "../customization";
import { resolveArtworkUrl, trackKey } from "../lib/utils";
import { isRoomGuestLocked } from "../lib/roomPermissions";
import { usePlaybackControls } from "./player/usePlaybackControls";
import type { TrackRef } from "../api/types";
import type { Lang } from "../i18n";
import {
  FullscreenHeader,
  FullscreenControls,
  FullscreenLyrics,
  useFullscreenLyrics,
  KawarpBackground,
} from "./fullscreen";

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

  // Fallback-таймер на случай prefers-reduced-motion / отключённой CSS-анимации
  useEffect(() => {
    if (!isClosing) return;
    const id = window.setTimeout(() => {
      setIsRendered(false);
      setIsClosing(false);
      onExited?.();
    }, 450);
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

  const overlayRef = useRef<HTMLDivElement | null>(null);

  const handleAnimationEnd = (e: React.AnimationEvent) => {
    if (e.target === overlayRef.current && isClosing) {
      onCloseAnimationDone();
    }
  };

  const followTrack = config.player?.fullscreenFollowTrack !== false;
  const lyricsPosition = config.player?.fullscreenLyricsPosition || "right";

  const fav = track ? favoriteKeysSet.has(trackKey(track)) : false;
  const myUserId = accountState?.kind === "authenticated" ? accountState.user_id : null;
  const guestLocked = isRoomGuestLocked(activeRoom, myUserId);
  const playing = player?.status === "playing" || player?.status === "buffering";

  const handleWordSyncChange = useCallback((next: boolean) => {
    setHasWordSync(next);
  }, []);

  // Escape закрывает плеер; остальные клавиши, пробел тоже, слушает src/hotkeys
  useEffect(() => {
    if (!fullscreenOpen) return;
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        setFullscreenOpen(false);
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [fullscreenOpen]);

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

  const handleNavigateArtist = (artist: string, provider?: string) => {
    const resolvedProvider = provider || track?.provider;
    if (resolvedProvider === "local") return;
    setFullscreenOpen(false);
    navigateTo("artist", { artist, provider: resolvedProvider });
  };

  if (!track || !player) return null;

  const effectiveTrackArt = resolveEffectiveTrackArt(
    track?.artwork_url,
    config.theme?.customTrackArt,
    config.theme?.customTrackArtMode,
  );
  const resolvedCoverUrl = resolveArtworkUrl(effectiveTrackArt);

  const renderControls = () => (
    <FullscreenControls
      signal={<ThemeSlot name="player.signal" playing={playing} position={queueIndex ?? null} />}
      track={track}
      player={player}
      customTrackArt={effectiveTrackArt === track?.artwork_url ? null : effectiveTrackArt}
      fav={fav}
      playing={playing}
      smartShuffle={smartShuffle}
      guestLocked={guestLocked}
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

  const renderLyrics = () => (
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
    />
  );

  return (
    <div
      ref={overlayRef}
      className={`fs-overlay ${isClosing ? "is-closing" : ""}`}
      onAnimationEnd={handleAnimationEnd}
    >
      {/* Living fluid animated background from album artwork */}
      <KawarpBackground coverUrl={resolvedCoverUrl} />
      <div className="fs-backdrop-scrim" />

      {/* Top Header Bar */}
      <FullscreenHeader
        onClose={() => setFullscreenOpen(false)}
        lang={lang}
        trackKey={track ? `${track.provider}:${track.id}` : ""}
        hasWordSync={hasWordSync}
      />

      {/* Main Content Layout (Split View: Controls + Lyrics) */}
      <div className={`fs-container ${lyricsPosition === "left" ? "lyrics-left" : ""}`}>
        <div className="fs-split-view">
          {lyricsPosition === "left" && renderLyrics()}
          {renderControls()}
          {lyricsPosition === "right" && renderLyrics()}
        </div>
      </div>
    </div>
  );
}
