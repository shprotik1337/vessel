import type { MouseEvent, RefObject } from "react";
import type { RoomDetail, RoomSummary } from "../../api/types";
import { CommunityRoomsSkeleton } from "./CommunitySkeletons";
import { CommunityRoomCard } from "./CommunityRoomCard";

export interface CommunityRoomsSectionProps {
  isAuth: boolean;
  isOffline: boolean;
  loading: boolean;
  hasOverview: boolean;
  lang: "ru" | "en";
  myUserId: string | null;
  currentRoom: RoomDetail | null;
  publicRooms: RoomSummary[];
  joiningRoomId: string | null;
  codeOpen: boolean;
  joinCode: string;
  joining: boolean;
  codeInputRef: RefObject<HTMLInputElement>;
  createOpen: boolean;
  createPopoverRef: RefObject<HTMLDivElement>;
  roomTitle: string;
  maxMembers: number;
  isPrivate: boolean;
  creating: boolean;
  onOpenAuth: () => void;
  onToggleCodeOpen: () => void;
  onJoinCodeChange: (value: string) => void;
  onJoinByCode: () => void;
  onToggleCreateOpen: () => void;
  onRoomTitleChange: (value: string) => void;
  onMaxMembersChange: (updater: (prev: number) => number) => void;
  onTogglePrivate: () => void;
  onCreateRoom: () => void;
  onOpenCurrentRoom: () => void;
  onJoinPublicRoom: (room: RoomSummary) => Promise<void>;
  onCopyCode: (e: MouseEvent, code: string) => Promise<void>;
  onLeaveOrCloseMyRoom: (e: MouseEvent) => Promise<void>;
}

