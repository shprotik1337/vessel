import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useApp, usePlaybackProgress } from "../store";
import { useCustomization } from "../customization";
import { t } from "../i18n";
import { Artwork } from "../components/Artwork";
import { MorphPlayIcon } from "../components/MorphPlayIcon";
import { PlatformSwitchMenu } from "../components/PlatformSwitchMenu";
import { IconSparkle } from "../components/Icons";
import { ThemeSlot } from "../themes/ThemeSlot";
import { EqualizerPopover } from "../components/player/EqualizerPopover";
import { loadStoredEqualizer, isAudioEffectsActive } from "../components/player/equalizerData";
import { usePlaybackRate } from "../components/player/usePlaybackRate";
import { KawarpBackground } from "../components/fullscreen";
import { UserAvatar } from "./Community";
import {
  useQueueReorder,
  PlayerQueueCard,
  PlayerContextMenu,
  type ContextMenuState,
} from "./player";
import { usePlayerVolume } from "./player/usePlayerVolume";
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
} from "./player/playerIcons";
import { artistLabel, formatTime, isFavorite, resolveArtworkUrl, trackKey } from "../lib/utils";
import * as api from "../api/commands";
import type { RoomMemberInfo, RoomPlaybackState, RoomTrackSuggestion, TrackRef } from "../api/types";

interface MemberContextMenu {
  member: RoomMemberInfo;
  x: number;
  y: number;
}

function RoomPlaybackProgress({
  isHost,
  roomTrack,
  roomPlayback,
  playerPositionMs,
  playerDurationMs,
  clockOffsetMs,
  refresh,
  showToast,
}: {
  isHost: boolean;
  roomTrack: TrackRef;
  roomPlayback: RoomPlaybackState | null | undefined;
  playerPositionMs: number | undefined;
  playerDurationMs: number | undefined;
  clockOffsetMs: number;
  refresh: () => Promise<void>;
  showToast: (msg: string, isError?: boolean) => void;
}) {
  const progress = usePlaybackProgress();
  const [nowTick, setNowTick] = useState(() => Date.now());
  const [dragPercent, setDragPercent] = useState<number | null>(null);
  const seekBarRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (isHost || !roomPlayback?.is_playing) return;
    const id = window.setInterval(() => setNowTick(Date.now()), 300);
    return () => window.clearInterval(id);
  }, [isHost, roomPlayback?.is_playing]);

  const durationMs = isHost
    ? progress.duration_ms || roomTrack.duration_ms || playerDurationMs || 0
    : roomTrack.duration_ms || progress.duration_ms || 0;

  const displayedPosMs = useMemo(() => {
    if (isHost) {
      return progress.position_ms ?? playerPositionMs ?? 0;
    }
    if (!roomPlayback) return 0;
    let raw = roomPlayback.anchor_pos_ms;
    if (roomPlayback.is_playing) {
      const serverNow = nowTick + clockOffsetMs;
      raw = roomPlayback.anchor_pos_ms + Math.max(0, serverNow - roomPlayback.anchor_server_ts_ms);
    }
    return durationMs > 0 ? Math.min(durationMs, raw) : raw;
  }, [isHost, progress.position_ms, playerPositionMs, roomPlayback, nowTick, clockOffsetMs, durationMs]);

  const progressPct =
    durationMs > 0 ? Math.min(100, Math.max(0, (displayedPosMs / durationMs) * 100)) : 0;
  const shownPercent = dragPercent ?? progressPct;
  const shownMs =
    dragPercent != null && durationMs > 0 ? (dragPercent / 100) * durationMs : displayedPosMs;

  const seekFromEvent = async (clientX: number, commit: boolean) => {
    if (!isHost || !seekBarRef.current) return;
    const rect = seekBarRef.current.getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
    const pct = ratio * 100;
    if (!commit) {
      setDragPercent(pct);
      return;
    }
    if (durationMs <= 0) {
      setDragPercent(null);
      return;
    }
    try {
      await api.seek(Math.round(ratio * durationMs));
      await refresh();
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setDragPercent(null);
    }
  };

  const handleHostSeekPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!isHost) return;
    e.preventDefault();
    void seekFromEvent(e.clientX, false);
    const onMove = (ev: PointerEvent) => {
      ev.preventDefault();
      void seekFromEvent(ev.clientX, false);
    };
    const onUp = (ev: PointerEvent) => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      void seekFromEvent(ev.clientX, true);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
  };

  return (
    <div style={{ marginBottom: 18 }}>
      <div
        ref={seekBarRef}
        onPointerDown={isHost ? handleHostSeekPointerDown : undefined}
        className={`room-progress-bar${isHost ? " seekable" : ""}`}
        style={{
          width: "100%",
          height: 5,
          borderRadius: 3,
          position: "relative",
          cursor: isHost ? "pointer" : "default",
          marginBottom: 7,
        }}
      >
        <div
          className="room-progress-fill"
          style={{
            width: `${shownPercent}%`,
            height: "100%",
            background: "var(--text)",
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
          color: "var(--text3)",
          fontVariantNumeric: "tabular-nums",
        }}
      >
        <span>{formatTime(shownMs)}</span>
        <span>{formatTime(durationMs)}</span>
      </div>
    </div>
  );
}

