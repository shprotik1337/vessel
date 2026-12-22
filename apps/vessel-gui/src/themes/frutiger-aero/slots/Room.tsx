import { useSession } from "../../../store";
import type { ThemeSlotProps } from "../../slots";

/** Комната: ведущий и время открытия. */
export function RoomBill({ room }: ThemeSlotProps["room.bill"]) {
  const { lang } = useSession();
  const ru = lang === "ru";
  const opened = new Date(room.created_at_ms).toLocaleTimeString(ru ? "ru-RU" : "en-US", {
    hour: "2-digit",
    minute: "2-digit",
  });
  return (
    <header className="fa-room-bill">
      <strong>{room.owner.display_name || room.owner.username}</strong>
      <span>{ru ? `Ведёт комнату с ${opened}` : `Hosting since ${opened}`}</span>
    </header>
  );
}

/** Карточка комнаты: огоньков столько, сколько мест, горят занятые. */
export function RoomTicket({ room }: ThemeSlotProps["room.ticket"]) {
  if (room.max_members > 12) return null;
  return (
    <span className="fa-room-seats" aria-hidden="true">
      {Array.from({ length: room.max_members }, (_, i) => (
        <i key={i} className="fa-led" data-on={i < room.member_count ? "" : undefined} />
      ))}
    </span>
  );
}
