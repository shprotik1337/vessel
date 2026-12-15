import React, { useEffect, useRef, useState } from "react";
import { useApp, usePlaybackProgress } from "../store";
import { ThemeSlot } from "../themes/ThemeSlot";
import { useCustomization } from "../customization";
import { isFavorite, resolveArtworkUrl } from "../lib/utils";
import * as api from "../api/commands";
import {
  FullscreenHeader,
  FullscreenControls,
  FullscreenLyrics,
  useFullscreenLyrics,
  KawarpBackground,
} from "./fullscreen";

export type VisualMode = "full" | "balanced";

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
  const progress = usePlaybackProgress();
  const { config } = useCustomization();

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
  const guestLocked = Boolean(activeRoom && myUserId && activeRoom.summary.owner.id !== myUserId);
  const playing = player?.status === "playing" || player?.status === "buffering";
  const durationMs = progress.duration_ms || player?.duration_ms || track?.duration_ms || 0;
  const positionMs = progress.position_ms ?? player?.position_ms ?? 0;

  const lyrics = useFullscreenLyrics({
    track,
    playerStatus: player?.status,
    playerPositionMs: player?.position_ms,
    playerDurationMs: player?.duration_ms,
    progressPositionMs: progress.position_ms,
    progressDurationMs: progress.duration_ms,
    followTrack,
    refresh,
    showToast,
    lang,
    defaultProvider: "Vessel",
  });

  const [visualMode, setVisualMode] = useState<VisualMode>(() => {
    try {
      const saved = localStorage.getItem("vessel_visual_mode") as VisualMode | null;
      if (saved && (saved === "full" || saved === "balanced")) {
        return saved;
      }
      const legacyBlur = localStorage.getItem("vessel_lyrics_blur_enabled");
      if (legacyBlur === "false") return "balanced";
      return "full";
    } catch {
      return "full";
    }
  });

  const handleSetVisualMode = (mode: VisualMode) => {
    setVisualMode(mode);
    try {
      localStorage.setItem("vessel_visual_mode", mode);
      localStorage.setItem("vessel_lyrics_blur_enabled", String(mode === "full"));
    } catch {}
  };

  const blurEnabled = visualMode === "full";

  // Keyboard shortcuts
  useEffect(() => {
    if (!fullscreenOpen) return;
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        setFullscreenOpen(false);
      } else if (e.key === " ") {
        const target = e.target as HTMLElement | null;
        const tag = target?.tagName;
        if (
          tag !== "INPUT" &&
          tag !== "TEXTAREA" &&
          tag !== "SELECT" &&
          tag !== "BUTTON" &&
          !target?.isContentEditable
        ) {
          e.preventDefault();
          if (!guestLocked) void handleToggle();
        }
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [fullscreenOpen, playing, guestLocked]);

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

  const renderControls = () => (
    <FullscreenControls
      signal={<ThemeSlot name="player.signal" playing={playing} position={state?.queue_index ?? null} />}
      track={track}
      player={player}
      customTrackArt={config.theme?.customTrackArt}
      fav={fav}
      playing={playing}
      smartShuffle={smartShuffle}
      guestLocked={guestLocked}
      durationMs={durationMs}
      positionMs={positionMs}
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
    <FullscreenLyrics
      track={track}
      playerStatus={player.status}
      lang={lang}
      lyrics={lyrics}
      blurEnabled={blurEnabled}
    />
  );

  return (
    <div
      ref={overlayRef}
      className={`fs-overlay ${isClosing ? "is-closing" : ""}`}
      onAnimationEnd={handleAnimationEnd}
    >
      {/* Living fluid animated background from album artwork */}
      <KawarpBackground coverUrl={resolveArtworkUrl(config.theme?.customTrackArt || track?.artwork_url)} />
      <div className="fs-backdrop-scrim" />

      {/* Top Header Bar */}
      <FullscreenHeader
        onClose={() => setFullscreenOpen(false)}
        lang={lang}
        trackKey={track ? `${track.provider}:${track.id}` : ""}
        hasWordSync={Boolean(lyrics.lyricsData?.hasWordSync)}
        visualMode={visualMode}
        onSetVisualMode={handleSetVisualMode}
        blurEnabled={blurEnabled}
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
