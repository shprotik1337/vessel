import { useEffect, useRef, useState } from "react";
import { useLibrary, useNavigation, usePlaybackState, useRoom, useSession, useToastActions } from "../store";
import { useCustomization } from "../customization";
import { isRoomCoHost, isRoomHost } from "../lib/roomPermissions";
import { useAudioEffectsActive } from "../components/player/usePlaybackRate";
import { KawarpBackground } from "../components/fullscreen";
import { MiniContextMenu, type MiniContextMenuState } from "../components/MiniContextMenu";
import { useQueueReorder, PlayerQueueCard } from "./player";
import { usePlayerVolume } from "../components/player/usePlayerVolume";
import { resolveArtworkUrl, trackKey } from "../lib/utils";
import * as api from "../api/commands";
import anim from "./RoomTransitions.module.css";
import { RoomSuggestSearch, RoomSuggestionRow } from "./room/RoomSuggestSearch";
import { RoomSkeleton } from "./room/RoomSkeleton";
import { RoomPlayerStage } from "./room/RoomPlayerStage";
import { RoomMembersPanel, type MemberContextMenu } from "./room/RoomMembersPanel";
import { RoomSettingsModal } from "./room/RoomSettingsModal";
import { useRoomActions } from "./room/useRoomActions";
import { RoomSuggestionActions } from "./room/RoomSuggestionActions";
import { ConfirmModal } from "../components/Modal";

