import type { TrackRef, PlayerState } from "../../api/types";
import { usePlaybackProgress } from "../../store";
import { formatTime, filterValidArtists } from "../../lib/utils";
import { t, type Lang } from "../../i18n";
import { Artwork } from "../Artwork";
import { PlatformSwitchMenu } from "../PlatformSwitchMenu";
import { IconSparkle } from "../Icons";
import {
  HEART_SVG,
  SHUFFLE_SVG,
  PREV_SVG,
  NEXT_SVG,
  REPEAT_SVG,
} from "../player/playerIcons";
import { MorphPlayIcon } from "../MorphPlayIcon";
import { usePlayerVolume } from "../player/usePlayerVolume";
import { usePlayerProgress } from "../player/usePlayerProgress";

const FS_VOLUME_SOLID_SVG = (
  <svg width="22" height="22" viewBox="0 0 24 24" fill="currentColor">
    <path d="M11 5L6 9H2v6h4l5 4V5z" />
    <path d="M15.54 8.46a5 5 0 0 1 0 7.07" fill="none" stroke="currentColor" strokeWidth="2.5" strokeLinecap="round" />
  </svg>
);

const FS_MUTE_SOLID_SVG = (
  <svg width="22" height="22" viewBox="0 0 24 24" fill="currentColor">
    <path d="M11 5L6 9H2v6h4l5 4V5z" />
    <line x1="22" y1="9" x2="16" y2="15" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" />
    <line x1="16" y1="9" x2="22" y2="15" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" />
  </svg>
);

export interface FullscreenControlsProps {
  /** Блок активной темы над названием трека. */
  signal?: React.ReactNode;
  track: TrackRef;
  player: PlayerState;
  customTrackArt?: string | null;
  fav: boolean;
  playing: boolean;
  smartShuffle: boolean;
  guestLocked?: boolean;
  compact?: boolean;
  lang: Lang;
  onToggle: () => void;
  onPrev: () => void;
  onNext: () => void;
  onRepeat: () => void;
  onFav: () => void;
  onCycleShuffle: () => void;
  onNavigateArtist: (artist: string, provider?: string) => void;
  refresh: () => Promise<void>;
  showToast: (msg: string, isError?: boolean) => void;
}

