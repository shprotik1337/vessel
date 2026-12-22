import { useSession } from "../../../store";
import type { ThemeSlotProps } from "../../slots";

/** Афиша комнаты: ведущий и время открытия. */
export function RoomBill({ room }: ThemeSlotProps["room.bill"]) {
  const { lang } = useSession();
  const ru = lang === "ru";
  const opened = new Date(room.created_at_ms).toLocaleTimeString(ru ? "ru-RU" : "en-US", {
    hour: "2-digit",
    minute: "2-digit",
  });
  return (
    <header className="oa-bill">
      <span>{ru ? `Ведёт с ${opened}` : `Hosting since ${opened}`}</span>
      <strong>{room.owner.display_name || room.owner.username}</strong>
    </header>
  );
}
