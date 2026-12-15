import { ThemeSlot } from "../../themes/ThemeSlot";
import { UserAvatar, pluralRu, userDisplayName } from "../../components/UserAvatar";
import { resolveArtworkUrl, safeCssUrl } from "../../lib/utils";
import type { Lang } from "../../i18n";
import type { RoomSummary } from "../../api/types";
import anim from "../RoomTransitions.module.css";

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
                className="comm-card-mini-act"
                onClick={(e) => void onCopyCode(e, room.code)}
                title={lang === "ru" ? `Код: ${room.code}` : `Code: ${room.code}`}
              >
                {room.code}
              </button>
              <button
                type="button"
                className="comm-card-mini-act danger"
                onClick={(e) => void onLeaveOrClose(e)}
                title={
                  myUserId === room.owner.id
                    ? lang === "ru"
                      ? "Закрыть комнату"
                      : "Close room"
                    : lang === "ru"
                      ? "Выйти из комнаты"
                      : "Leave room"
                }
              >
                ✕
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
    </div>
  );
}
