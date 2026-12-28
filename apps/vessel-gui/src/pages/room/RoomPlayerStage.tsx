import type { RefObject } from "react";
import { t, type Lang } from "../../i18n";
import { Artwork } from "../../components/Artwork";
import { MorphPlayIcon } from "../../components/MorphPlayIcon";
import { IconSparkle } from "../../components/Icons";
import { EqualizerPopover } from "../../components/player/EqualizerPopover";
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
} from "../../components/player/playerIcons";
import { artistLabel, filterValidArtistsWithIds } from "../../lib/utils";
import * as api from "../../api/commands";
import type { PlayerState, RoomPlaybackState, TrackRef } from "../../api/types";
import { RoomPlaybackProgress, RoomPlatformSwitchButton } from "./RoomPlaybackProgress";
import anim from "../RoomTransitions.module.css";

export interface RoomPlayerStageProps {
  roomTrack: TrackRef | null;
  roomPlayback: RoomPlaybackState;
  player: PlayerState | undefined;
  canControl: boolean;
  isPlaying: boolean;
  fav: boolean;
  smartShuffle: boolean;
  fullscreenOpen: boolean;
  eqActive: boolean;
  isEqOpen: boolean;
  eqBtnRef: RefObject<HTMLButtonElement>;
  muted: boolean;
  volBarRef: RefObject<HTMLDivElement>;
  clockOffsetMs: number;
  lang: Lang;
  onSetEqOpen: (updater: (prev: boolean) => boolean) => void;
  onCloseEq: () => void;
  onSetFullscreenOpen: (open: boolean) => void;
  onToggleHost: () => void;
  onHostRepeat: () => Promise<void>;
  onCycleShuffle: () => Promise<void>;
  onPlayNext: () => Promise<void>;
  onMute: () => Promise<void>;
  onVolPointerDown: (e: React.PointerEvent<HTMLDivElement>) => void;
  onNavigateArtist: (artist: string, provider?: string, artistId?: string | null) => void;
  refresh: () => Promise<void>;
  showToast: (msg: string, isError?: boolean) => void;
}

