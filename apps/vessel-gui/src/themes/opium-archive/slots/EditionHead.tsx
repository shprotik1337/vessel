import { useSession } from "../../../store";
import type { Lang } from "../../../i18n";
import type { EditionInfo } from "../../slots";
import { longDate } from "../../shared/text";
import { plateOf } from "../archive";

const KIND: Record<EditionInfo["kind"], Record<Lang, string>> = {
  playlist: { ru: "Плейлист", en: "Playlist" },
  album: { ru: "Альбом", en: "Album" },
  favorites: { ru: "Любимое", en: "Favourites" },
  downloads: { ru: "Доступно без сети", en: "Available offline" },
  local: { ru: "Файлы на компьютере", en: "Files on this computer" },
  recent: { ru: "История", en: "History" },
  mix: { ru: "Микс", en: "Mix" },
};

/** У системных подборок лист постоянный, у остальных зависит от идентификатора. */
const PLATE: Partial<Record<EditionInfo["kind"], string>> = {
  favorites: "skull",
  downloads: "dom",
  local: "graves",
  recent: "crows",
};

/** Шапка издания: лист в дыму за обложкой, вид списка и дата. */
export function EditionHead({ kind, id, title, updatedAtMs }: EditionInfo) {
  const { lang } = useSession();
  const ru = lang === "ru";
  return (
    <div
      className="oa-edition"
      data-kind={kind}
      data-plate={PLATE[kind] ?? plateOf(id)}
      data-long={title.length > 24 || undefined}
    >
      <i className="oa-edition-plate" aria-hidden="true" />
      <span className="oa-edition-kind">{KIND[kind][lang]}</span>
      {updatedAtMs ? <span>{ru ? "Изменён" : "Updated"} {longDate(updatedAtMs, ru).toLowerCase()}</span> : null}
    </div>
  );
}
