import type { RefObject } from "react";
import { useRoomSwitchConfirm } from "../../components/useRoomSwitchConfirm";
import { createPortal } from "react-dom";
import { UserAvatar, userDisplayName } from "../../components/UserAvatar";
import { TierBadge } from "../../components/AccountPlanBadge";
import { StyledUserName } from "../../components/StyledUserName";
import * as api from "../../api/commands";
import type { Lang } from "../../i18n";
import type { CommunityOverviewResponse, CommunityUser, RoomDetail } from "../../api/types";

export interface FriendsPopoverPos {
  left: number;
  top?: number;
  bottom?: number;
  maxHeight: number;
}

export interface CommunityFriendsSectionProps {
  isAuth: boolean;
  isOffline: boolean;
  hasOverview: boolean;
  lang: Lang;
  friends: CommunityOverviewResponse["friends"];
  incoming: CommunityOverviewResponse["incoming_requests"];
  friendsPopoverOpen: boolean;
  friendsPopoverPos: FriendsPopoverPos | null;
  friendsHeadRef: RefObject<HTMLDivElement>;
  friendsBtnRef: RefObject<HTMLButtonElement>;
  friendsPopoverElRef: RefObject<HTMLDivElement>;
  friendSearchQuery: string;
  friendSearchResults: CommunityUser[];
  searchingUsers: boolean;
  friendIds: Set<string>;
  outgoingIds: Set<string>;
  incomingIds: Set<string>;
  onOpenAuth: () => void;
  onToggleFriendsPopover: () => void;
  onCloseFriendsPopover: () => void;
  onFriendSearchChange: (q: string) => void;
  onOpenUserProfile: (userId: string) => void;
  onAcceptFriend: (userId: string) => Promise<void>;
  onRemoveFriend: (userId: string) => Promise<void>;
  onSendFriendRequest: (userId: string) => Promise<void>;
  onJoinFriendRoom: (room: RoomDetail) => void;
  showToast: (msg: string, isError?: boolean) => void;
}

