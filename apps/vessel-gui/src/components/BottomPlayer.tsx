import { useEffect, useRef, useState } from "react";

import {
  useLibrary,
  useNavigation,
  usePlaybackState,
  useRoom,
  useSession,
  useToastActions,
} from "../store";
import { useCustomization, useQueueDrawer, resolveEffectiveTrackArt } from "../customization";
import { filterValidArtists, filterValidArtistsWithIds, trackKey } from "../lib/utils";
import { t } from "../i18n";
import { Artwork } from "./Artwork";
import { IconSparkle } from "./Icons";
import { MorphPlayIcon } from "./MorphPlayIcon";
import { EqualizerPopover } from "./player/EqualizerPopover";
import { useAudioEffectsActive } from "./player/usePlaybackRate";
import { BottomPlayerProgressFill, BottomPlayerSeekBar } from "./player/BottomPlayerBars";
import { BottomPlayerVolume } from "./player/BottomPlayerVolume";
import { navigateToTrackRelease } from "./player/resolveTrackRelease";
import {
  HEART_SVG,
  SHUFFLE_SVG,
  REPEAT_SVG,
  EQUALIZER_SVG,
  EXPAND_SVG as FULLSCREEN_SVG,
} from "./player/playerIcons";
import { isRoomGuestLocked } from "../lib/roomPermissions";
import { MiniContextMenu, type MiniContextMenuState } from "./MiniContextMenu";
import { ThemeSlot } from "../themes/ThemeSlot";
import type { TrackRef } from "../api/types";
import * as api from "../api/commands";

const PREV_SVG = (
  <svg width="20" height="20" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
    <rect x="4.5" y="5.5" width="2.4" height="13" rx="1.2" />
    <path d="M17.75 6.1C18.58 5.58 19.65 6.18 19.65 7.15V16.85C19.65 17.82 18.58 18.42 17.75 17.9L9.65 13.05C8.85 12.57 8.85 11.43 9.65 10.95L17.75 6.1Z" />
  </svg>
);

const NEXT_SVG = (
  <svg width="20" height="20" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
    <path d="M6.25 6.1C5.42 5.58 4.35 6.18 4.35 7.15V16.85C4.35 17.82 5.42 18.42 6.25 17.9L14.35 13.05C15.15 12.57 15.15 11.43 14.35 10.95L6.25 6.1Z" />
    <rect x="17.1" y="5.5" width="2.4" height="13" rx="1.2" />
  </svg>
);