export function Room() {
  const {
    player,
    nowPlaying,
    queue: localQueue,
    queueIndex,
    playTracks,
    playNextTrack,
    smartShuffle,
    cycleShuffleMode,
  } = usePlaybackState();
  const { favoriteKeysSet } = useLibrary();
  const { accountState, serverOffline, lang, refresh } = useSession();
  const { activeRoom, setActiveRoom } = useRoom();
  const { navigateTo, fullscreenOpen, setFullscreenOpen } = useNavigation();
  const { showToast } = useToastActions();
  const { config } = useCustomization();

  const myUserId =
    accountState?.kind === "authenticated" ? accountState.user_id : null;

  const [clockOffsetMs, setClockOffsetMs] = useState(0);
  const [roomLoading, setRoomLoading] = useState(() => !activeRoom);
  const [contextMenu, setContextMenu] = useState<MemberContextMenu | null>(null);
  const [queueMenu, setQueueMenu] = useState<MiniContextMenuState | null>(null);
  const [isEqOpen, setIsEqOpen] = useState(false);
  const [confirmCloseOpen, setConfirmCloseOpen] = useState(false);

  const ctxMenuRef = useRef<HTMLDivElement | null>(null);
  const eqBtnRef = useRef<HTMLButtonElement | null>(null);

  const eqActive = useAudioEffectsActive();

  const room = activeRoom;
  const isHost = isRoomHost(room, myUserId);
  const isCoHost = isRoomCoHost(room, myUserId);
  const canControl = isHost || isCoHost;

  const roomQueue = canControl
    ? localQueue.length > 0
      ? localQueue
      : room?.playback.queue || []
    : room?.playback.queue || [];

  const {
    busyMemberAction,
    settingsOpen,
    setSettingsOpen,
    settingsTitle,
    setSettingsTitle,
    settingsMaxMembers,
    setSettingsMaxMembers,
    settingsPrivate,
    setSettingsPrivate,
    savingSettings,
    handleOpenSettings,
    handleSaveSettings,
    handleCopyCode,
    handleLeaveOrClose,
    handleSuggestTrack,
    handleSuggestCollection,
    handleControlQueueTrack,
    handleControlPlayNowTrack,
    handleControlQueueCollection,
    handleControlPlayNowCollection,
    handleDecideSuggestion,
    handleHostRepeat,
    handleClearQueue,
    handlePlayFromQueue,
    handleToggleHost,
    handleQueueContextMenu,
    handleQueuePlayNext,
    handleQueueRemoveTrack,
    handleKickMember,
    handleTransferRoom,
    handleSetMemberRole,
    openMemberContextMenu,
  } = useRoomActions({
    room,
    player,
    queueIndex,
    lang,
    isHost,
    canControl,
    myUserId,
    roomQueueLength: roomQueue.length,
    setActiveRoom,
    navigateTo,
    showToast,
    refresh,
    playTracks,
    setContextMenu,
    setQueueMenu,
  });

  const {
    muted,
    volBarRef,
    onVolPointerDown,
    handleMute,
  } = usePlayerVolume({
    volumePercent: player?.volume_percent ?? 100,
    refresh,
  });

  useEffect(() => {
    let alive = true;
    void api
      .communityRoomCurrent()
      .then((res) => {
        if (!alive) return;
        if (res.room) setActiveRoom(res.room);
        setClockOffsetMs(res.clock_offset_ms || 0);
      })
      .catch(() => {})
      .finally(() => {
        if (alive) setRoomLoading(false);
      });
    return () => {
      alive = false;
    };
  }, [setActiveRoom]);

  useEffect(() => {
    if (!contextMenu) return;
    const close = (e: MouseEvent) => {
      if (ctxMenuRef.current && !ctxMenuRef.current.contains(e.target as Node)) {
        setContextMenu(null);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        setContextMenu(null);
      }
    };
    const dismiss = () => setContextMenu(null);
    window.addEventListener("mousedown", close, true);
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("resize", dismiss);
    window.addEventListener("blur", dismiss);
    window.addEventListener("scroll", dismiss, true);
    return () => {
      window.removeEventListener("mousedown", close, true);
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("resize", dismiss);
      window.removeEventListener("blur", dismiss);
      window.removeEventListener("scroll", dismiss, true);
    };
  }, [contextMenu]);

  useEffect(() => {
    if (!settingsOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        // RoomSettingsModal сам рендерит `.ov.vessel-dialog-ov.show`, поэтому игнорируем Escape
        // только когда поверх открыт дочерний диалог (>1 overlay) или контекстное меню.
        if (
          document.querySelector(".mini-ctx-menu") ||
          document.querySelectorAll(".ov.vessel-dialog-ov.show").length > 1
        ) {
          return;
        }
        setSettingsOpen(false);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [settingsOpen]);

  const roomQueueIndex = canControl
    ? localQueue.length > 0
      ? queueIndex ?? -1
      : room?.playback.queue_index ?? -1
    : room?.playback.queue_index ?? -1;

  const {
    dragIndex,
    dropOverIndex,
    handleQueuePointerDown,
    handleQueuePointerMove,
    handleQueuePointerUp,
  } = useQueueReorder({
    queue: roomQueue,
    refresh,
    showToast,
  });

  const roomTrack = canControl
    ? (nowPlaying?.provider !== "local" ? nowPlaying : room?.playback.track) ??
      room?.playback.track ??
      null
    : room?.playback.track ?? null;

  const isPlaying = canControl
    ? player?.status === "playing" || player?.status === "buffering"
    : Boolean(room?.playback.is_playing);

  if (!room) {
    if (roomLoading) {
      return <RoomSkeleton />;
    }
    return (
      <div className={`view room-page-empty ${anim.commPageIn}`}>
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

  const fav = roomTrack ? favoriteKeysSet.has(trackKey(roomTrack)) : false;
  const ambientCover = resolveArtworkUrl(roomTrack?.artwork_url);

  const pendingSuggestions = (room.suggestions || []).filter((s) => s.status === "pending");

  const renderSuggestionActions = (s: (typeof room.suggestions)[number]) => (
    <RoomSuggestionActions
      suggestion={s}
      canControl={canControl}
      lang={lang}
      onDecide={handleDecideSuggestion}
    />
  );

  return (
    <div className="view room-fs-page">
      {/* Живой полноэкранный фон как в FullscreenPlayer */}
      <div className={`room-fs-backdrop ${anim.roomBackdropIn}`} aria-hidden="true">
        <KawarpBackground coverUrl={ambientCover} />
        <div className="room-fs-scrim" />
      </div>

      {/* Верхняя шапка комнаты без обводок */}
      <header className={`room-fs-topbar ${anim.roomTopIn}`}>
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
              {isCoHost && (
                <span className="comm-room-tag host">
                  {lang === "ru" ? "Вы соведущий" : "Co-host"}
                </span>
              )}
              {!canControl && (
                <span className="room-sync-pill">
                  <span className={`room-sync-dot${isPlaying ? " live" : ""}`} />
                  {lang === "ru" ? "Синхронизация с ведущим" : "Synced with host"}
                </span>
              )}
            </div>
          </div>
        </div>

        <div className="room-fs-top-right">
          {isHost && (
            <button
              type="button"
              className="room-fs-pill-btn"
              onClick={handleOpenSettings}
              title={lang === "ru" ? "Настройки комнаты" : "Room settings"}
            >
              <svg
                width="14"
                height="14"
                viewBox="0 0 24 24"
                fill="none"
                stroke="currentColor"
                strokeWidth="2"
                strokeLinecap="round"
                strokeLinejoin="round"
              >
                <circle cx="12" cy="12" r="3" />
                <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1 0 2.83 2 2 0 0 1-2.83 0l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-2 2 2 2 0 0 1-2-2v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83 0 2 2 0 0 1 0-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1-2-2 2 2 0 0 1 2-2h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 0-2.83 2 2 0 0 1 2.83 0l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 2-2 2 2 0 0 1 2 2v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 0 2 2 0 0 1 0 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 2 2 2 2 0 0 1-2 2h-.09a1.65 1.65 0 0 0-1.51 1z" />
              </svg>
              <span>{lang === "ru" ? "Настройки" : "Settings"}</span>
            </button>
          )}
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
            onClick={() => {
              if (isHost) setConfirmCloseOpen(true);
              else void handleLeaveOrClose();
            }}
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
          <RoomPlayerStage
            roomTrack={roomTrack}
            roomPlayback={room.playback}
            player={player ?? undefined}
            canControl={canControl}
            isPlaying={isPlaying}
            fav={fav}
            smartShuffle={smartShuffle}
            fullscreenOpen={fullscreenOpen}
            eqActive={eqActive}
            isEqOpen={isEqOpen}
            eqBtnRef={eqBtnRef}
            muted={muted}
            volBarRef={volBarRef}
            clockOffsetMs={clockOffsetMs}
            lang={lang}
            onSetEqOpen={setIsEqOpen}
            onCloseEq={() => setIsEqOpen(false)}
            onSetFullscreenOpen={setFullscreenOpen}
            onToggleHost={handleToggleHost}
            onHostRepeat={handleHostRepeat}
            onCycleShuffle={cycleShuffleMode}
            onPlayNext={playNextTrack}
            onMute={handleMute}
            onVolPointerDown={onVolPointerDown}
            onNavigateArtist={(artist, provider, artistId) => navigateTo("artist", { artist, provider, artistId: artistId ?? undefined })}
            refresh={refresh}
            showToast={showToast}
          />

          {/* Очередь воспроизведения (PlayerQueueCard как в полном плеере) + поиск и предложения */}
          <div className={`room-fs-below ${anim.roomBelowIn}`}>
            {canControl ? (
              <>
                {pendingSuggestions.length > 0 && (
                  <section className="room-fs-block">
                    <h3 className="room-fs-subhead">
                      {lang === "ru"
                        ? `Предложения в очередь (${pendingSuggestions.length})`
                        : `Queue suggestions (${pendingSuggestions.length})`}
                    </h3>
                    <div className="room-sugg-list">
                      {pendingSuggestions.map((s) => (
                        <RoomSuggestionRow
                          key={s.id}
                          suggestion={s}
                          lang={lang}
                          artSize={42}
                          actions={renderSuggestionActions(s)}
                        />
                      ))}
                    </div>
                  </section>
                )}

                <section className="room-fs-block">
                  <h3 className="room-fs-subhead">
                    {lang === "ru"
                      ? "Добавить трек или альбом в очередь"
                      : "Add track or album to queue"}
                  </h3>
                  <RoomSuggestSearch
                    lang={lang}
                    mode="control"
                    isOffline={serverOffline}
                    onQueueTrack={handleControlQueueTrack}
                    onPlayNowTrack={handleControlPlayNowTrack}
                    onQueueCollection={handleControlQueueCollection}
                    onPlayNowCollection={handleControlPlayNowCollection}
                  />
                </section>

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
                        <RoomSuggestionRow
                          key={s.id}
                          suggestion={s}
                          lang={lang}
                          artSize={38}
                          actions={renderSuggestionActions(s)}
                        />
                      ))}
                    </div>
                  </section>
                )}
              </>
            ) : (
              <>
                {/* Гость: полноценный поиск с платформами и предложением треков/альбомов */}
                <section className="room-fs-block">
                  <h3 className="room-fs-subhead">
                    {lang === "ru" ? "Предложить трек или альбом в очередь" : "Suggest track or album to queue"}
                  </h3>
                  <RoomSuggestSearch
                    lang={lang}
                    isOffline={serverOffline}
                    onSuggestTrack={handleSuggestTrack}
                    onSuggestCollection={handleSuggestCollection}
                  />

                  {room.suggestions.length > 0 ? (
                    <div className="room-sugg-list" style={{ marginTop: 12 }}>
                      {room.suggestions.map((s) => (
                        <RoomSuggestionRow
                          key={s.id}
                          suggestion={s}
                          lang={lang}
                          artSize={40}
                          actions={renderSuggestionActions(s)}
                        />
                      ))}
                    </div>
                  ) : (
                    <div className="room-sugg-empty" style={{ marginTop: 8 }}>
                      {lang === "ru"
                        ? "Найдите трек или альбом выше (или нажмите ПКМ на любой трек в «Понравившихся» → «Предложить в комнату»)"
                        : "Search a track or album above (or right-click any track in Favorites → Suggest to room)"}
                    </div>
                  )}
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
        <RoomMembersPanel
          room={room}
          myUserId={myUserId}
          isHost={isHost}
          lang={lang}
          contextMenu={contextMenu}
          ctxMenuRef={ctxMenuRef}
          busyMemberAction={busyMemberAction}
          onOpenProfile={(userId) => navigateTo("user-profile", { userId })}
          onOpenMemberContextMenu={openMemberContextMenu}
          onCloseContextMenu={() => setContextMenu(null)}
          onSetMemberRole={handleSetMemberRole}
          onTransferRoom={handleTransferRoom}
          onKickMember={handleKickMember}
        />
      </div>

      {/* Контекстное меню очереди (ПКМ для ведущего, как в PlayerPage) */}
      <MiniContextMenu
        menu={queueMenu}
        onClose={() => setQueueMenu(null)}
        onPlayNext={handleQueuePlayNext}
        onRemoveTrack={handleQueueRemoveTrack}
        lang={lang}
      />

      {confirmCloseOpen && (
        <ConfirmModal
          lang={lang}
          title={
            lang === "ru"
              ? `Закрыть комнату «${room.summary.title}»?`
              : `Close room "${room.summary.title}"?`
          }
          text={lang === "ru" ? "Все участники будут отключены." : "All members will be disconnected."}
          confirmText={lang === "ru" ? "Закрыть комнату" : "Close room"}
          onConfirm={async () => {
            await handleLeaveOrClose();
            setConfirmCloseOpen(false);
          }}
          onClose={() => setConfirmCloseOpen(false)}
        />
      )}

      {/* Модалка настроек комнаты (только для создателя) */}
      <RoomSettingsModal
        open={settingsOpen}
        isHost={isHost}
        room={room}
        lang={lang}
        title={settingsTitle}
        maxMembers={settingsMaxMembers}
        isPrivate={settingsPrivate}
        saving={savingSettings}
        onTitleChange={setSettingsTitle}
        onMaxMembersChange={setSettingsMaxMembers}
        onPrivateToggle={() => setSettingsPrivate((v) => !v)}
        onClose={() => setSettingsOpen(false)}
        onSubmit={handleSaveSettings}
      />
    </div>
  );
}
