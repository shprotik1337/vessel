import { useRef, useState } from "react";
import type { TrackRef, PlayerState } from "../../api/types";
import { usePlaybackProgress } from "../../store";
import { formatTime, filterValidArtists } from "../../lib/utils";
import { t, type Lang } from "../../i18n";
import { Artwork } from "../../components/Artwork";
import { PlatformSwitchMenu } from "../../components/PlatformSwitchMenu";
import { IconSparkle } from "../../components/Icons";
import { MorphPlayIcon } from "../../components/MorphPlayIcon";
import { EqualizerPopover } from "../../components/player/EqualizerPopover";
import { loadStoredEqualizer, isAudioEffectsActive } from "../../components/player/equalizerData";
import { usePlaybackRate } from "../../components/player/usePlaybackRate";
import { usePlayerProgress } from "./usePlayerProgress";
import {
  HEART_SVG,
  SHUFFLE_SVG,
  PREV_SVG,
  NEXT_SVG,
  REPEAT_SVG,
  VOLUME_SVG,
  MUTE_SVG,
  EXPAND_SVG,
  EQUALIZER_SVG,
} from "./playerIcons";

interface PlayerNowPlayingSeekBarProps {
  track: TrackRef;
  player: PlayerState | null | undefined;
  guestLocked: boolean;
  refresh: () => Promise<void>;
  showToast: (msg: string, isError?: boolean) => void;
}

function PlayerNowPlayingSeekBar({
  track,
  player,
  guestLocked,
  refresh,
  showToast,
}: PlayerNowPlayingSeekBarProps) {
  usePlaybackRate();
  const progress = usePlaybackProgress();
  const durationMs = progress.duration_ms || track.duration_ms || player?.duration_ms || 0;
  const { dragPercent, shownPercent, shownMs, seekBarRef, onSeekPointerDown } = usePlayerProgress({
    positionMs: progress.position_ms ?? player?.position_ms ?? 0,
    durationMs,
    playerStatus: player?.status,
    refresh,
    showToast,
  });

  return (
    <div style={{ marginBottom: 18 }}>
      <div
        ref={seekBarRef}
        onPointerDown={guestLocked ? undefined : onSeekPointerDown}
        style={{
          width: "100%",
          height: 5,
          background: "rgba(255, 255, 255, 0.15)",
          borderRadius: 3,
          position: "relative",
          cursor: guestLocked ? "default" : "pointer",
          marginBottom: 7,
        }}
      >
        <div
          style={{
            width: `${shownPercent}%`,
            height: "100%",
            background: "#ffffff",
            borderRadius: 3,
            transition: dragPercent == null ? "width 0.1s linear" : "none",
          }}
        />
      </div>
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          fontSize: 12,
          color: "var(--text3, rgba(255,255,255,0.45))",
          fontVariantNumeric: "tabular-nums",
        }}
      >
        <span>{formatTime(shownMs)}</span>
        <span>{formatTime(durationMs)}</span>
      </div>
    </div>
  );
}

function PlayerPlatformSwitchButton({
  track,
  playerPositionMs,
  guestLocked,
}: {
  track: TrackRef;
  playerPositionMs: number | undefined;
  guestLocked: boolean;
}) {
  const progress = usePlaybackProgress();
  const positionMs = progress.position_ms ?? playerPositionMs ?? 0;

  return (
    <div style={guestLocked ? { opacity: 0.4, pointerEvents: "none" } : undefined}>
      <PlatformSwitchMenu track={track} positionMs={positionMs} size={42} />
    </div>
  );
}

interface PlayerNowPlayingCardProps {
  track: TrackRef | null | undefined;
  player: PlayerState | null | undefined;
  playing: boolean;
  fav: boolean;
  muted: boolean;
  smartShuffle: boolean;
  fullscreenOpen: boolean;
  guestLocked?: boolean;
  lang: Lang;
  customTrackArt?: string | null;
  volBarRef: React.RefObject<HTMLDivElement>;
  refresh: () => Promise<void>;
  showToast: (msg: string, isError?: boolean) => void;
  onVolPointerDown: (e: React.PointerEvent<HTMLDivElement>) => void;
  onToggle: () => void;
  onPrev: () => void;
  onNext: () => void;
  onRepeat: () => void;
  onFav: () => void;
  onMute: () => void;
  onCycleShuffle: () => void;
  onToggleFullscreen: () => void;
  onNavigateArtist: (artist: string, provider?: string) => void;
}