export function CommunityFriendsSection({
  isAuth,
  isOffline,
  hasOverview,
  lang,
  friends,
  incoming,
  friendsPopoverOpen,
  friendsPopoverPos,
  friendsHeadRef,
  friendsBtnRef,
  friendsPopoverElRef,
  friendSearchQuery,
  friendSearchResults,
  searchingUsers,
  friendIds,
  outgoingIds,
  incomingIds,
  onOpenAuth,
  onToggleFriendsPopover,
  onCloseFriendsPopover,
  onFriendSearchChange,
  onOpenUserProfile,
  onAcceptFriend,
  onRemoveFriend,
  onSendFriendRequest,
  onJoinFriendRoom,
  showToast,
}: CommunityFriendsSectionProps) {
  const roomSwitch = useRoomSwitchConfirm();

  return (
    <>
      <section className="comm-section">
        <div className="comm-section-head" ref={friendsHeadRef}>
          <button
            type="button"
            className="comm-section-title-btn"
            onClick={() => {
              if (!isAuth) {
                onOpenAuth();
                return;
              }
              onToggleFriendsPopover();
            }}
          >
            <span>{lang === "ru" ? "Друзья" : "Friends"}</span>
            <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round">
              <polyline points="9 18 15 12 9 6" />
            </svg>
            {incoming.length > 0 && (
              <span className="comm-req-badge">+{incoming.length}</span>
            )}
          </button>

          {isAuth && (
            <div className="comm-friends-add-wrap">
              <button
                ref={friendsBtnRef}
                type="button"
                className={`comm-icon-action${friendsPopoverOpen ? " active" : ""}`}
                onClick={onToggleFriendsPopover}
                title={lang === "ru" ? "Найти и добавить друзей" : "Find & add friends"}
              >
                <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.1" strokeLinecap="round" strokeLinejoin="round">
                  <path d="M16 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2" />
                  <circle cx="8.5" cy="7" r="4" />
                  <line x1="20" y1="8" x2="20" y2="14" />
                  <line x1="23" y1="11" x2="17" y2="11" />
                </svg>
              </button>
            </div>
          )}
        </div>

        {incoming.length > 0 && (
          <div className="comm-incoming-strip">
            {incoming.map((req) => (
              <div key={req.user.id} className="comm-incoming-pill">
                <button
                  type="button"
                  className="comm-user-hit"
                  onClick={() => onOpenUserProfile(req.user.id)}
                >
                  <UserAvatar user={req.user} size={28} showOnline />
                  <div className="comm-incoming-meta">
                    <span className="comm-incoming-name">{userDisplayName(req.user)}</span>
                    <span className="comm-incoming-hint">
                      {lang === "ru" ? "хочет добавить вас в друзья" : "sent a friend request"}
                    </span>
                  </div>
                </button>
                <div className="comm-incoming-actions">
                  <button
                    type="button"
                    className="comm-mini-btn accept"
                    onClick={() => void onAcceptFriend(req.user.id)}
                  >
                    {lang === "ru" ? "Принять" : "Accept"}
                  </button>
                  <button
                    type="button"
                    className="comm-mini-btn"
                    onClick={() => void onRemoveFriend(req.user.id)}
                  >
                    {lang === "ru" ? "Скрыть" : "Decline"}
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}

        {friends.length === 0 ? (
          <div className="comm-empty-state comm-empty-state-friends">
            <div className="comm-empty-title">
              {isOffline && !hasOverview
                ? lang === "ru"
                  ? "Друзья недоступны в офлайн-режиме"
                  : "Friends unavailable offline"
                : lang === "ru"
                  ? "Пока нет друзей"
                  : "No friends yet"}
            </div>
          </div>
        ) : (
          <div className="comm-friends-row">
            {friends.map((f) => (
              <div
                key={f.user.id}
                className="comm-friend-card"
                role="button"
                tabIndex={0}
                onClick={() => onOpenUserProfile(f.user.id)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" || e.key === " ") {
                    e.preventDefault();
                    onOpenUserProfile(f.user.id);
                  }
                }}
              >
                <UserAvatar user={f.user} size={42} showOnline />
                <div className="comm-friend-meta">
                  <div className="comm-friend-name">
                    <StyledUserName user={f.user} />
                    {" "}
                    <TierBadge badge={f.user.plan_badge} compact />
                  </div>
                  <div className="comm-friend-track">
                    {f.user.current_track
                      ? `${f.user.current_track.title}${
                          f.user.current_track.artists?.length
                            ? ` — ${f.user.current_track.artists[0]}`
                            : ""
                        }`
                      : f.user.online
                        ? lang === "ru"
                          ? "В сети"
                          : "Online"
                        : lang === "ru"
                          ? "Не в сети"
                          : "Offline"}
                  </div>
                </div>
                {f.user.current_room_id && (
                  <button
                    type="button"
                    className="comm-mini-btn accept"
                    onClick={(e) => {
                      e.stopPropagation();
                      const roomId = f.user.current_room_id!;
                      roomSwitch.guard(
                        () =>
                          api
                            .communityRoomJoin({ roomId })
                            .then((r) => onJoinFriendRoom(r.room))
                            .catch((err) => showToast(String(err), true)),
                        roomId,
                      );
                    }}
                  >
                    {lang === "ru" ? "В комнату" : "Join"}
                  </button>
                )}
              </div>
            ))}
          </div>
        )}
      </section>

      {friendsPopoverOpen &&
        isAuth &&
        friendsPopoverPos &&
        createPortal(
          <div
            ref={friendsPopoverElRef}
            className="comm-friends-popover"
            style={{
              left: friendsPopoverPos.left,
              top: friendsPopoverPos.top,
              bottom: friendsPopoverPos.bottom,
              maxHeight: friendsPopoverPos.maxHeight,
            }}
          >
            <div className="comm-popover-head">
              <span>{lang === "ru" ? "Друзья и поиск" : "Friends & search"}</span>
              <button
                type="button"
                className="comm-icon-action"
                onClick={onCloseFriendsPopover}
              >
                ✕
              </button>
            </div>

            <input
              type="text"
              className="comm-modal-search"
              placeholder={
                lang === "ru" ? "Поиск по нику или имени..." : "Search by username..."
              }
              value={friendSearchQuery}
              onChange={(e) => onFriendSearchChange(e.target.value)}
              autoFocus
            />

            <div className="comm-popover-list">
              {searchingUsers ? (
                <div className="comm-modal-empty">
                  {lang === "ru" ? "Поиск..." : "Searching..."}
                </div>
              ) : friendSearchResults.length === 0 ? (
                <div className="comm-modal-empty">
                  {lang === "ru" ? "Пользователи не найдены" : "No users found"}
                </div>
              ) : (
                friendSearchResults.map((u) => {
                  const isFriend = friendIds.has(u.id);
                  const isOut = outgoingIds.has(u.id);
                  const isIn = incomingIds.has(u.id);
                  return (
                    <div key={u.id} className="comm-modal-user-row">
                      <button
                        type="button"
                        className="comm-user-hit"
                        onClick={() => {
                          onCloseFriendsPopover();
                          onOpenUserProfile(u.id);
                        }}
                      >
                        <UserAvatar user={u} size={34} showOnline />
                        <div className="comm-modal-user-meta">
                          <div className="comm-modal-user-name">{userDisplayName(u)}</div>
                          <div className="comm-modal-user-sub">@{u.username}</div>
                        </div>
                      </button>
                      {isFriend ? (
                        <button
                          type="button"
                          className="comm-ghost-btn"
                          onClick={() => void onRemoveFriend(u.id)}
                        >
                          {lang === "ru" ? "Удалить" : "Remove"}
                        </button>
                      ) : isIn ? (
                        <button
                          type="button"
                          className="comm-mini-btn accept"
                          onClick={() => void onAcceptFriend(u.id)}
                        >
                          {lang === "ru" ? "Принять" : "Accept"}
                        </button>
                      ) : isOut ? (
                        <span className="comm-sent-label">
                          {lang === "ru" ? "Отправлено" : "Sent"}
                        </span>
                      ) : (
                        <button
                          type="button"
                          className="comm-primary-btn"
                          onClick={() => void onSendFriendRequest(u.id)}
                        >
                          {lang === "ru" ? "Добавить" : "Add"}
                        </button>
                      )}
                    </div>
                  );
                })
              )}
            </div>
          </div>,
          document.body,
        )}
      {roomSwitch.modal}
    </>
  );
}
