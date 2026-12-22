import { useSession } from "../../../store";
import { artistLabel } from "../../../lib/utils";
import type { ThemeSlotProps } from "../../slots";

/** Кто ведёт комнату и с какого времени она открыта. */
export function RoomBill({ room }: ThemeSlotProps["room.bill"]) {
  const { lang } = useSession();
  const ru = lang === "ru";
  const opened = new Date(room.created_at_ms).toLocaleTimeString(ru ? "ru-RU" : "en-US", {
    hour: "2-digit",
    minute: "2-digit",
  });
  return (
    <header className="dr-bill">
      <strong>{room.owner.display_name || room.owner.username}</strong>
      <span>{ru ? `Ведёт с ${opened}` : `Hosting since ${opened}`}</span>
    </header>
  );
}

/** Карточка комнаты: что там играет прямо сейчас. */
export function RoomTicket({ room }: ThemeSlotProps["room.ticket"]) {
  const track = room.current_track;
  if (!track) return null;
  const artist = artistLabel(track.artists);
  return (
    <div className="dr-ticket" title={`${track.title} — ${artist}`}>
      <strong>{track.title}</strong> — {artist}
    </div>
  );
}