export function PlayerNowPlayingCard({
  track,
  player,
  playing,
  fav,
  muted,
  smartShuffle,
  fullscreenOpen,
  guestLocked = false,
  lang,
  customTrackArt,
  volBarRef,
  refresh,
  showToast,
  onVolPointerDown,
  onToggle,
  onPrev,
  onNext,
  onRepeat,
  onFav,
  onMute,
  onCycleShuffle,
  onToggleFullscreen,
  onNavigateArtist,
}: PlayerNowPlayingCardProps) {
  const [isEqOpen, setIsEqOpen] = useState(false);
  const eqBtnRef = useRef<HTMLButtonElement>(null);
  const eqActive = isAudioEffectsActive(loadStoredEqualizer());

  return (
    <div
      className="player-main-card"
      style={{
        background: "transparent",
        backdropFilter: "none",
        WebkitBackdropFilter: "none",
        border: "none",
        borderRadius: 0,
        padding: "16px 8px 32px 8px",
        display: "flex",
        gap: 52,
        alignItems: "center",
        marginBottom: 32,
        boxShadow: "none",
        position: "relative",
      }}
    >
      {/* Left Artwork */}
      <div
        onClick={onToggleFullscreen}
        title={lang === "ru" ? "Открыть полноэкранный плеер" : "Open fullscreen player"}
        style={{
          position: "relative",
          zIndex: 2,
          width: 360,
          height: 360,
          flexShrink: 0,
          borderRadius: 16,
          overflow: "hidden",
          boxShadow: "0 16px 48px rgba(0,0,0,0.65)",
          cursor: "pointer",
          transition: "transform 0.18s ease, box-shadow 0.18s ease",
        }}
        onMouseEnter={(e) => {
          e.currentTarget.style.transform = "scale(1.015)";
          e.currentTarget.style.boxShadow = "0 20px 54px rgba(0,0,0,0.75)";
        }}
        onMouseLeave={(e) => {
          e.currentTarget.style.transform = "scale(1)";
          e.currentTarget.style.boxShadow = "0 16px 48px rgba(0,0,0,0.65)";
        }}
      >
        {track ? (
          <Artwork
            url={customTrackArt || track.artwork_url}
            alt={track.title}
            seed={track.id.length}
            style={{ width: "100%", height: "100%", objectFit: "cover" }}
          />
        ) : (
          <div
            style={{
              width: "100%",
              height: "100%",
              background: "#1a1a1e",
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
              color: "var(--text3)",
              fontSize: 48,
            }}
          >
            ♫
          </div>
        )}
      </div>

      {/* Right Info & Controls */}
      <div
        style={{
          flex: 1,
          minWidth: 0,
          display: "flex",
          flexDirection: "column",
          position: "relative",
          zIndex: 2,
        }}
      >
        {track ? (
          <>
            {/* Title */}
            <div
              style={{
                fontSize: 38,
                fontWeight: 800,
                color: "#ffffff",
                whiteSpace: "nowrap",
                overflow: "hidden",
                textOverflow: "ellipsis",
                marginBottom: 8,
                letterSpacing: "-0.02em",
                lineHeight: 1.15,
              }}
              title={track.title}
            >
              {track.title}
            </div>

            {/* Artists */}
            <div
              style={{
                fontSize: 17.5,
                color: "rgba(255, 255, 255, 0.85)",
                whiteSpace: "nowrap",
                overflow: "hidden",
                textOverflow: "ellipsis",
                marginBottom: 32,
              }}
            >
              {filterValidArtists(track.artists).map((artist, idx, arr) => (
                <span key={`${artist}-${idx}`}>
                  <span
                    style={{ cursor: "pointer" }}
                    onClick={() => onNavigateArtist(artist, track.provider)}
                    onMouseEnter={(e) => (e.currentTarget.style.textDecoration = "underline")}
                    onMouseLeave={(e) => (e.currentTarget.style.textDecoration = "none")}
                  >
                    {artist}
                  </span>
                  {idx < arr.length - 1 ? ", " : ""}
                </span>
              ))}
            </div>

            {/* Progress seekbar */}
            <PlayerNowPlayingSeekBar
              track={track}
              player={player}
              guestLocked={guestLocked}
              refresh={refresh}
              showToast={showToast}
            />

            {/* Playback Controls & Volume Row */}
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
              {/* Center controls */}
              <div style={{ display: "flex", alignItems: "center", gap: 18 }}>
                <button
                  onClick={onCycleShuffle}
                  disabled={guestLocked}
                  style={{
                    background: "none",
                    border: "none",
                    color: smartShuffle
                      ? "#1db954"
                      : player?.shuffle
                      ? "var(--accent, #3b82f6)"
                      : "var(--text3, rgba(255,255,255,0.45))",
                    cursor: guestLocked ? "not-allowed" : "pointer",
                    opacity: guestLocked ? 0.35 : 1,
                    padding: 4,
                    display: "flex",
                    position: "relative",
                  }}
                  title={
                    smartShuffle
                      ? (lang === "ru" ? "Умное перемешивание (включено)" : "Smart Shuffle (On)")
                      : player?.shuffle
                      ? (lang === "ru" ? "Перемешивание (нажмите для Умного)" : "Shuffle (Click for Smart)")
                      : t(lang, "bottom.shuffle")
                  }
                >
                  {SHUFFLE_SVG}
                  {smartShuffle && (
                    <span style={{ position: "absolute", top: -2, right: -2, color: "#1db954", display: "flex" }}>
                      <IconSparkle size={10} />
                    </span>
                  )}
                </button>
                <button
                  type="button"
                  className="np-skip-btn"
                  disabled={guestLocked}
                  style={guestLocked ? { opacity: 0.35, cursor: "not-allowed" } : undefined}
                  onClick={onPrev}
                  title={t(lang, "bottom.previous")}
                  aria-label="Previous"
                >
                  {PREV_SVG}
                </button>
                <button
                  type="button"
                  className="np-play-btn"
                  disabled={guestLocked}
                  style={guestLocked ? { opacity: 0.45, cursor: "not-allowed" } : undefined}
                  onClick={onToggle}
                  title={playing ? "Пауза" : "Воспроизвести"}
                  aria-label={playing ? "Pause" : "Play"}
                >
                  <MorphPlayIcon playing={playing} size={22} />
                </button>
                <button
                  type="button"
                  className="np-skip-btn"
                  disabled={guestLocked}
                  style={guestLocked ? { opacity: 0.35, cursor: "not-allowed" } : undefined}
                  onClick={onNext}
                  title={t(lang, "bottom.next")}
                  aria-label="Next"
                >
                  {NEXT_SVG}
                </button>
                <button
                  onClick={onRepeat}
                  disabled={guestLocked}
                  style={{
                    background: "none",
                    border: "none",
                    color: player?.repeat !== "off" ? "var(--accent, #3b82f6)" : "var(--text3, rgba(255,255,255,0.45))",
                    cursor: guestLocked ? "not-allowed" : "pointer",
                    opacity: guestLocked ? 0.35 : 1,
                    padding: 4,
                    display: "flex",
                    position: "relative",
                  }}
                  title={t(lang, "bottom.repeat")}
                >
                  {REPEAT_SVG}
                  {player?.repeat === "one" && (
                    <span style={{ position: "absolute", top: -3, right: -4, fontSize: 10, fontWeight: 700 }}>1</span>
                  )}
                </button>
              </div>

              {/* Platform Switch, Like, Expand & Volume slider */}
              <div style={{ display: "flex", alignItems: "center", gap: 14 }}>
                {/* Platform Switch Menu (BEFORE Like) */}
                <PlayerPlatformSwitchButton
                  track={track}
                  playerPositionMs={player?.position_ms}
                  guestLocked={guestLocked}
                />

                {/* Like button */}
                <button
                  onClick={onFav}
                  style={{
                    background: "none",
                    border: "none",
                    color: fav ? "#ff4060" : "var(--text3, rgba(255,255,255,0.5))",
                    cursor: "pointer",
                    padding: 4,
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "center",
                    transition: "color 0.15s ease, transform 0.12s ease",
                  }}
                  title={t(lang, "bottom.favorite")}
                  aria-label="Favorite"
                >
                  {fav ? (
                    <svg
                      width="20"
                      height="20"
                      viewBox="0 0 24 24"
                      fill="#ff4060"
                      stroke="#ff4060"
                      strokeWidth="2"
                      strokeLinecap="round"
                      strokeLinejoin="round"
                      style={{ animation: "heartPop 0.35s cubic-bezier(0.175, 0.885, 0.32, 1.275)" }}
                    >
                      <path d="M20.84 4.61a5.5 5.5 0 0 0-7.78 0L12 5.67l-1.06-1.06a5.5 5.5 0 0 0-7.78 7.78l1.06 1.06L12 21.23l7.78-7.78 1.06-1.06a5.5 5.5 0 0 0 0-7.78z" />
                    </svg>
                  ) : (
                    HEART_SVG
                  )}
                </button>

                {/* Expand button (mini player icon) */}
                <button
                  onClick={onToggleFullscreen}
                  style={{
                    background: "none",
                    border: "none",
                    color: fullscreenOpen ? "var(--accent, #3b82f6)" : "var(--text3, rgba(255,255,255,0.5))",
                    cursor: "pointer",
                    padding: 4,
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "center",
                    transition: "color 0.15s ease, transform 0.12s ease",
                  }}
                  title={t(lang, "bottom.fullscreen")}
                  aria-label="Fullscreen player"
                >
                  {EXPAND_SVG}
                </button>

                {/* Equalizer button */}
                <button
                  ref={eqBtnRef}
                  type="button"
                  onClick={() => setIsEqOpen((prev) => !prev)}
                  style={{
                    background: "none",
                    border: "none",
                    color: eqActive || isEqOpen ? "var(--accent, #ffffff)" : "var(--text3, rgba(255,255,255,0.5))",
                    cursor: "pointer",
                    padding: 4,
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "center",
                    transition: "color 0.15s ease, transform 0.12s ease",
                  }}
                  title={lang === "ru" ? "Эквалайзер" : "Equalizer"}
                  aria-label="Equalizer"
                >
                  {EQUALIZER_SVG}
                </button>

                {isEqOpen && (
                  <EqualizerPopover
                    lang={lang}
                    onClose={() => setIsEqOpen(false)}
                    anchorRef={eqBtnRef}
                  />
                )}

                {/* Volume slider */}
                <div style={{ display: "flex", alignItems: "center", gap: 10, width: 130 }}>
                  <button
                    onClick={onMute}
                    style={{ background: "none", border: "none", color: "var(--text3)", cursor: "pointer", padding: 2, display: "flex" }}
                    title={muted ? "Включить звук" : "Выключить звук"}
                  >
                    {muted ? MUTE_SVG : VOLUME_SVG}
                  </button>
                  <div
                    ref={volBarRef}
                    onPointerDown={onVolPointerDown}
                    style={{
                      flex: 1,
                      height: 4,
                      background: "rgba(255,255,255,0.15)",
                      borderRadius: 2,
                      position: "relative",
                      cursor: "pointer",
                    }}
                  >
                    <div
                      style={{
                        width: `${player?.volume_percent || 0}%`,
                        height: "100%",
                        background: "var(--text, #ffffff)",
                        borderRadius: 2,
                      }}
                    />
                  </div>
                </div>
              </div>
            </div>
          </>
        ) : (
          <div style={{ color: "var(--text3)", textAlign: "center", padding: "40px 0", fontSize: 16 }}>
            {lang === "ru" ? "Сейчас ничего не играет" : "Nothing is currently playing"}
          </div>
        )}
      </div>
    </div>
  );
}