export function CommunityRoomsSection({
  isAuth,
  isOffline,
  loading,
  hasOverview,
  lang,
  myUserId,
  currentRoom,
  publicRooms,
  joiningRoomId,
  codeOpen,
  joinCode,
  joining,
  codeInputRef,
  createOpen,
  createPopoverRef,
  roomTitle,
  maxMembers,
  isPrivate,
  creating,
  onOpenAuth,
  onToggleCodeOpen,
  onJoinCodeChange,
  onJoinByCode,
  onToggleCreateOpen,
  onRoomTitleChange,
  onMaxMembersChange,
  onTogglePrivate,
  onCreateRoom,
  onOpenCurrentRoom,
  onJoinPublicRoom,
  onCopyCode,
  onLeaveOrCloseMyRoom,
}: CommunityRoomsSectionProps) {
  const renderRoomCard = (
    room: RoomSummary,
    options?: {
      isCurrent?: boolean;
      isPrivate?: boolean;
    },
  ) => (
    <CommunityRoomCard
      key={options?.isCurrent ? `my-${room.id}` : room.id}
      room={room}
      lang={lang}
      myUserId={myUserId}
      isCurrent={Boolean(options?.isCurrent)}
      isJoining={joiningRoomId === room.id}
      onOpenCurrent={onOpenCurrentRoom}
      onJoinPublic={onJoinPublicRoom}
      onCopyCode={onCopyCode}
      onLeaveOrClose={onLeaveOrCloseMyRoom}
    />
  );

  return (
    <section className="comm-section">
      <div className="comm-section-head">
        <div className="comm-rooms-title-row">
          <h2 className="comm-section-title">
            {lang === "ru" ? "Комнаты" : "Rooms"}
          </h2>

          {/* Вход по коду */}
          <div className={`comm-code-join-wrap${codeOpen ? " open" : ""}`}>
            <button
              type="button"
              className="comm-icon-action"
              onClick={() => {
                if (!isAuth) {
                  onOpenAuth();
                  return;
                }
                onToggleCodeOpen();
              }}
              title={lang === "ru" ? "Войти по коду" : "Join by code"}
            >
              <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.1" strokeLinecap="round" strokeLinejoin="round">
                <path d="M15 3h4a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-4" />
                <polyline points="10 17 15 12 10 7" />
                <line x1="15" y1="12" x2="3" y2="12" />
              </svg>
            </button>
            {codeOpen && (
              <form
                className="comm-code-form"
                onSubmit={(e) => {
                  e.preventDefault();
                  onJoinByCode();
                }}
              >
                <input
                  ref={codeInputRef}
                  type="text"
                  className="comm-code-input"
                  value={joinCode}
                  onChange={(e) => onJoinCodeChange(e.target.value.toUpperCase())}
                  placeholder={lang === "ru" ? "Код" : "Code"}
                  maxLength={12}
                  disabled={joining}
                />
              </form>
            )}
          </div>

          {/* Создание комнаты (+) */}
          <div className="comm-create-wrap" ref={createPopoverRef}>
            <button
              type="button"
              className={`comm-icon-action${createOpen ? " active" : ""}`}
              onClick={() => {
                if (!isAuth) {
                  onOpenAuth();
                  return;
                }
                onToggleCreateOpen();
              }}
              title={lang === "ru" ? "Создать комнату" : "Create room"}
            >
              <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round">
                <line x1="12" y1="5" x2="12" y2="19" />
                <line x1="5" y1="12" x2="19" y2="12" />
              </svg>
            </button>

            {createOpen && (
              <div className="comm-create-popover">
                <form
                  className="comm-create-title-row"
                  onSubmit={(e) => {
                    e.preventDefault();
                    onCreateRoom();
                  }}
                >
                  <input
                    type="text"
                    className="comm-create-input"
                    placeholder={lang === "ru" ? "Название комнаты" : "Room title"}
                    value={roomTitle}
                    onChange={(e) => onRoomTitleChange(e.target.value)}
                    maxLength={48}
                    autoFocus
                  />
                  <button
                    type="submit"
                    className="comm-create-confirm-btn"
                    disabled={creating || !roomTitle.trim()}
                    title={lang === "ru" ? "Создать" : "Create"}
                  >
                    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round">
                      <polyline points="20 6 9 17 4 12" />
                    </svg>
                  </button>
                </form>

                <div className="comm-create-row">
                  <span className="comm-create-label">
                    {lang === "ru" ? "Мест в комнате" : "Room seats"}
                  </span>
                  <div className="comm-stepper">
                    <button
                      type="button"
                      className="comm-stepper-btn"
                      disabled={maxMembers <= 2}
                      onClick={() => onMaxMembersChange((m) => Math.max(2, m - 1))}
                    >
                      −
                    </button>
                    <span className="comm-stepper-val">{maxMembers}</span>
                    <button
                      type="button"
                      className="comm-stepper-btn"
                      disabled={maxMembers >= 5}
                      onClick={() => onMaxMembersChange((m) => Math.min(5, m + 1))}
                    >
                      +
                    </button>
                  </div>
                </div>

                <div className="comm-create-row">
                  <span className="comm-create-label">
                    {lang === "ru" ? "Закрытая" : "Private"}
                  </span>
                  <button
                    type="button"
                    role="switch"
                    aria-checked={isPrivate}
                    className={`comm-switch${isPrivate ? " on" : ""}`}
                    onClick={onTogglePrivate}
                  >
                    <span className="comm-switch-thumb" />
                  </button>
                </div>
              </div>
            )}
          </div>
        </div>
      </div>

      {/* Ваша текущая комната — такая же компактная карточка чуть выше публичных */}
      {currentRoom && (
        <div className="comm-my-room-block">
          <div className="comm-my-room-caption">
            {lang === "ru" ? "Сейчас ваша комната" : "Your current room"}
          </div>
          <div className="comm-rooms-strip">
            {renderRoomCard(currentRoom.summary, {
              isCurrent: true,
              isPrivate: currentRoom.summary.is_private,
            })}
          </div>
        </div>
      )}

      {/* Публичные комнаты */}
      <div className="comm-my-room-block">
        {loading && !hasOverview ? (
          <CommunityRoomsSkeleton />
        ) : publicRooms.length === 0 ? (
          currentRoom ? (
            <div className="comm-rooms-empty-plain">
              {lang === "ru"
                ? "Публичных комнат сейчас нет"
                : "No public rooms right now"}
            </div>
          ) : (
            <div className="comm-empty-state comm-empty-state-rooms">
              <div className="comm-empty-title">
                {isOffline && !hasOverview
                  ? (lang === "ru" ? "Нет подключения к серверу" : "Server offline")
                  : (lang === "ru" ? "Нет активных комнат" : "No active rooms")}
              </div>
              <div className="comm-empty-sub">
                {isOffline && !hasOverview
                  ? (lang === "ru"
                      ? "Список комнат загрузится автоматически после восстановления связи"
                      : "Rooms will load automatically once reconnected")
                  : (lang === "ru"
                      ? "Создайте новую комнату и слушайте музыку вместе с друзьями"
                      : "Create a new room and listen to music together with friends")}
              </div>
            </div>
          )
        ) : (
          <>
            <div className="comm-my-room-caption">
              {lang === "ru" ? "Публичные комнаты" : "Public rooms"}
            </div>
            <div className="comm-rooms-strip">
              {publicRooms.map((room) => renderRoomCard(room))}
            </div>
          </>
        )}
      </div>
    </section>
  );
}