export function BottomPlayer() {
  const {
    playbackLoaded,
    player,
    nowPlaying: track,
    queueIndex,
    smartShuffle,
    cycleShuffleMode,
    playNextTrack,
  } = usePlaybackState();
  const { favoriteKeysSet, setExternalPlaylist } = useLibrary();
  const { lang, accountState, refresh } = useSession();
  const { activeRoom } = useRoom();
  const { navigateTo, fullscreenOpen, setFullscreenOpen } = useNavigation();
  const { showToast } = useToastActions();
  const { config } = useCustomization();
  const { isQueueOpen, toggleQueue } = useQueueDrawer();
  const cleanupBarDragRef = useRef<(() => void) | null>(null);
  const [dragPercent, setDragPercent] = useState<number | null>(null);
  const [isEqOpen, setIsEqOpen] = useState(false);
  const eqBtnRef = useRef<HTMLButtonElement>(null);
  const footerRef = useRef<HTMLElement>(null);
  const [ctxMenu, setCtxMenu] = useState<MiniContextMenuState | null>(null);

  useEffect(() => {
    return () => {
      cleanupBarDragRef.current?.();
      cleanupBarDragRef.current = null;
    };
  }, []);

  const isVertical = config.player?.position === "left" || config.player?.position === "right";
  const isProgressFill = config.player?.style === "progress_fill";
  const effectiveHeight = isProgressFill ? 66 : 68;
  const eqActive = useAudioEffectsActive();

  const fav = track ? favoriteKeysSet.has(trackKey(track)) : false;
  const myUserId = accountState?.kind === "authenticated" ? accountState.user_id : null;
  const guestLocked = isRoomGuestLocked(activeRoom, myUserId);
  const durationMs = player?.duration_ms || track?.duration_ms || 0;

  if (!playbackLoaded || !player) return null;

  const onPlayerBarPointerDown = (e: React.PointerEvent<HTMLElement>) => {
    if (!isProgressFill || e.button !== 0 || guestLocked) return;
    const target = e.target as HTMLElement;
    if (
      target.closest(
        "button, a, input, .vol, .vol-bar, .pl-title-link, .pl-artist-link, .pl-art, .heart, .ctrl-btn, .p-play, .pl-actions-row, .mini-ctx-menu, .ov, .playlist-picker-card, .eq-popover, .err-banner",
      )
    ) {
      return;
    }
    e.preventDefault();
    cleanupBarDragRef.current?.();
    const rect = e.currentTarget.getBoundingClientRect();
    const calcRatio = (clientX: number) => Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
    setDragPercent(calcRatio(e.clientX) * 100);

    const move = (ev: PointerEvent) => {
      ev.preventDefault();
      setDragPercent(calcRatio(ev.clientX) * 100);
    };
    const cleanup = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", cancel);
      if (cleanupBarDragRef.current === cleanup) cleanupBarDragRef.current = null;
    };
    const cancel = () => {
      cleanup();
      setDragPercent(null);
    };
    const up = async (ev: PointerEvent) => {
      cleanup();
      const finalRatio = calcRatio(ev.clientX);
      if (durationMs > 0) {
        try {
          await api.seek(Math.round(finalRatio * durationMs));
        } catch (err) {
          showToast(String(err), true);
        }
      }
      setDragPercent(null);
    };
    cleanupBarDragRef.current = cleanup;
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", cancel);
  };

  const handleToggle = async () => {
    if (guestLocked) return;
    try {
      await api.togglePlayback();
    } catch (error) {
      showToast(String(error), true);
    }
  };

  const handleNext = async () => {
    if (guestLocked) return;
    await playNextTrack();
  };

  const handlePrev = async () => {
    if (guestLocked) return;
    try {
      await api.previous();
    } catch (error) {
      showToast(String(error), true);
    }
  };

  const handleFav = async () => {
    if (!track) return;
    try {
      await api.toggleFavorite(track);
    } catch (error) {
      showToast(String(error), true);
    }
  };

  const handleRepeat = async () => {
    if (guestLocked) return;
    const next = player.repeat === "off" ? "all" : player.repeat === "all" ? "one" : "off";
    try {
      await api.setRepeat(next);
    } catch (error) {
      showToast(String(error), true);
    }
  };

  const handleTitleClick = (e: React.MouseEvent) => {
    e.stopPropagation();
    if (!track) return;
    void navigateToTrackRelease(track, setExternalPlaylist, navigateTo);
  };

  const handleTrackContextMenu = (e: React.MouseEvent) => {
    if (!track) return;
    e.preventDefault();
    e.stopPropagation();
    const isTopDock = config.player?.position === "top";
    const footerRect = footerRef.current?.getBoundingClientRect();
    setCtxMenu({
      track,
      index: -1,
      x: e.clientX,
      y: isTopDock
        ? footerRect ? footerRect.bottom + 10 : e.clientY + 10
        : footerRect ? footerRect.top - 10 : e.clientY - 10,
      placement: isTopDock ? "down" : "up",
    });
  };

  const handleCtxPlayNext = async (targetTrack: TrackRef) => {
    setCtxMenu(null);
    try {
      await api.playNext(targetTrack);
      showToast(`${t(lang, "trackrow.playNextToast")} ${targetTrack.title}`);
    } catch (e) {
      showToast(String(e), true);
    }
  };

  const playing = player.status === "playing" || player.status === "buffering";
  const failed = player.status === "error";
  const errText = failed
    ? lang === "ru"
      ? "Не удалось включить, нажмите ▶"
      : "Couldn't play, press ▶"
    : null;

  const shuffleButton = (
    <button
      className={`ctrl-btn smart-shuffle ${smartShuffle ? "active" : player?.shuffle ? "active" : "muted"}`}
      style={smartShuffle ? { color: "var(--smart-shuffle)" } : undefined}
      onClick={() => {
        if (!guestLocked) void cycleShuffleMode();
      }}
      disabled={guestLocked}
      title={
        smartShuffle
          ? lang === "ru"
            ? "Умное перемешивание (включено)"
            : "Smart Shuffle (On)"
          : player?.shuffle
            ? lang === "ru"
              ? "Перемешивание (нажмите для Умного)"
              : "Shuffle (Click for Smart)"
            : t(lang, "bottom.shuffle")
      }
      aria-label="Shuffle"
    >
      {SHUFFLE_SVG}
      {smartShuffle && (
        <span className="smart-sparkle-badge">
          <IconSparkle size={10} />
        </span>
      )}
    </button>
  );

  const repeatButton = (
    <button
      className={`ctrl-btn ${player?.repeat === "off" ? "muted" : "active"}`}
      onClick={handleRepeat}
      disabled={guestLocked}
      title={t(lang, "bottom.repeat")}
      aria-label="Repeat"
    >
      {REPEAT_SVG}
      {player?.repeat === "one" && <span className="rep-one">1</span>}
    </button>
  );

  return (
    <>
      <footer
        ref={footerRef}
        onPointerDown={onPlayerBarPointerDown}
        className={`player ${failed ? "playback-error" : ""} ${
          config.player?.position === "top"
            ? "dock-top"
            : config.player?.position === "left"
              ? "dock-left player-vertical"
              : config.player?.position === "right"
                ? "dock-right player-vertical"
                : "dock-bottom"
        } ${
          config.player?.style === "floating"
            ? "floating-island"
            : isProgressFill
              ? "style-progress-fill floating-island"
              : "full-dock"
        } bg-theme`}
        style={
          isVertical
            ? {
                width: `${config.player?.height ? config.player.height * 2.8 : 240}px`,
                minWidth: `${config.player?.height ? config.player.height * 2.8 : 240}px`,
              }
            : {
                height: `${effectiveHeight}px`,
                minHeight: `${effectiveHeight}px`,
                maxHeight: `${effectiveHeight}px`,
              }
        }
      >
        {isProgressFill && (
          <BottomPlayerProgressFill
            playerStatus={player?.status}
            playerPositionMs={player?.position_ms}
            playerDurationMs={player?.duration_ms}
            trackDurationMs={track?.duration_ms}
            dragPercent={dragPercent}
          />
        )}

        <div className="pl-left">
          {track ? (
            <div
              onClick={() => navigateTo("player")}
              onContextMenu={handleTrackContextMenu}
              style={{ cursor: "pointer", flexShrink: 0 }}
              title={lang === "ru" ? "Открыть плеер" : "Open player"}
            >
              <Artwork
                url={resolveEffectiveTrackArt(
                  track.artwork_url,
                  config.theme?.customTrackArt,
                  config.theme?.customTrackArtMode,
                )}
                alt={track.title}
                className="pl-art"
                seed={track.id.length}
              />
            </div>
          ) : (
            <div className="pl-art" style={{ background: "var(--elev)" }} />
          )}
          <div className="pl-meta" onContextMenu={handleTrackContextMenu}>
            <span
              className="ttl pl-title-link"
              title={track?.title ?? ""}
              onClick={handleTitleClick}
              style={{ cursor: track ? "pointer" : "default" }}
            >
              {track?.title ?? t(lang, "bottom.noTrack")}
            </span>
            {/* Ошибка встаёт на место исполнителя: название и обложка остаются видны */}
            <div className={`pl-sub ${errText ? "is-error" : ""}`} title={errText ?? filterValidArtists(track?.artists).join(", ")} role={errText ? "alert" : undefined}>
              {errText ?? (track &&
                filterValidArtistsWithIds(track).map((entry, i, valid) => (
                  <span key={`${entry.name}-${i}`}>
                    <span
                      className={track.provider !== "local" ? "pl-artist-link" : undefined}
                      onClick={(e) => {
                        if (track.provider === "local") return;
                        e.stopPropagation();
                        navigateTo("artist", {
                          artist: entry.name,
                          provider: track.provider,
                          artistId: entry.id ?? undefined,
                        });
                      }}
                    >
                      {entry.name}
                    </span>
                    {i < valid.length - 1 ? ", " : ""}
                  </span>
                )))}
            </div>
          </div>
          <div className="pl-actions-row">
            <button
              className={`heart ${fav ? "active" : ""}`}
              onClick={handleFav}
              title={t(lang, "bottom.favorite")}
              aria-label="Like"
              disabled={!track}
            >
              {fav ? (
                <svg width="20" height="20" viewBox="0 0 24 24" fill="#ff4060" stroke="#ff4060" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                  <path d="M20.84 4.61a5.5 5.5 0 0 0-7.78 0L12 5.67l-1.06-1.06a5.5 5.5 0 0 0-7.78 7.78l1.06 1.06L12 21.23l7.78-7.78 1.06-1.06a5.5 5.5 0 0 0 0-7.78z" />
                </svg>
              ) : (
                HEART_SVG
              )}
            </button>
          </div>
        </div>

        <div className="pl-center">
          <ThemeSlot name="player.signal" playing={Boolean(track) && playing} position={track ? queueIndex : null} />
          <div className="pl-controls">
            {!isProgressFill && shuffleButton}
            <button className="ctrl-btn skip-btn" onClick={handlePrev} disabled={guestLocked} title={t(lang, "bottom.previous")} aria-label="Previous">
              {PREV_SVG}
            </button>
            <button className="p-play" onClick={handleToggle} disabled={guestLocked} title={t(lang, "bottom.playPause")} type="button" aria-label={playing ? "Pause" : "Play"}>
              <MorphPlayIcon playing={playing} size={20} />
            </button>
            <button className="ctrl-btn skip-btn" onClick={handleNext} disabled={guestLocked} title={t(lang, "bottom.next")} aria-label="Next">
              {NEXT_SVG}
            </button>
            {!isProgressFill && repeatButton}
          </div>
          {!isProgressFill && (
            <BottomPlayerSeekBar
              playerStatus={player?.status}
              playerPositionMs={player?.position_ms}
              playerDurationMs={player?.duration_ms}
              trackDurationMs={track?.duration_ms}
              guestLocked={guestLocked}
              refresh={refresh}
              showToast={showToast}
            />
          )}
        </div>

        <div className="pl-right">
          {isProgressFill && (
            <>
              {shuffleButton}
              {repeatButton}
            </>
          )}
          <BottomPlayerVolume volumePercent={player.volume_percent} lang={lang} showToast={showToast} />
          <button
            ref={eqBtnRef}
            className={`ctrl-btn eq-btn ${eqActive ? "active" : "muted"}`}
            style={eqActive ? { color: "var(--accent)" } : undefined}
            onClick={() => setIsEqOpen((prev) => !prev)}
            title={lang === "ru" ? "Эквалайзер" : "Equalizer"}
            aria-label="Equalizer"
          >
            {EQUALIZER_SVG}
          </button>
          <button
            className={`pl-fullscreen-btn ${fullscreenOpen ? "active" : ""}`}
            onClick={() => setFullscreenOpen(!fullscreenOpen)}
            title={t(lang, "bottom.fullscreen")}
            aria-label="Fullscreen player"
            disabled={!track}
          >
            {FULLSCREEN_SVG}
          </button>
          <button
            className={`ctrl-btn pl-queue-btn ${isQueueOpen ? "active" : ""}`}
            onClick={toggleQueue}
            title={lang === "ru" ? "Очередь воспроизведения" : "Queue"}
            aria-label="Play queue"
          >
            <div style={{ position: "relative", display: "inline-flex", alignItems: "center", justifyContent: "center" }}>
              <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                <line x1="8" y1="6" x2="21" y2="6" />
                <line x1="8" y1="12" x2="21" y2="12" />
                <line x1="8" y1="18" x2="21" y2="18" />
                <line x1="3" y1="6" x2="3.01" y2="6" />
                <line x1="3" y1="12" x2="3.01" y2="12" />
                <line x1="3" y1="18" x2="3.01" y2="18" />
              </svg>
            </div>
          </button>
        </div>
      </footer>

      {isEqOpen && <EqualizerPopover lang={lang} onClose={() => setIsEqOpen(false)} anchorRef={eqBtnRef} />}

      <MiniContextMenu
        menu={ctxMenu}
        onClose={() => setCtxMenu(null)}
        onPlayNext={(t) => void handleCtxPlayNext(t)}
        lang={lang}
      />
    </>
  );
}
