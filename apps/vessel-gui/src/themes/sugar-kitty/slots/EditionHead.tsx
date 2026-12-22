import { useSession } from "../../../store";
import type { Lang } from "../../../i18n";
import type { EditionInfo } from "../../slots";
import { longDate } from "../../shared/text";
import { treatOf } from "../treats";

const KIND: Record<EditionInfo["kind"], Record<Lang, string>> = {
  playlist: { ru: "Плейлист", en: "Playlist" },
  album: { ru: "Альбом", en: "Album" },
  favorites: { ru: "Самое любимое", en: "Most loved" },
  downloads: { ru: "Припасено без сети", en: "Saved for offline" },
  local: { ru: "Из домашних запасов", en: "From the home pantry" },
  recent: { ru: "История", en: "History" },
  mix: { ru: "Микс", en: "Mix" },
};

/** Шапка списка: бирка с видом и наклейки. Какое угощение достанется, решает идентификатор. */
export function EditionHead({ kind, id, title, updatedAtMs }: EditionInfo) {
  const { lang } = useSession();
  return (
    <div className="sk-edition" data-kind={kind} data-long={title.length > 22 || undefined}>
      <i className="sk-edition-glaze" aria-hidden="true" />
      <i className="sk-sticker sk-edition-treat" data-treat={treatOf(id)} aria-hidden="true" />
      <b>{KIND[kind][lang]}</b>
      {updatedAtMs ? (
        <span>
          {lang === "ru" ? "обновлён" : "updated"} {longDate(updatedAtMs, lang === "ru").toLowerCase()}
        </span>
      ) : null}
    </div>
  );
}