export function RoomPlayerStage({
  roomTrack,
  roomPlayback,
  player,
  canControl,
  isPlaying,
  fav,
  smartShuffle,
  fullscreenOpen,
  eqActive,
  isEqOpen,
  eqBtnRef,
  muted,
  volBarRef,
  clockOffsetMs,
  lang,
  onSetEqOpen,
  onCloseEq,
  onSetFullscreenOpen,
  onToggleHost,
  onHostRepeat,
  onCycleShuffle,
  onPlayNext,
  onMute,
  onVolPointerDown,
  onNavigateArtist,
  refresh,
  showToast,
}: RoomPlayerStageProps) {
  return (
    <section className={`room-fs-player ${anim.roomMainIn}`}>
      {roomTrack ? (
        <div className="room-fs-hero">
          <Artwork
            url={roomTrack.artwork_url}
            alt={roomTrack.title}
            size={220}
            className="room-fs-art"
          />
          <div className="room-fs-meta">
            <div className="room-fs-track-title" title={roomTrack.title}>
              {roomTrack.title}
            </div>
            <button
              type="button"
              className="room-fs-track-artist"
              style={{ marginBottom: 24 }}
              onClick={() => {
                const firstEntry = filterValidArtistsWithIds(roomTrack)[0];
                const mainArtist = firstEntry?.name ?? roomTrack.artists?.[0];
                if (mainArtist) {
                  onNavigateArtist(mainArtist, roomTrack.provider, firstEntry?.id);
                }
              }}
            >
              {artistLabel(roomTrack.artists)}
            </button>

            <RoomPlaybackProgress
              isHost={canControl}
              roomTrack={roomTrack}
              roomPlayback={roomPlayback}
              playerPositionMs={player?.position_ms}
              playerDurationMs={player?.duration_ms}
              clockOffsetMs={clockOffsetMs}
              refresh={refresh}
              showToast={showToast}
            />

            <div
              style={{
                display: "flex",
                alignItems: "center",
                justifyContent: "space-between",
                gap: 16,
                flexWrap: "wrap",
              }}
            >
              <div style={{ display: "flex", alignItems: "center", gap: 18 }}>
                <button
                  type="button"
                  onClick={() => {
                    if (canControl) void onCycleShuffle();
                  }}
                  disabled={!canControl}
                  style={{
                    background: "none",
                    border: "none",
                    color: smartShuffle
                      ? "var(--smart-shuffle)"
                      : player?.shuffle
                        ? "var(--accent)"
                        : "var(--text3)",
                    cursor: canControl ? "pointer" : "not-allowed",
                    opacity: canControl ? 1 : 0.35,
                    padding: 4,
                    display: "flex",
                    position: "relative",
                  }}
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
                    <span
                      style={{
                        position: "absolute",
                        top: -2,
                        right: -2,
                        color: "var(--smart-shuffle)",
                        display: "flex",
                      }}
                    >
                      <IconSparkle size={10} />
                    </span>
                  )}
                </button>
                <button
                  type="button"
                  className="np-skip-btn"
                  disabled={!canControl}
                  style={!canControl ? { opacity: 0.35, cursor: "not-allowed" } : undefined}
                  onClick={() => {
                    if (canControl) {
                      void api.previous().then(refresh).catch((e) => showToast(String(e), true));
                    }
                  }}
                  title={t(lang, "bottom.previous")}
                  aria-label="Previous"
                >
                  {PREV_SVG}
                </button>
                <button
                  type="button"
                  className="np-play-btn"
                  disabled={!canControl}
                  style={!canControl ? { opacity: 0.45, cursor: "not-allowed" } : undefined}
                  onClick={onToggleHost}
                  title={t(lang, "bottom.playPause")}
                  aria-label={isPlaying ? "Pause" : "Play"}
                >
                  <MorphPlayIcon playing={isPlaying} size={22} />
                </button>
                <button
                  type="button"
                  className="np-skip-btn"
                  disabled={!canControl}
                  style={!canControl ? { opacity: 0.35, cursor: "not-allowed" } : undefined}
                  onClick={() => {
                    if (canControl) void onPlayNext();
                  }}
                  title={t(lang, "bottom.next")}
                  aria-label="Next"
                >
                  {NEXT_SVG}
                </button>
                <button
                  type="button"
                  disabled={!canControl}
                  onClick={() => void onHostRepeat()}
                  style={{
                    background: "none",
                    border: "none",
                    color:
                      player?.repeat && player.repeat !== "off"
                        ? "var(--accent)"
                        : "var(--text3)",
                    cursor: canControl ? "pointer" : "not-allowed",
                    opacity: canControl ? 1 : 0.35,
                    padding: 4,
                    display: "flex",
                    position: "relative",
                  }}
                  title={t(lang, "bottom.repeat")}
                  aria-label="Repeat"
                >
                  {REPEAT_SVG}
                  {player?.repeat === "one" && (
                    <span
                      style={{
                        position: "absolute",
                        top: -3,
                        right: -4,
                        fontSize: 10,
                        fontWeight: 700,
                      }}
                    >
                      1
                    </span>
                  )}
                </button>
              </div>

              <div style={{ display: "flex", alignItems: "center", gap: 14 }}>
                <RoomPlatformSwitchButton
                  track={roomTrack}
                  isHost={canControl}
                />

                <button
                  type="button"
                  onClick={() =>
                    void api
                      .toggleFavorite(roomTrack)
                      .then(refresh)
                      .catch((e) => showToast(String(e), true))
                  }
                  style={{
                    background: "none",
                    border: "none",
                    color: fav ? "#ff4060" : "var(--text3)",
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
                      style={{
                        animation: "heartPop 0.35s cubic-bezier(0.175, 0.885, 0.32, 1.275)",
                      }}
                    >
                      <path d="M20.84 4.61a5.5 5.5 0 0 0-7.78 0L12 5.67l-1.06-1.06a5.5 5.5 0 0 0-7.78 7.78l1.06 1.06L12 21.23l7.78-7.78 1.06-1.06a5.5 5.5 0 0 0 0-7.78z" />
                    </svg>
                  ) : (
                    HEART_SVG
                  )}
                </button>

                <button
                  type="button"
                  onClick={() => onSetFullscreenOpen(!fullscreenOpen)}
                  style={{
                    background: "none",
                    border: "none",
                    color: fullscreenOpen ? "var(--accent)" : "var(--text3)",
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

                <button
                  ref={eqBtnRef}
                  type="button"
                  onClick={() => onSetEqOpen((prev) => !prev)}
                  style={{
                    background: "none",
                    border: "none",
                    color: eqActive || isEqOpen ? "var(--accent)" : "var(--text3)",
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
                    onClose={onCloseEq}
                    anchorRef={eqBtnRef}
                  />
                )}

                <div style={{ display: "flex", alignItems: "center", gap: 10, width: 130 }}>
                  <button
                    type="button"
                    onClick={() => void onMute()}
                    style={{
                      background: "none",
                      border: "none",
                      color: "var(--text3)",
                      cursor: "pointer",
                      padding: 2,
                      display: "flex",
                    }}
                    title={
                      muted
                        ? lang === "ru"
                          ? "Включить звук"
                          : "Unmute"
                        : lang === "ru"
                          ? "Выключить звук"
                          : "Mute"
                    }
                  >
                    {muted ? MUTE_SVG : VOLUME_SVG}
                  </button>
                  <div
                    ref={volBarRef}
                    onPointerDown={onVolPointerDown}
                    style={{
                      flex: 1,
                      height: 4,
                      background: "color-mix(in srgb, var(--text) 16%, transparent)",
                      borderRadius: 2,
                      position: "relative",
                      cursor: "pointer",
                    }}
                  >
                    <div
                      style={{
                        width: `${player?.volume_percent || 0}%`,
                        height: "100%",
                        background: "var(--text)",
                        borderRadius: 2,
                      }}
                    />
                  </div>
                </div>
              </div>
            </div>
          </div>
        </div>
      ) : (
        <div className="room-no-track">
          {canControl
            ? lang === "ru"
              ? "Трек пока не выбран. Включите любой трек или альбом ниже — участники услышат его автоматически."
              : "No track playing. Play any track or album below and participants will hear it."
            : lang === "ru"
              ? "Ожидание трека от создателя комнаты…"
              : "Waiting for the host to start playback…"}
        </div>
      )}
    </section>
  );
}