function RoomPlatformSwitchButton({
  track,
  isHost,
  playerPositionMs,
  anchorPosMs,
}: {
  track: TrackRef;
  isHost: boolean;
  playerPositionMs: number | undefined;
  anchorPosMs: number | undefined;
}) {
  const progress = usePlaybackProgress();
  const positionMs = isHost
    ? progress.position_ms ?? playerPositionMs ?? 0
    : anchorPosMs ?? 0;

  return (
    <div style={!isHost ? { opacity: 0.4, pointerEvents: "none" } : undefined}>
      <PlatformSwitchMenu track={track} positionMs={positionMs} size={42} />
    </div>
  );
}

export function Room() {
  const {
    state,
    lang,
    navigateTo,
    showToast,
    refresh,
    activeRoom,
    setActiveRoom,
    playNextTrack,
    fullscreenOpen,
    setFullscreenOpen,
    smartShuffle,
    cycleShuffleMode,
  } = useApp();
  const { config } = useCustomization();

  const myUserId =
    state?.account_state.kind === "authenticated" ? state.account_state.user_id : null;

  const [suggestQuery, setSuggestQuery] = useState("");
  const [suggestResults, setSuggestResults] = useState<TrackRef[]>([]);
  const [searchingSuggest, setSearchingSuggest] = useState(false);

  const [clockOffsetMs, setClockOffsetMs] = useState(0);
  const [contextMenu, setContextMenu] = useState<MemberContextMenu | null>(null);
  const [queueMenu, setQueueMenu] = useState<ContextMenuState | null>(null);
  const [busyMemberAction, setBusyMemberAction] = useState(false);
  const [isEqOpen, setIsEqOpen] = useState(false);

  const ctxMenuRef = useRef<HTMLDivElement | null>(null);
  const eqBtnRef = useRef<HTMLButtonElement | null>(null);

  usePlaybackRate();
  const eqActive = isAudioEffectsActive(loadStoredEqualizer());

  const {
    muted,
    volBarRef,
    onVolPointerDown,
    handleMute,
  } = usePlayerVolume({
    volumePercent: state?.player.volume_percent ?? 100,
    refresh,
  });

  useEffect(() => {
    void api
      .communityRoomCurrent()
      .then((res) => {
        if (res.room) setActiveRoom(res.room);
        setClockOffsetMs(res.clock_offset_ms || 0);
      })
      .catch(() => {});
  }, [setActiveRoom]);

  useEffect(() => {
    if (!contextMenu) return;
    const close = (e: MouseEvent) => {
      if (ctxMenuRef.current && !ctxMenuRef.current.contains(e.target as Node)) {
        setContextMenu(null);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setContextMenu(null);
    };
    window.addEventListener("mousedown", close);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("mousedown", close);
      window.removeEventListener("keydown", onKey);
    };
  }, [contextMenu]);

  useEffect(() => {
    const q = suggestQuery.trim();
    if (!q) {
      setSuggestResults([]);
      return;
    }
    const timer = window.setTimeout(() => {
      setSearchingSuggest(true);
      void api
        .search(q, "all")
        .then((res) =>
          setSuggestResults((res.tracks || []).filter((t) => t.provider !== "local").slice(0, 12)),
        )
        .catch(() => {})
        .finally(() => setSearchingSuggest(false));
    }, 320);
    return () => window.clearTimeout(timer);
  }, [suggestQuery]);

  const room = activeRoom;
  const isHost = Boolean(room && myUserId && room.summary.owner.id === myUserId);

  const roomQueue = isHost ? state?.queue || [] : room?.playback.queue || [];
  const roomQueueIndex = isHost ? state?.queue_index ?? -1 : room?.playback.queue_index ?? -1;

  const {
    dragIndex,
    dropOverIndex,
    handleQueuePointerDown,
    handleQueuePointerMove,
    handleQueuePointerUp,
  } = useQueueReorder({
    queue: state?.queue || [],
    refresh,
    showToast,
  });

  const roomTrack = isHost
    ? (state?.now_playing?.provider !== "local" ? state?.now_playing : room?.playback.track) ?? null
    : room?.playback.track ?? null;

  const isPlaying = isHost
    ? state?.player.status === "playing" || state?.player.status === "buffering"
    : Boolean(room?.playback.is_playing);

  if (!room) {
    return (
      <div className="view room-page-empty">
        <p>
          {lang === "ru"
            ? "Вы сейчас не находитесь в комнате"
            : "You are not currently in a room"}
        </p>
        <button
          type="button"
          className="comm-primary-btn"
          onClick={() => navigateTo("community")}
        >
          {lang === "ru" ? "Вернуться в Сообщество" : "Back to Community"}
        </button>
      </div>
    );
  }

  const fav = roomTrack && state ? isFavorite(state.library, roomTrack) : false;
  const ambientCover = resolveArtworkUrl(roomTrack?.artwork_url);

  const handleCopyCode = async () => {
    try {
      await navigator.clipboard.writeText(room.summary.code);
      showToast(
        lang === "ru"
          ? `Код скопирован: ${room.summary.code}`
          : `Code copied: ${room.summary.code}`,
      );
    } catch {
      showToast(room.summary.code);
    }
  };

  const handleLeaveOrClose = async () => {
    try {
      if (isHost) {
        await api.communityRoomClose(room.summary.id);
        showToast(lang === "ru" ? "Комната закрыта" : "Room closed");
      } else {
        await api.communityRoomLeave(room.summary.id);
        showToast(lang === "ru" ? "Вы вышли из комнаты" : "Left room");
      }
      setActiveRoom(null);
      navigateTo("community");
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleSuggestTrack = async (track: TrackRef) => {
    try {
      await api.communityRoomSuggest(room.summary.id, track);
      showToast(
        lang === "ru"
          ? `Трек «${track.title}» предложен создателю`
          : `Suggested "${track.title}" to host`,
      );
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleDecideSuggestion = async (
    suggestion: RoomTrackSuggestion,
    approve: boolean,
    playImmediately = false,
  ) => {
    try {
      await api.communityRoomDecideSuggestion({
        roomId: room.summary.id,
        suggestionId: suggestion.id,
        approve,
        playImmediately,
      });
      await refresh();
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleHostRepeat = async () => {
    if (!isHost || !state?.player) return;
    const next =
      state.player.repeat === "off"
        ? "all"
        : state.player.repeat === "all"
          ? "one"
          : "off";
    try {
      await api.setRepeat(next);
      await refresh();
    } catch (err) {
      showToast(String(err), true);
    }
  };

  // Queue handlers (for Host's PlayerQueueCard + PlayerContextMenu)
  const handleClearQueue = async () => {
    try {
      await api.clearQueue();
      await refresh();
      showToast(lang === "ru" ? "Очередь очищена" : "Queue cleared");
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handlePlayFromQueue = (index: number) => {
    if (!isHost || roomQueue.length === 0) return;
    void api.playQueueIndex(index).then(refresh).catch((e) => showToast(String(e), true));
  };

  const handleToggleHost = () => {
    if (!isHost) return;
    void api.togglePlayback().then(refresh).catch((e) => showToast(String(e), true));
  };

  const handleQueueContextMenu = (e: React.MouseEvent, targetTrack: TrackRef, index: number) => {
    if (!isHost) return;
    e.preventDefault();
    e.stopPropagation();
    const x = Math.min(e.clientX, window.innerWidth - 220);
    const y = Math.min(e.clientY, window.innerHeight - 260);
    setQueueMenu({ track: targetTrack, index, x: Math.max(10, x), y: Math.max(10, y) });
  };

  const handleQueuePlayNext = async (targetTrack: TrackRef) => {
    setQueueMenu(null);
    try {
      await api.playNext(targetTrack);
      await refresh();
      showToast(`${lang === "ru" ? "Будет играть следующим:" : "Play next:"} ${targetTrack.title}`);
    } catch (e) {
      showToast(String(e), true);
    }
  };

  const handleQueueToggleFav = async (targetTrack: TrackRef) => {
    setQueueMenu(null);
    try {
      await api.toggleFavorite(targetTrack);
      await refresh();
    } catch (e) {
      showToast(String(e), true);
    }
  };

  const handleQueueCacheTrack = async (targetTrack: TrackRef) => {
    setQueueMenu(null);
    try {
      showToast(lang === "ru" ? "Сохранение в кэш…" : "Saving to cache…");
      await api.downloadTrackToCache(targetTrack);
      showToast(lang === "ru" ? "Сохранено в кэш" : "Saved to cache");
    } catch (e) {
      showToast(String(e), true);
    }
  };

  const handleQueueRemoveTrack = async (index: number) => {
    setQueueMenu(null);
    try {
      await api.removeFromQueue(index);
      await refresh();
    } catch (e) {
      showToast(String(e), true);
    }
  };

  const handleKickMember = async (member: RoomMemberInfo) => {
    if (busyMemberAction) return;
    setBusyMemberAction(true);
    try {
      const resp = await api.communityRoomKick(room.summary.id, member.user.id);
      setActiveRoom(resp.room);
      setContextMenu(null);
      showToast(
        lang === "ru"
          ? `${member.user.display_name || member.user.username} исключён из комнаты`
          : `Removed ${member.user.display_name || member.user.username}`,
      );
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setBusyMemberAction(false);
    }
  };

  const handleTransferRoom = async (member: RoomMemberInfo) => {
    if (busyMemberAction) return;
    setBusyMemberAction(true);
    try {
      const resp = await api.communityRoomTransfer(room.summary.id, member.user.id);
      setActiveRoom(resp.room);
      setContextMenu(null);
      showToast(
        lang === "ru"
          ? `Права создателя переданы ${member.user.display_name || member.user.username}`
          : `Transferred host to ${member.user.display_name || member.user.username}`,
      );
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setBusyMemberAction(false);
    }
  };

  const openMemberContextMenu = (e: React.MouseEvent, member: RoomMemberInfo) => {
    e.preventDefault();
    e.stopPropagation();
    const menuWidth = 220;
    const menuHeight = isHost && member.user.id !== myUserId ? 150 : 60;
    const x = Math.min(window.innerWidth - menuWidth - 12, Math.max(12, e.clientX));
    const y = Math.min(window.innerHeight - menuHeight - 12, Math.max(12, e.clientY));
    setContextMenu({ member, x, y });
  };

  const pendingSuggestions = (room.suggestions || []).filter((s) => s.status === "pending");

  const renderSuggestionActions = (s: RoomTrackSuggestion) => {
    if (s.status === "approved") {
      return (
        <span className="room-sugg-status approved">
          {lang === "ru" ? "Одобрен" : "Approved"}
        </span>
      );
    }
    if (s.status === "rejected") {
      return (
        <span className="room-sugg-status rejected">
          {lang === "ru" ? "Отклонён" : "Rejected"}
        </span>
      );
    }
    if (!isHost) {
      return (
        <span className="room-sugg-status pending">
          {lang === "ru" ? "Ожидает" : "Pending"}
        </span>
      );
    }
    return (
      <div className="room-sugg-actions">
        <button
          type="button"
          className="comm-mini-btn accept"
          onClick={() => void handleDecideSuggestion(s, true, false)}
          title={lang === "ru" ? "Добавить следующим в очередь" : "Play next"}
        >
          {lang === "ru" ? "Одобрить" : "Approve"}
        </button>
        <button
          type="button"
          className="comm-mini-btn"
          onClick={() => void handleDecideSuggestion(s, true, true)}
          title={lang === "ru" ? "Включить прямо сейчас" : "Play now"}
        >
          {lang === "ru" ? "Сейчас" : "Play now"}
        </button>
        <button
          type="button"
          className="comm-mini-btn decline"
          onClick={() => void handleDecideSuggestion(s, false, false)}
        >
          ✕
        </button>
      </div>
    );
  };

  return (
    <div className="view room-fs-page">
      {/* Живой полноэкранный фон как в FullscreenPlayer */}
      <div className="room-fs-backdrop" aria-hidden="true">
        <KawarpBackground coverUrl={ambientCover} />
        <div className="room-fs-scrim" />
      </div>

      {/* Верхняя шапка комнаты без обводок */}
      <header className="room-fs-topbar">
        <div className="room-fs-top-left">
          <button
            type="button"
            className="room-fs-pill-btn"
            onClick={() => navigateTo("community")}
          >
            {lang === "ru" ? "← Назад" : "← Back"}
          </button>
          <div className="room-fs-heading">
            <h1 className="room-fs-title">{room.summary.title}</h1>
            <div className="room-fs-badges">
              <span className="comm-room-tag">
                {room.summary.is_private
                  ? lang === "ru"
                    ? "Закрытая"
                    : "Private"
                  : lang === "ru"
                    ? "Публичная"
                    : "Public"}
              </span>
              {isHost && (
                <span className="comm-room-tag host">
                  {lang === "ru" ? "Вы создатель" : "Host"}
                </span>
              )}
              {!isHost && (
                <span className="room-sync-pill">
                  <span className={`room-sync-dot${isPlaying ? " live" : ""}`} />
                  {lang === "ru" ? "Синхронизация с ведущим" : "Synced with host"}
                </span>
              )}
            </div>
          </div>
        </div>

        <div className="room-fs-top-right">
          <button
            type="button"
            className="room-fs-pill-btn code"
            onClick={() => void handleCopyCode()}
            title={lang === "ru" ? "Скопировать код для входа" : "Copy invite code"}
          >
            <span>
              {lang === "ru" ? "Код:" : "Code:"} {room.summary.code}
            </span>
            <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
              <rect x="9" y="9" width="13" height="13" rx="2" ry="2" />
              <path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1" />
            </svg>
          </button>
          <button
            type="button"
            className="room-fs-pill-btn danger"
            onClick={() => void handleLeaveOrClose()}
          >
            {isHost
              ? lang === "ru"
                ? "Закрыть комнату"
                : "Close room"
              : lang === "ru"
                ? "Выйти"
                : "Leave"}
          </button>
        </div>
      </header>

      {/* Основная сетка в стиле FullscreenPlayer: слева Плеер + Очередь ниже, справа Участники */}
      <div className="room-fs-split">
        <div className="room-fs-main">
          {/* Блок текущего трека */}
          <section className="room-fs-player">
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
                      const mainArtist = roomTrack.artists?.[0];
                      if (mainArtist) {
                        navigateTo("artist", {
                          artist: mainArtist,
                          provider: roomTrack.provider,
                        });
                      }
                    }}
                  >
                    {artistLabel(roomTrack.artists)}
                  </button>

                  {/* Полоса прогресса как в большом плеере (интерактивна только у создателя) */}
                  <RoomPlaybackProgress
                    isHost={isHost}
                    roomTrack={roomTrack}
                    roomPlayback={room.playback}
                    playerPositionMs={state?.player.position_ms}
                    playerDurationMs={state?.player.duration_ms}
                    clockOffsetMs={clockOffsetMs}
                    refresh={refresh}
                    showToast={showToast}
                  />

                  {/* Панель управления как в большом плеере: слева транспорт (заблокирован для гостя), справа утилиты */}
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
                          if (isHost) void cycleShuffleMode();
                        }}
                        disabled={!isHost}
                        style={{
                          background: "none",
                          border: "none",
                          color: smartShuffle
                            ? "#1db954"
                            : state?.player?.shuffle
                              ? "var(--accent)"
                              : "var(--text3)",
                          cursor: isHost ? "pointer" : "not-allowed",
                          opacity: isHost ? 1 : 0.35,
                          padding: 4,
                          display: "flex",
                          position: "relative",
                        }}
                        title={
                          smartShuffle
                            ? lang === "ru"
                              ? "Умное перемешивание (включено)"
                              : "Smart Shuffle (On)"
                            : state?.player?.shuffle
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
                              color: "#1db954",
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
                        disabled={!isHost}
                        style={!isHost ? { opacity: 0.35, cursor: "not-allowed" } : undefined}
                        onClick={() => {
                          if (isHost) {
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
                        disabled={!isHost}
                        style={!isHost ? { opacity: 0.45, cursor: "not-allowed" } : undefined}
                        onClick={handleToggleHost}
                        title={isPlaying ? t(lang, "bottom.playPause") : t(lang, "bottom.playPause")}
                        aria-label={isPlaying ? "Pause" : "Play"}
                      >
                        <MorphPlayIcon playing={isPlaying} size={22} />
                      </button>
                      <button
                        type="button"
                        className="np-skip-btn"
                        disabled={!isHost}
                        style={!isHost ? { opacity: 0.35, cursor: "not-allowed" } : undefined}
                        onClick={() => {
                          if (isHost) void playNextTrack();
                        }}
                        title={t(lang, "bottom.next")}
                        aria-label="Next"
                      >
                        {NEXT_SVG}
                      </button>
                      <button
                        type="button"
                        disabled={!isHost}
                        onClick={() => void handleHostRepeat()}
                        style={{
                          background: "none",
                          border: "none",
                          color:
                            state?.player?.repeat && state.player.repeat !== "off"
                              ? "var(--accent)"
                              : "var(--text3)",
                          cursor: isHost ? "pointer" : "not-allowed",
                          opacity: isHost ? 1 : 0.35,
                          padding: 4,
                          display: "flex",
                          position: "relative",
                        }}
                        title={t(lang, "bottom.repeat")}
                        aria-label="Repeat"
                      >
                        {REPEAT_SVG}
                        {state?.player?.repeat === "one" && (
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
                        isHost={isHost}
                        playerPositionMs={state?.player.position_ms}
                        anchorPosMs={room.playback.anchor_pos_ms}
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
                        onClick={() => setFullscreenOpen(!fullscreenOpen)}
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
                        onClick={() => setIsEqOpen((prev) => !prev)}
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
                          onClose={() => setIsEqOpen(false)}
                          anchorRef={eqBtnRef}
                        />
                      )}

                      <div style={{ display: "flex", alignItems: "center", gap: 10, width: 130 }}>
                        <button
                          type="button"
                          onClick={() => void handleMute()}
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
                              width: `${state?.player?.volume_percent || 0}%`,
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
                {isHost
                  ? lang === "ru"
                    ? "Трек пока не выбран. Включите любой трек, альбом или «Мою волну» — участники услышат его автоматически."
                    : "No track playing. Play any track, album or My Wave and participants will hear it."
                  : lang === "ru"
                    ? "Ожидание трека от создателя комнаты…"
                    : "Waiting for the host to start playback…"}
              </div>
            )}
          </section>

          {/* Очередь воспроизведения (PlayerQueueCard как в полном плеере) + предложения треков */}
          <div className="room-fs-below">
            {isHost ? (
              <>
                {pendingSuggestions.length > 0 && (
                  <section className="room-fs-block">
                    <h3 className="room-fs-subhead">
                      {lang === "ru"
                        ? `Предложенные треки (${pendingSuggestions.length})`
                        : `Suggested tracks (${pendingSuggestions.length})`}
                    </h3>
                    <div className="room-sugg-list">
                      {room.suggestions.map((s) => (
                        <div key={s.id} className="room-sugg-row">
                          <Artwork url={s.track.artwork_url} alt={s.track.title} size={42} className="room-sugg-art" />
                          <div className="room-sugg-meta">
                            <div className="room-sugg-title">{s.track.title}</div>
                            <div className="room-sugg-artist">
                              {artistLabel(s.track.artists)} · {lang === "ru" ? "от" : "by"}{" "}
                              {s.suggested_by.display_name || s.suggested_by.username}
                            </div>
                          </div>
                          {renderSuggestionActions(s)}
                        </div>
                      ))}
                    </div>
                  </section>
                )}

                <PlayerQueueCard
                  queue={roomQueue}
                  currentIndex={roomQueueIndex}
                  playing={isPlaying}
                  dragIndex={dragIndex}
                  dropOverIndex={dropOverIndex}
                  trackRowActiveStyle={config.theme?.trackRowActiveStyle}
                  lang={lang}
                  onClearQueue={handleClearQueue}
                  onPlayTrack={handlePlayFromQueue}
                  onTogglePlayCurrent={handleToggleHost}
                  onPointerDownRow={handleQueuePointerDown}
                  onPointerMoveContainer={handleQueuePointerMove}
                  onPointerUpContainer={handleQueuePointerUp}
                  onContextMenuRow={handleQueueContextMenu}
                />

                {pendingSuggestions.length === 0 && room.suggestions.length > 0 && (
                  <section className="room-fs-block">
                    <div className="room-fs-subhead muted">
                      {lang === "ru" ? "История предложений" : "Suggestion history"}
                    </div>
                    <div className="room-sugg-list">
                      {room.suggestions.slice(0, 8).map((s) => (
                        <div key={s.id} className="room-sugg-row">
                          <Artwork url={s.track.artwork_url} alt={s.track.title} size={38} className="room-sugg-art" />
                          <div className="room-sugg-meta">
                            <div className="room-sugg-title">{s.track.title}</div>
                            <div className="room-sugg-artist">
                              {artistLabel(s.track.artists)} ·{" "}
                              {s.suggested_by.display_name || s.suggested_by.username}
                            </div>
                          </div>
                          {renderSuggestionActions(s)}
                        </div>
                      ))}
                    </div>
                  </section>
                )}
              </>
            ) : (
              <>
                {/* Гость: поиск и предложение трека */}
                <section className="room-fs-block">
                  <h3 className="room-fs-subhead">
                    {lang === "ru" ? "Предложить трек в очередь" : "Suggest track to queue"}
                  </h3>
                  <input
                    type="text"
                    className="room-suggest-search"
                    placeholder={
                      lang === "ru"
                        ? "Найти трек или артиста..."
                        : "Search track or artist..."
                    }
                    value={suggestQuery}
                    onChange={(e) => setSuggestQuery(e.target.value)}
                  />
                  <div className="room-sugg-list">
                    {searchingSuggest ? (
                      <div className="room-sugg-empty">
                        {lang === "ru" ? "Поиск..." : "Searching..."}
                      </div>
                    ) : suggestQuery.trim() ? (
                      suggestResults.length === 0 ? (
                        <div className="room-sugg-empty">
                          {lang === "ru" ? "Ничего не найдено" : "Nothing found"}
                        </div>
                      ) : (
                        suggestResults.map((tr) => (
                          <div key={trackKey(tr)} className="room-sugg-row">
                            <Artwork url={tr.artwork_url} alt={tr.title} size={40} className="room-sugg-art" />
                            <div className="room-sugg-meta">
                              <div className="room-sugg-title">{tr.title}</div>
                              <div className="room-sugg-artist">{artistLabel(tr.artists)}</div>
                            </div>
                            <button
                              type="button"
                              className="comm-mini-btn accept"
                              onClick={() => void handleSuggestTrack(tr)}
                            >
                              {lang === "ru" ? "Предложить" : "Suggest"}
                            </button>
                          </div>
                        ))
                      )
                    ) : room.suggestions.length > 0 ? (
                      room.suggestions.map((s) => (
                        <div key={s.id} className="room-sugg-row">
                          <Artwork url={s.track.artwork_url} alt={s.track.title} size={40} className="room-sugg-art" />
                          <div className="room-sugg-meta">
                            <div className="room-sugg-title">{s.track.title}</div>
                            <div className="room-sugg-artist">
                              {artistLabel(s.track.artists)} ·{" "}
                              {s.suggested_by.display_name || s.suggested_by.username}
                            </div>
                          </div>
                          {renderSuggestionActions(s)}
                        </div>
                      ))
                    ) : (
                      <div className="room-sugg-empty">
                        {lang === "ru"
                          ? "Введите название трека выше — создатель сможет добавить его следующим или включить сразу"
                          : "Search a track above — the host can approve it to play next or right now"}
                      </div>
                    )}
                  </div>
                </section>

                {/* Гость: видит общую очередь ведущего в привычном виде PlayerQueueCard (read-only) */}
                {roomQueue.length > 0 && (
                  <PlayerQueueCard
                    queue={roomQueue}
                    currentIndex={roomQueueIndex}
                    playing={isPlaying}
                    dragIndex={null}
                    dropOverIndex={null}
                    trackRowActiveStyle={config.theme?.trackRowActiveStyle}
                    lang={lang}
                    readOnly
                    onClearQueue={() => {}}
                    onPlayTrack={() => {}}
                    onTogglePlayCurrent={() => {}}
                    onPointerDownRow={() => {}}
                    onPointerMoveContainer={() => {}}
                    onPointerUpContainer={() => {}}
                    onContextMenuRow={() => {}}
                  />
                )}
              </>
            )}
          </div>
        </div>

        {/* Правая колонка: Участники комнаты (ПКМ по участнику для кика / передачи комнаты) */}
        <aside className="room-fs-members-col">
          <ThemeSlot name="room.bill" room={room.summary} />
          <div className="room-fs-subhead-row">
            <h3 className="room-fs-subhead">
              {lang === "ru"
                ? `Участники комнаты (${room.summary.member_count}/${room.summary.max_members})`
                : `Room members (${room.summary.member_count}/${room.summary.max_members})`}
            </h3>
          </div>
          {isHost && room.members.length > 1 && (
            <div className="room-members-hint">
              {lang === "ru"
                ? "Нажмите ПКМ по участнику, чтобы кикнуть или передать комнату"
                : "Right-click a member to kick or transfer host"}
            </div>
          )}

          <div className="room-members-list">
            {room.members.map((m) => {
              const isMe = m.user.id === myUserId;
              const isMemberHost = m.role === "host" || m.user.id === room.summary.owner.id;
              return (
                <div
                  key={m.user.id}
                  className="room-member-row"
                  role="button"
                  tabIndex={0}
                  onClick={() => navigateTo("user-profile", { userId: m.user.id })}
                  onContextMenu={(e) => openMemberContextMenu(e, m)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      navigateTo("user-profile", { userId: m.user.id });
                    }
                  }}
                >
                  <UserAvatar user={m.user} size={40} showOnline />
                  <div className="room-member-meta">
                    <div className="room-member-name">
                      <span>{m.user.display_name || m.user.username}</span>
                      {isMe && (
                        <span className="comm-you-badge">{lang === "ru" ? "Вы" : "You"}</span>
                      )}
                    </div>
                    <div className="room-member-role">
                      {isMemberHost
                        ? lang === "ru"
                          ? "★ Создатель комнаты"
                          : "★ Host"
                        : lang === "ru"
                          ? "Слушатель"
                          : "Listener"}
                    </div>
                  </div>
                </div>
              );
            })}
          </div>
        </aside>
      </div>

      {/* Контекстное меню очереди (ПКМ для ведущего, как в PlayerPage) */}
      <PlayerContextMenu
        menu={queueMenu}
        onClose={() => setQueueMenu(null)}
        onPlayNext={handleQueuePlayNext}
        onToggleFavorite={handleQueueToggleFav}
        onCacheTrack={handleQueueCacheTrack}
        onRemoveTrack={handleQueueRemoveTrack}
        isFav={Boolean(queueMenu && state && isFavorite(state.library, queueMenu.track))}
        lang={lang}
      />

      {/* Портал контекстного меню (ПКМ по участнику комнаты) */}
      {contextMenu &&
        createPortal(
          <div
            ref={ctxMenuRef}
            className="room-member-ctx-menu"
            style={{ top: contextMenu.y, left: contextMenu.x }}
          >
            <button
              type="button"
              className="room-ctx-item"
              onClick={() => {
                const uid = contextMenu.member.user.id;
                setContextMenu(null);
                navigateTo("user-profile", { userId: uid });
              }}
            >
              {lang === "ru" ? "Открыть профиль" : "View profile"}
            </button>

            {isHost && contextMenu.member.user.id !== myUserId && (
              <>
                <button
                  type="button"
                  className="room-ctx-item"
                  disabled={busyMemberAction}
                  onClick={() => void handleTransferRoom(contextMenu.member)}
                >
                  {lang === "ru" ? "Передать комнату" : "Transfer host"}
                </button>
                <button
                  type="button"
                  className="room-ctx-item danger"
                  disabled={busyMemberAction}
                  onClick={() => void handleKickMember(contextMenu.member)}
                >
                  {lang === "ru" ? "Кикнуть с комнаты" : "Kick from room"}
                </button>
              </>
            )}
          </div>,
          document.body,
        )}
    </div>
  );
}
