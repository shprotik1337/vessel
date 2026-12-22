import { useSession } from "../../../store";
import { longDate, minuteCount, totalMinutes } from "../../shared/text";
import type { ThemeSlotProps } from "../../slots";

const WEEK_MS = 7 * 86_400_000;

/** Сводка медиатеки: четыре счётчика в строку. */
export function LibrarySummary({ favorites, playlists, albums, artistCount }: ThemeSlotProps["library.summary"]) {
  const { lang } = useSession();
  const ru = lang === "ru";
  const items: [string, number][] = [
    [ru ? "Любимые" : "Favourites", favorites.length],
    [ru ? "Плейлисты" : "Playlists", playlists.length],
    [ru ? "Альбомы" : "Albums", albums.length],
    [ru ? "Исполнители" : "Artists", artistCount],
  ];
  return (
    <dl className="oa-summary">
      {items.map(([label, value]) => (
        <div key={label}>
          <dt>{label}</dt>
          <dd>{value}</dd>
        </div>
      ))}
    </dl>
  );
}

/** Метка новой записи. */
export function LibraryEntry({ playlist }: ThemeSlotProps["library.entry"]) {
  const { lang } = useSession();
  const fresh = Date.now() - playlist.created_at_ms < WEEK_MS;
  return (
    <div className="oa-mark">
      {fresh && <b>{lang === "ru" ? "Новое" : "New"}</b>}
    </div>
  );
}

/** Список: длительность и дата последнего изменения. */
export function LibraryRecord({ playlist }: ThemeSlotProps["library.record"]) {
  const { lang } = useSession();
  const ru = lang === "ru";
  const minutes = totalMinutes(playlist.tracks);
  return (
    <div className="oa-record" data-album={playlist.is_album || undefined}>
      <span>{minutes ? minuteCount(minutes, ru) : "—"}</span>
      <span>{playlist.updated_at_ms > 0 ? longDate(playlist.updated_at_ms, ru) : "—"}</span>
    </div>
  );
}
