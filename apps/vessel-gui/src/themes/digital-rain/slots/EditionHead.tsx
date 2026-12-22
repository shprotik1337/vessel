import { useSession } from "../../../store";
import type { Lang } from "../../../i18n";
import { longDate } from "../../shared/text";
import type { EditionInfo } from "../../slots";

/** Что лежит в системной подборке. Вид плейлиста и альбома экран подписывает сам. */
const NOTE: Partial<Record<EditionInfo["kind"], Record<Lang, string>>> = {
  favorites: { ru: "Твой выбор", en: "Your choice" },
  downloads: { ru: "Играет без сети", en: "Plays offline" },
  local: { ru: "Файлы на компьютере", en: "Files on this computer" },
  recent: { ru: "Уже звучало", en: "Already played" },
  mix: { ru: "Подборка для тебя", en: "Picked for you" },
};

/** Строка над названием списка и признаки, по которым шапка выбирает вид. */
export function EditionHead({ kind, title, updatedAtMs }: EditionInfo) {
  const { lang } = useSession();
  const ru = lang === "ru";
  const note =
    NOTE[kind]?.[lang] ??
    (updatedAtMs ? `${ru ? "Изменён" : "Updated"} ${longDate(updatedAtMs, ru).toLowerCase()}` : null);
  return (
    <div className="dr-edition" data-kind={kind} data-long={title.length > 24 || undefined}>
      {note && <span>{note}</span>}
    </div>
  );
}
