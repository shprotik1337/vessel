import { ThemeSlot } from "../../themes/ThemeSlot";
import { UserAvatar, pluralRu, userDisplayName } from "../../components/UserAvatar";
import { resolveArtworkUrl, safeCssUrl } from "../../lib/utils";
import type { Lang } from "../../i18n";
import type { RoomSummary } from "../../api/types";
import { useRef, useState } from "react";
import { ConfirmModal } from "../../components/Modal";
import anim from "../RoomTransitions.module.css";
import cardStyles from "./CommunityRoomCard.module.css";

function formatMembersCount(count: number, max: number, lang: Lang): string {
  if (lang === "ru") {
    return `${count} ${pluralRu(count, "участник", "участника", "участников")} из ${max}`;
  }
  return `${count} of ${max}`;
}

export interface CommunityRoomCardProps {
  room: RoomSummary;
  lang: Lang;
  myUserId: string | null;
  isCurrent?: boolean;
  isJoining?: boolean;
  onOpenCurrent: () => void;
  onJoinPublic: (room: RoomSummary) => Promise<void>;
  onCopyCode: (e: React.MouseEvent, code: string) => Promise<void>;
  onLeaveOrClose: (e: React.MouseEvent) => Promise<void>;
}

export function CommunityRoomCard({
  room,
  lang,
  myUserId,
  isCurrent = false,
  isJoining = false,
  onOpenCurrent,
  onJoinPublic,
  onCopyCode,
  onLeaveOrClose,
}: CommunityRoomCardProps) {
  const cover = resolveArtworkUrl(room.current_track?.artwork_url);
  const isFull = room.member_count >= room.max_members;
  const isOwner = myUserId === room.owner.id;
  const ru = lang === "ru";
  const [confirmCloseOpen, setConfirmCloseOpen] = useState(false);
  const pendingCloseEventRef = useRef<React.MouseEvent | null>(null);

  return (
    <div
      role="button"
      tabIndex={0}
      className={`comm-room-card${isFull ? " full" : ""}${isCurrent ? " current" : ""}${isJoining ? ` ${anim.commRoomJoining}` : ""}`}
      onClick={() => void (isCurrent ? onOpenCurrent() : onJoinPublic(room))}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          void (isCurrent ? onOpenCurrent() : onJoinPublic(room));
        }
      }}
    >
      {cover && (
        <div
          className="comm-room-card-glow"
          style={{ backgroundImage: safeCssUrl(cover) }}
        />
      )}
      <ThemeSlot name="room.ticket" room={room} />
      <div className="comm-room-card-inner">
        <div className="comm-room-card-top">
          <div className="comm-room-avatars">
            {room.members_preview.slice(0, 3).map((m) => (
              <UserAvatar key={m.id} user={m} size={30} />
            ))}
          </div>
          {isCurrent && (
            <div className="comm-room-card-actions">
              <button
                type="button"
                className={`comm-card-mini-act ${cardStyles.act}`}
                onClick={(e) => void onCopyCode(e, room.code)}
                title={lang === "ru" ? `Код: ${room.code}` : `Code: ${room.code}`}
              >
                {room.code}
              </button>
              <button
                type="button"
                className={`comm-card-mini-act ${cardStyles.act} ${cardStyles.danger}`}
                onClick={(e) => {
                  if (isOwner) {
                    e.stopPropagation();
                    pendingCloseEventRef.current = e;
                    setConfirmCloseOpen(true);
                    return;
                  }
                  void onLeaveOrClose(e);
                }}
                aria-label={
                  isOwner
                    ? ru
                      ? "Закрыть комнату"
                      : "Close room"
                    : ru
                      ? "Выйти из комнаты"
                      : "Leave room"
                }
                title={
                  isOwner
                    ? ru
                      ? "Закрыть комнату для всех"
                      : "Close room for everyone"
                    : ru
                      ? "Выйти из комнаты"
                      : "Leave room"
                }
              >
                {isOwner ? (ru ? "Закрыть" : "Close") : ru ? "Выйти" : "Leave"}
              </button>
            </div>
          )}
        </div>

        <div className="comm-room-card-title" title={room.title}>
          {room.title}
        </div>

        <div className="comm-room-card-footer">
          <span className="comm-room-owner">{userDisplayName(room.owner)}</span>
          <span className="comm-room-cap">
            {formatMembersCount(room.member_count, room.max_members, lang)}
          </span>
        </div>
      </div>
      {confirmCloseOpen && (
        // Диалог портальный, но React-события всплывают по дереву компонентов —
        // глушим их, чтобы клик/Enter в диалоге не открывал карточку комнаты.
        <span
          style={{ display: "contents" }}
          onClick={(e) => e.stopPropagation()}
          onMouseDown={(e) => e.stopPropagation()}
          onKeyDown={(e) => e.stopPropagation()}
        >
          <ConfirmModal
            lang={lang}
            title={ru ? `Закрыть комнату «${room.title}»?` : `Close room "${room.title}"?`}
            text={ru ? "Все участники будут отключены." : "All members will be disconnected."}
            confirmText={ru ? "Закрыть комнату" : "Close room"}
            onConfirm={async () => {
              const ev = pendingCloseEventRef.current;
              if (ev) await onLeaveOrClose(ev);
              pendingCloseEventRef.current = null;
              setConfirmCloseOpen(false);
            }}
            onClose={() => {
              pendingCloseEventRef.current = null;
              setConfirmCloseOpen(false);
            }}
          />
        </span>
      )}
    </div>
  );
}
