import { useMemo } from "react";
import { useLibrary, useSession } from "../../../store";
import { artistLabel, trackKey } from "../../../lib/utils";
import { recentTracks } from "../../shared/recent";
import type { ThemeSlotProps } from "../../slots";

/** Над строкой смотрит глаз. Он закрывается, как только начали искать. */
export function SearchHead({ query }: ThemeSlotProps["search.masthead"]) {
  return <i className="oa-watch" data-closed={query.trim() ? "" : undefined} aria-hidden="true" />;
}

export function SearchCount({ count }: ThemeSlotProps["search.count"]) {
  return count === null ? null : <span className="oa-count">{count}</span>;
}

const RECENT_LIMIT = 6;

/** Поиск без запроса: последние записи из истории. Строка ищет их исполнителя. */
export function RecentIndex({ onSearch }: ThemeSlotProps["search.recent"]) {
  const { history } = useLibrary();
  const { lang } = useSession();
  const recent = useMemo(() => recentTracks(history ?? [], RECENT_LIMIT), [history]);
  if (recent.length === 0) return null;
  const ru = lang === "ru";
  return (
    <section className="oa-recent">
      <h2>{ru ? "Недавно слушали" : "Recently played"}</h2>
      <div>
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
      </div>
    </section>
  );
}
