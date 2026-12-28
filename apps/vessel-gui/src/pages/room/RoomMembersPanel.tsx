import { useState, type RefObject } from "react";
import { createPortal } from "react-dom";
import { ThemeSlot } from "../../themes/ThemeSlot";
import { UserAvatar } from "../../components/UserAvatar";
import { TierBadge } from "../../components/AccountPlanBadge";
import { StyledUserName } from "../../components/StyledUserName";
import type { Lang } from "../../i18n";
import type { RoomDetail, RoomMemberInfo } from "../../api/types";
import { ConfirmModal } from "../../components/Modal";
import anim from "../RoomTransitions.module.css";

export interface MemberContextMenu {
  member: RoomMemberInfo;
  x: number;
  y: number;
}

export interface RoomMembersPanelProps {
  room: RoomDetail;
  myUserId: string | null;
  isHost: boolean;
  lang: Lang;
  contextMenu: MemberContextMenu | null;
  ctxMenuRef: RefObject<HTMLDivElement>;
  busyMemberAction: boolean;
  onOpenProfile: (userId: string) => void;
  onOpenMemberContextMenu: (e: React.MouseEvent, member: RoomMemberInfo) => void;
  onCloseContextMenu: () => void;
  onSetMemberRole: (member: RoomMemberInfo, role: "co_host" | "guest") => Promise<void>;
  onTransferRoom: (member: RoomMemberInfo) => Promise<void>;
  onKickMember: (member: RoomMemberInfo) => Promise<void>;
}

export function RoomMembersPanel({
  room,
  myUserId,
  isHost,
  lang,
  contextMenu,
  ctxMenuRef,
  busyMemberAction,
  onOpenProfile,
  onOpenMemberContextMenu,
  onCloseContextMenu,
  onSetMemberRole,
  onTransferRoom,
  onKickMember,
}: RoomMembersPanelProps) {
  const ru = lang === "ru";
  const [pendingAction, setPendingAction] = useState<{
    kind: "kick" | "transfer";
    member: RoomMemberInfo;
  } | null>(null);
  const pendingName = pendingAction
    ? pendingAction.member.user.display_name || pendingAction.member.user.username
    : "";

  return (
    <>
      <aside className={`room-fs-members-col ${anim.roomMembersIn}`}>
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
              ? "Нажмите ПКМ по участнику, чтобы назначить соведущего, исключить или передать комнату"
              : "Right-click a member to set co-host, remove or transfer host"}
          </div>
        )}

        <div className="room-members-list">
          {room.members.map((m) => {
            const isMe = m.user.id === myUserId;
            const isMemberHost = m.role === "host" || m.user.id === room.summary.owner.id;
            const isMemberCoHost = !isMemberHost && m.role === "co_host";
            return (
              <div
                key={m.user.id}
                className="room-member-row"
                role="button"
                tabIndex={0}
                onClick={() => onOpenProfile(m.user.id)}
                onContextMenu={(e) => onOpenMemberContextMenu(e, m)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" || e.key === " ") {
                    e.preventDefault();
                    onOpenProfile(m.user.id);
                  }
                }}
              >
                <UserAvatar user={m.user} size={40} showOnline />
                <div className="room-member-meta">
                  <div className="room-member-name">
                    <StyledUserName user={m.user} />
                    {isMe && (
                      <span className="comm-you-badge">{lang === "ru" ? "Вы" : "You"}</span>
                    )}
                    <TierBadge badge={m.user.plan_badge} compact />
                  </div>
                  <div className="room-member-role">
                    {isMemberHost
                      ? lang === "ru"
                        ? "★ Создатель комнаты"
                        : "★ Host"
                      : isMemberCoHost
                        ? lang === "ru"
                          ? "★ Соведущий"
                          : "★ Co-host"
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
                onCloseContextMenu();
                onOpenProfile(uid);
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
                  onClick={() =>
                    void onSetMemberRole(
                      contextMenu.member,
                      contextMenu.member.role === "co_host" ? "guest" : "co_host",
                    )
                  }
                >
                  {contextMenu.member.role === "co_host"
                    ? lang === "ru"
                      ? "Снять права соведущего"
                      : "Remove co-host"
                    : lang === "ru"
                      ? "Назначить соведущим"
                      : "Make co-host"}
                </button>
                <button
                  type="button"
                  className="room-ctx-item"
                  disabled={busyMemberAction}
                  onClick={() => {
                    const member = contextMenu.member;
                    onCloseContextMenu();
                    setPendingAction({ kind: "transfer", member });
                  }}
                >
                  {lang === "ru" ? "Передать комнату" : "Transfer host"}
                </button>
                <button
                  type="button"
                  className="room-ctx-item danger"
                  disabled={busyMemberAction}
                  onClick={() => {
                    const member = contextMenu.member;
                    onCloseContextMenu();
                    setPendingAction({ kind: "kick", member });
                  }}
                >
                  {lang === "ru" ? "Исключить из комнаты" : "Remove from room"}
                </button>
              </>
            )}
          </div>,
          document.body,
        )}

      {pendingAction && (
        <ConfirmModal
          lang={lang}
          title={
            pendingAction.kind === "kick"
              ? ru
                ? `Исключить ${pendingName} из комнаты?`
                : `Remove ${pendingName} from the room?`
              : ru
                ? `Передать комнату ${pendingName}?`
                : `Transfer the room to ${pendingName}?`
          }
          text={
            pendingAction.kind === "kick"
              ? ru
                ? "Участник будет отключён от комнаты."
                : "This member will be disconnected from the room."
              : ru
                ? "Вы станете обычным слушателем, а управление комнатой перейдёт к этому участнику. Вернуть его сами вы не сможете."
                : "You'll become a regular listener and this member will control the room. You won't be able to take it back yourself."
          }
          confirmText={
            pendingAction.kind === "kick"
              ? ru
                ? "Исключить"
                : "Remove"
              : ru
                ? "Передать комнату"
                : "Transfer"
          }
          onConfirm={async () => {
            const action = pendingAction;
            if (action.kind === "kick") await onKickMember(action.member);
            else await onTransferRoom(action.member);
            setPendingAction(null);
          }}
          onClose={() => setPendingAction(null)}
        />
      )}
    </>
  );
}