export function FullscreenControls({
  signal,
  track,
  player,
  customTrackArt,
  fav,
  playing,
  smartShuffle,
  guestLocked = false,
  compact = false,
  lang,
  onToggle,
  onPrev,
  onNext,
  onRepeat,
  onFav,
  onCycleShuffle,
  onNavigateArtist,
  refresh,
  showToast,
}: FullscreenControlsProps) {
  const progress = usePlaybackProgress();
  const durationMs = progress.duration_ms || player?.duration_ms || track?.duration_ms || 0;
  const positionMs = progress.position_ms ?? player?.position_ms ?? 0;
  const {
    muted,
    volBarRef,
    onVolPointerDown,
    handleMute,
  } = usePlayerVolume({
    volumePercent: player?.volume_percent ?? 100,
    refresh,
  });

  const {
    shownPercent,
    shownMs,
    seekBarRef,
    onSeekPointerDown,
  } = usePlayerProgress({
    positionMs,
    durationMs,
    playerStatus: player.status,
    refresh,
    showToast,
  });

  if (compact) {
    return (
      <div className="fs-compact-bar">
        <div className="fs-compact-seek-row">
          <span className="fs-compact-time">{formatTime(shownMs)}</span>
          <div
            ref={seekBarRef}
            className="fs-seek-bar fs-compact-seek-bar"
            style={guestLocked ? { cursor: "default" } : undefined}
            onPointerDown={guestLocked ? undefined : onSeekPointerDown}
          >
            <div className="fill" style={{ width: `${shownPercent}%` }} />
            <div className="knob" style={{ left: `${shownPercent}%` }} />
          </div>
          <span className="fs-compact-time">{formatTime(durationMs)}</span>
        </div>

        <div className="fs-compact-main-row">
          <div className="fs-compact-track">
            <div className="fs-compact-art-wrap">
              <Artwork
                url={customTrackArt || track.artwork_url}
                alt={track.title}
                className="fs-art"
                seed={track.id.length}
              />
            </div>
            <div className="fs-compact-meta">
              <div className="fs-compact-title" title={track.title}>
                {track.title}
              </div>
              <div className="fs-compact-artists">
                {filterValidArtists(track.artists).map((artist, idx, arr) => (
                  <span key={`${artist}-${idx}`}>
                    <span
                      className="fs-artist-link"
                      onClick={() => onNavigateArtist(artist, track.provider)}
                    >
                      {artist}
                    </span>
                    {idx < arr.length - 1 ? ", " : ""}
                  </span>
                ))}
              </div>
            </div>
          </div>

          <div className="fs-controls fs-compact-controls">
            <button
              className={`fs-ctrl-btn smart-shuffle ${smartShuffle ? "active" : player.shuffle ? "active" : "muted"}`}
              style={{
                ...(smartShuffle ? { color: "#1db954" } : {}),
                ...(guestLocked ? { opacity: 0.35, cursor: "not-allowed" } : {}),
              }}
              onClick={onCycleShuffle}
              disabled={guestLocked}
              title={t(lang, "bottom.shuffle")}
              aria-label="Shuffle"
            >
              {SHUFFLE_SVG}
              {smartShuffle && <span className="fs-smart-sparkle"><IconSparkle size={12} /></span>}
            </button>
            <button
              className="fs-ctrl-btn skip-btn"
              style={guestLocked ? { opacity: 0.35, cursor: "not-allowed" } : undefined}
              onClick={onPrev}
              disabled={guestLocked}
              title={t(lang, "bottom.previous")}
              aria-label="Previous"
            >
              {PREV_SVG}
            </button>
            <button
              className="fs-play-btn fs-compact-play-btn"
              style={guestLocked ? { opacity: 0.45, cursor: "not-allowed" } : undefined}
              onClick={onToggle}
              disabled={guestLocked}
              title={t(lang, "bottom.playPause")}
              aria-label={playing ? "Pause" : "Play"}
            >
              <MorphPlayIcon playing={playing} size={30} />
            </button>
            <button
              className="fs-ctrl-btn skip-btn"
              style={guestLocked ? { opacity: 0.35, cursor: "not-allowed" } : undefined}
              onClick={onNext}
              disabled={guestLocked}
              title={t(lang, "bottom.next")}
              aria-label="Next"
            >
              {NEXT_SVG}
            </button>
            <button
              className={`fs-ctrl-btn ${player.repeat === "off" ? "muted" : "active"}`}
              style={guestLocked ? { opacity: 0.35, cursor: "not-allowed" } : undefined}
              onClick={onRepeat}
              disabled={guestLocked}
              title={t(lang, "bottom.repeat")}
              aria-label="Repeat"
            >
              {REPEAT_SVG}
              {player.repeat === "one" && <span className="fs-rep-one">1</span>}
            </button>
          </div>

          <div className="fs-compact-right">
            <div className="fs-track-source" style={guestLocked ? { opacity: 0.4, pointerEvents: "none" } : undefined}>
              <PlatformSwitchMenu
                track={track}
                positionMs={shownMs}
                size={26}
                iconSize={14}
                direction="up"
                variant="pill"
              />
            </div>
            <button
              className={`fs-heart-btn ${fav ? "active" : ""}`}
              onClick={onFav}
              title={t(lang, "bottom.favorite")}
              aria-label="Favorite"
            >
              {fav ? (
                <svg width="20" height="20" viewBox="0 0 24 24" fill="#ff4060" stroke="#ff4060" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                  <path d="M20.84 4.61a5.5 5.5 0 0 0-7.78 0L12 5.67l-1.06-1.06a5.5 5.5 0 0 0-7.78 7.78l1.06 1.06L12 21.23l7.78-7.78 1.06-1.06a5.5 5.5 0 0 0 0-7.78z" />
                </svg>
              ) : (
                HEART_SVG
              )}
            </button>
            <div className="fs-vol-wrap fs-compact-vol">
              <button
                className="fs-vol-btn"
                onClick={handleMute}
                title={muted ? "Включить звук" : "Выключить звук"}
                aria-label={muted ? "Unmute" : "Mute"}
              >
                {muted ? FS_MUTE_SOLID_SVG : FS_VOLUME_SOLID_SVG}
              </button>
              <div
                ref={volBarRef}
                className="fs-vol-bar fs-compact-vol-bar"
                onPointerDown={onVolPointerDown}
              >
                <div className="fill" style={{ width: `${player.volume_percent}%` }} />
              </div>
            </div>
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="fs-left">
      <div className="fs-artwork-wrap">
        <Artwork
          url={customTrackArt || track.artwork_url}
          alt={track.title}
          className="fs-art"
          seed={track.id.length}
        />
      </div>

      <div className="fs-track-info">
        {signal}
        <div className="fs-track-title-row">
          <div className="fs-track-title" title={track.title}>
            {track.title}
          </div>
          <div className="fs-track-actions">
            <button
              className={`fs-heart-btn ${fav ? "active" : ""}`}
              onClick={onFav}
              title={t(lang, "bottom.favorite")}
              aria-label="Favorite"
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
        <div className="fs-track-sub-row">
          <div className="fs-track-artists">
            {filterValidArtists(track.artists).map((artist, idx, arr) => (
              <span key={`${artist}-${idx}`}>
                <span
                  className="fs-artist-link"
                  onClick={() => onNavigateArtist(artist, track.provider)}
                >
                  {artist}
                </span>
                {idx < arr.length - 1 ? ", " : ""}
              </span>
            ))}
          </div>
          {/* Источник трека — пилюля «логотип + имя + шеврон», открывается вниз, не закрывая обложку */}
          <div className="fs-track-source" style={guestLocked ? { opacity: 0.4, pointerEvents: "none" } : undefined}>
            <PlatformSwitchMenu
              track={track}
              positionMs={shownMs}
              size={26}
              iconSize={14}
              direction="down"
              variant="pill"
            />
          </div>
        </div>
      </div>

      {/* Progress Seek Bar */}
      <div className="fs-progress-wrap">
        <div
          ref={seekBarRef}
          className="fs-seek-bar"
          style={guestLocked ? { cursor: "default" } : undefined}
          onPointerDown={guestLocked ? undefined : onSeekPointerDown}
        >
          <div className="fill" style={{ width: `${shownPercent}%` }} />
          <div className="knob" style={{ left: `${shownPercent}%` }} />
        </div>
        <div className="fs-time-row">
          <span>{formatTime(shownMs)}</span>
          <span>{formatTime(durationMs)}</span>
        </div>
      </div>

      {/* Playback Controls */}
      <div className="fs-controls">
        <button
          className={`fs-ctrl-btn smart-shuffle ${smartShuffle ? "active" : player.shuffle ? "active" : "muted"}`}
          style={{
            ...(smartShuffle ? { color: "#1db954" } : {}),
            ...(guestLocked ? { opacity: 0.35, cursor: "not-allowed" } : {}),
          }}
          onClick={onCycleShuffle}
          disabled={guestLocked}
          title={
            smartShuffle
              ? (lang === "ru" ? "Умное перемешивание (включено)" : "Smart Shuffle (On)")
              : player.shuffle
              ? (lang === "ru" ? "Перемешивание (нажмите для Умного)" : "Shuffle (Click for Smart)")
              : t(lang, "bottom.shuffle")
          }
          aria-label="Shuffle"
        >
          {SHUFFLE_SVG}
          {smartShuffle && <span className="fs-smart-sparkle"><IconSparkle size={12} /></span>}
        </button>
        <button
          className="fs-ctrl-btn skip-btn"
          style={guestLocked ? { opacity: 0.35, cursor: "not-allowed" } : undefined}
          onClick={onPrev}
          disabled={guestLocked}
          title={t(lang, "bottom.previous")}
          aria-label="Previous"
        >
          {PREV_SVG}
        </button>
        <button
          className="fs-play-btn"
          style={guestLocked ? { opacity: 0.45, cursor: "not-allowed" } : undefined}
          onClick={onToggle}
          disabled={guestLocked}
          title={t(lang, "bottom.playPause")}
          aria-label={playing ? "Pause" : "Play"}
        >
          <MorphPlayIcon playing={playing} size={42} />
        </button>
        <button
          className="fs-ctrl-btn skip-btn"
          style={guestLocked ? { opacity: 0.35, cursor: "not-allowed" } : undefined}
          onClick={onNext}
          disabled={guestLocked}
          title={t(lang, "bottom.next")}
          aria-label="Next"
        >
          {NEXT_SVG}
        </button>
        <button
          className={`fs-ctrl-btn ${player.repeat === "off" ? "muted" : "active"}`}
          style={guestLocked ? { opacity: 0.35, cursor: "not-allowed" } : undefined}
          onClick={onRepeat}
          disabled={guestLocked}
          title={t(lang, "bottom.repeat")}
          aria-label="Repeat"
        >
          {REPEAT_SVG}
          {player.repeat === "one" && <span className="fs-rep-one">1</span>}
        </button>
      </div>

      {/* Bottom Bar: Pure Volume Slider (Centered & Symmetrical) */}
      <div className="fs-bottom-bar">
        <div className="fs-vol-wrap">
          <button
            className="fs-vol-btn"
            onClick={handleMute}
            title={muted ? "Включить звук" : "Выключить звук"}
            aria-label={muted ? "Unmute" : "Mute"}
          >
            {muted ? FS_MUTE_SOLID_SVG : FS_VOLUME_SOLID_SVG}
          </button>
          <div
            ref={volBarRef}
            className="fs-vol-bar"
            onPointerDown={onVolPointerDown}
          >
            <div className="fill" style={{ width: `${player.volume_percent}%` }} />
            <div className="knob" style={{ left: `${player.volume_percent}%` }} />
          </div>
        </div>
      </div>
    </div>
  );
}
