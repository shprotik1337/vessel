import { useSession } from "../../../store";
import { longDate, minuteCount, totalMinutes } from "../../shared/text";
import type { ThemeSlotProps } from "../../slots";

const WEEK_MS = 7 * 86_400_000;

/** Витрина медиатеки: сколько чего внутри, каждое число на своём угощении. */
export function LibrarySummary({ favorites, playlists, albums, artistCount }: ThemeSlotProps["library.summary"]) {
  const { lang } = useSession();
  const ru = lang === "ru";
  const items: [string, string, number][] = [
    ["heart", ru ? "Любимые" : "Favourites", favorites.length],
    ["bow", ru ? "Плейлисты" : "Playlists", playlists.length],
    ["flower", ru ? "Альбомы" : "Albums", albums.length],
    ["star", ru ? "Исполнители" : "Artists", artistCount],
  ];
  return (
    <dl className="sk-showcase">
      {items.map(([treat, label, value]) => (
        <div key={treat}>
          <i className="sk-sticker" data-treat={treat} aria-hidden="true" />
          <dd>{value}</dd>
          <dt>{label}</dt>
        </div>
      ))}
    </dl>
  );
}

/** Бирка новой записи. */
export function LibraryEntry({ playlist }: ThemeSlotProps["library.entry"]) {
  const { lang } = useSession();
  if (Date.now() - playlist.created_at_ms >= WEEK_MS) return null;
  return <span className="sk-fresh">{lang === "ru" ? "свеженькое" : "fresh"}</span>;
}

/** Список: длительность и дата последнего изменения. */
export function LibraryRecord({ playlist }: ThemeSlotProps["library.record"]) {
  const { lang } = useSession();
  const ru = lang === "ru";
  const minutes = totalMinutes(playlist.tracks);
  return (
    <div className="sk-record" data-album={playlist.is_album || undefined}>
      <span>{minutes ? minuteCount(minutes, ru) : "—"}</span>
      <span>{playlist.updated_at_ms > 0 ? longDate(playlist.updated_at_ms, ru) : "—"}</span>
    </div>
  );
}
