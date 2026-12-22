import { useSession } from "../../../store";
import type { Lang } from "../../../i18n";
import type { EditionInfo } from "../../slots";
import { longDate } from "../../shared/text";

const KIND: Record<EditionInfo["kind"], Record<Lang, string>> = {
  playlist: { ru: "Плейлист", en: "Playlist" },
  album: { ru: "Альбом", en: "Album" },
  favorites: { ru: "Ваша коллекция", en: "Your collection" },
  downloads: { ru: "Доступно без сети", en: "Available offline" },
  local: { ru: "Файлы на компьютере", en: "Files on this computer" },
  recent: { ru: "История", en: "History" },
  mix: { ru: "Микс", en: "Mix" },
};

/** Вид списка и дата последнего изменения над названием. */
export function EditionHead({ kind, title, updatedAtMs }: EditionInfo) {
  const { lang } = useSession();
  const ru = lang === "ru";
  return (
    <div className="fa-edition" data-kind={kind} data-long={title.length > 26 || undefined}>
      <span>{KIND[kind][lang]}</span>
      {updatedAtMs ? (
        <small>
          {ru ? "Изменён" : "Updated"} {longDate(updatedAtMs, ru).toLowerCase()}
        </small>
      ) : null}
    </div>
  );
}
