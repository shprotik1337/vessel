import React, { useCallback, useEffect, useRef, useState } from "react";
import { useApp, usePlaybackProgress } from "../store";
import { ThemeSlot } from "../themes/ThemeSlot";
import { useCustomization, resolveEffectiveTrackArt } from "../customization";
import { isFavorite, resolveArtworkUrl } from "../lib/utils";
import { isRoomGuestLocked } from "../lib/roomPermissions";
import type { TrackRef } from "../api/types";
import type { Lang } from "../i18n";
import * as api from "../api/commands";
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

export function FullscreenPlayer() {
  const { fullscreenOpen } = useApp();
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
    }, 450);
    return () => window.clearTimeout(id);
  }, [isClosing]);

  if (!isRendered) return null;

  return (
    <FullscreenPlayerInner
      isClosing={isClosing}
      onCloseAnimationDone={() => {
        setIsRendered(false);
        setIsClosing(false);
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
    state,
    refresh,
    showToast,
    navigateTo,
    lang,
    fullscreenOpen,
    setFullscreenOpen,
    smartShuffle,
    cycleShuffleMode,
    playNextTrack,
    activeRoom,
  } = useApp();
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

  const track = state?.now_playing;
  const player = state?.player;
  const fav = track && state ? isFavorite(state.library, track) : false;
  const myUserId = state?.account_state.kind === "authenticated" ? state.account_state.user_id : null;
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

  const handleToggle = async () => {
    if (guestLocked) return;
    try {
      await api.togglePlayback();
      await refresh();
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handlePrev = async () => {
    if (guestLocked) return;
    try {
      await api.previous();
      await refresh();
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleNext = async () => {
    if (guestLocked) return;
    await playNextTrack();
  };

  const handleRepeat = async () => {
    if (!player || guestLocked) return;
    const next = player.repeat === "off" ? "all" : player.repeat === "all" ? "one" : "off";
    try {
      await api.setRepeat(next);
      await refresh();
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleFav = async () => {
    if (!track) return;
    try {
      await api.toggleFavorite(track);
      await refresh();
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleNavigateArtist = (artist: string, provider?: string) => {
    setFullscreenOpen(false);
    navigateTo("artist", { artist, provider: provider || track?.provider });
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
      signal={<ThemeSlot name="player.signal" playing={playing} position={state?.queue_index ?? null} />}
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
      onCycleShuffle={() => { if (!guestLocked) void cycleShuffleMode(); }}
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
