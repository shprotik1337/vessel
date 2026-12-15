import type { RoomDetail } from "../api/types";

type RoomPermissionsShape = Pick<RoomDetail, "summary" | "members"> | null | undefined;

export function isRoomHost(room: RoomPermissionsShape, userId: string | null | undefined): boolean {
  return Boolean(room && userId && room.summary.owner.id === userId);
}

export function isRoomCoHost(room: RoomPermissionsShape, userId: string | null | undefined): boolean {
  if (!room || !userId) return false;
  if (room.summary.owner.id === userId) return false;
  return room.members.some((m) => m.user.id === userId && m.role === "co_host");
}

/**
 * Возвращает true, если пользователь может управлять воспроизведением и очередью:
 * либо не находится в комнате, либо является создателем (`host`) или соведущим (`co_host`).
 */
export function canControlRoomPlayback(
  room: RoomPermissionsShape,
  userId: string | null | undefined,
): boolean {
  if (!room) return true;
  if (!userId) return false;
  if (room.summary.owner.id === userId) return true;
  return room.members.some(
    (m) => m.user.id === userId && (m.role === "host" || m.role === "co_host"),
  );
}

/**
 * Возвращает true, если пользователь находится в комнате в роли обычного слушателя (`guest`)
 * и локальное управление плеером заблокировано синхронизацией.
 */
export function isRoomGuestLocked(
  room: RoomPermissionsShape,
  userId: string | null | undefined,
): boolean {
  if (!room) return false;
  return !canControlRoomPlayback(room, userId);
}
