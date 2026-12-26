import type { ThemeSlotProps } from "../../slots";
import { useSession } from "../../../store";
import { editionNumber } from "../edition";

/** Афиша комнаты: название, ведущий и час открытия — из данных самой комнаты. */
export function RoomBill({ room }: ThemeSlotProps["room.bill"]) {
  const { lang } = useSession();
  const ru = lang === "ru";
  const host = room.owner.display_name || room.owner.username;
  const opened = new Date(room.created_at_ms).toLocaleTimeString(ru ? "ru-RU" : "en-US", {
    hour: "2-digit",
    minute: "2-digit",
  });

  return (
    <header className="ip-bill">
      <div className="ip-bill-programme">
        {ru ? "Программа" : "Programme"} <i>{ru ? "на вечер" : "for the evening"}</i>
      </div>
      <strong className="ip-bill-scene">{room.title}</strong>
      <dl>
        <div>
          <dt>{ru ? "Ведущий" : "Host"}</dt>
          <dd>{host}</dd>
        </div>
        <div>
          <dt>{ru ? "Открыта с" : "Open since"}</dt>
          <dd>{opened}</dd>
        </div>
      </dl>
      <div className="ip-bill-cast">{ru ? "Состав" : "Cast"}</div>
    </header>
  );
}

/** Отрывной корешок билета. Номер выводится из идентификатора комнаты. */
export function RoomTicket({ room }: ThemeSlotProps["room.ticket"]) {
  const { lang } = useSession();
  const ru = lang === "ru";
  const full = room.member_count >= room.max_members;
  return (
    <span className="ip-ticket-stub" aria-hidden="true">
      <b>{full ? (ru ? "Мест нет" : "Full house") : ru ? "Вход на одного" : "Admit one"}</b>
      <small>{ru ? "№" : "No."} {editionNumber(room.id)}</small>
    </span>
  );
}
