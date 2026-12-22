import { useMemo } from "react";
import { useLibrary, useSession } from "../../../store";
import { artistLabel, trackKey } from "../../../lib/utils";
import { recentTracks } from "../../shared/recent";
import type { ThemeSlotProps } from "../../slots";

/** Героиня сидит на строке поиска и уходит, когда начинают искать. */
export function SearchHead({ query }: ThemeSlotProps["search.masthead"]) {
  return <i className="sk-peek" data-hidden={query.trim() ? "" : undefined} aria-hidden="true" />;
}

export function SearchCount({ count }: ThemeSlotProps["search.count"]) {
  return count === null ? null : <span className="sk-count">{count}</span>;
}

const RECENT_LIMIT = 6;

/** Поиск без запроса: последние записи из истории, фантиками. Фантик ищет исполнителя. */
export function RecentIndex({ onSearch }: ThemeSlotProps["search.recent"]) {
  const { history } = useLibrary();
  const { lang } = useSession();
  const recent = useMemo(() => recentTracks(history ?? [], RECENT_LIMIT), [history]);
  if (recent.length === 0) return null;
  const ru = lang === "ru";
  return (
    <section className="sk-recent">
      <h2>{ru ? "Недавно слушали" : "Recently played"}</h2>
      {recent.map((track) => {
        const artist = artistLabel(track.artists);
        return (
          <button
            key={trackKey(track)}
            type="button"
            title={ru ? `Искать: ${artist}` : `Search: ${artist}`}
            onClick={() => onSearch(track.artists[0] || track.title)}
          >
            <strong>{track.title}</strong>
            <em>{artist}</em>
          </button>
        );
      })}
    </section>
  );
}
