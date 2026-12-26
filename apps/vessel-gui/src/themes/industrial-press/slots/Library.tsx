import { useSession } from "../../../store";
import type { Playlist, TrackRef } from "../../../api/types";
import { catalogueNumber, editionNumber, longDate, minuteCount, totalMinutes } from "../edition";

const WEEK_MS = 7 * 86_400_000;

/** Каталожная карточка коллекции: только то, что уже посчитано или лежит в медиатеке. */
export function LibrarySummary({
  favorites,
  playlists,
  albums,
  artistCount,
}: {
  favorites: TrackRef[];
  playlists: Playlist[];
  albums: Playlist[];
  artistCount: number;
}) {
  const { lang } = useSession();
  const ru = lang === "ru";
  const minutes = totalMinutes(favorites);
  const changed = Math.max(0, ...playlists.map((p) => p.updated_at_ms), ...albums.map((p) => p.updated_at_ms));

  const lines: [string, string | number][] = [
    [ru ? "Любимых записей" : "Favourite records", favorites.length],
    ...(minutes ? [[ru ? "Их длительность" : "Running time", minuteCount(minutes, ru)] as [string, string]] : []),
    [ru ? "Плейлистов" : "Playlists", playlists.length],
    [ru ? "Альбомов" : "Albums", albums.length],
    [ru ? "Исполнителей" : "Artists", artistCount],
    ...(changed > 0 ? [[ru ? "Последняя правка" : "Last entry", longDate(changed, ru)] as [string, string]] : []),
  ];

  return (
    <dl className="ip-index-card">
      {lines.map(([label, value]) => (
        <div key={label}>
          <dt>{label}</dt>
          <dd>{value}</dd>
        </div>
      ))}
    </dl>
  );
}

/** Отметка только у добавленных за последнюю неделю. */
export function LibraryEntry({ playlist }: { playlist: Playlist }) {
  const { lang } = useSession();
  if (Date.now() - playlist.created_at_ms >= WEEK_MS) return null;
  return (
    <div className="ip-kicker ip-edition">
      <span className="ip-fresh">{lang === "ru" ? "Новое" : playlist.is_album ? "Recently added" : "New entry"}</span>
    </div>
  );
}

/** Графы каталожного списка: номер, длительность, дата последней правки. */
export function LibraryRecord({ playlist }: { playlist: Playlist }) {
  const { lang } = useSession();
  const ru = lang === "ru";
  const minutes = totalMinutes(playlist.tracks);
  const id = playlist.source_url || playlist.id;
  return (
    <div className="ip-ledger">
      <span>{playlist.is_album ? catalogueNumber(id) : `${ru ? "№" : "No."} ${editionNumber(id)}`}</span>
      <span>{minutes ? minuteCount(minutes, ru) : "—"}</span>
      <span>{playlist.updated_at_ms > 0 ? longDate(playlist.updated_at_ms, ru) : "—"}</span>
    </div>
  );
}
