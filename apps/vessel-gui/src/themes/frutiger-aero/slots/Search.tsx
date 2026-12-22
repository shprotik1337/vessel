import { useMemo } from "react";
import { useLibrary, useSession } from "../../../store";
import { artistLabel, trackKey } from "../../../lib/utils";
import { recentTracks } from "../../shared/recent";
import type { ThemeSlotProps } from "../../slots";

export function SearchCount({ count }: ThemeSlotProps["search.count"]) {
  return count === null ? null : <span className="fa-badge">{count}</span>;
}

const RECENT_LIMIT = 8;

/** Поиск без запроса: недавние исполнители из истории прослушиваний. */
export function RecentlyPlayed({ onSearch }: ThemeSlotProps["search.recent"]) {
  const { history } = useLibrary();
  const { lang } = useSession();
  const recent = useMemo(() => {
    const seen = new Set<string>();
    return recentTracks(history ?? [], 60)
      .filter((track) => {
        const artist = track.artists[0]?.trim().toLowerCase();
        if (!artist || seen.has(artist)) return false;
        seen.add(artist);
        return true;
      })
      .slice(0, RECENT_LIMIT);
  }, [history]);
  if (recent.length === 0) return null;
  const ru = lang === "ru";

  return (
    <section className="fa-recent">
      <h2>{ru ? "Недавно слушали" : "Recently played"}</h2>
      <div>
        {recent.map((track) => (
          <button
            key={trackKey(track)}
            type="button"
            className="fa-bubble-chip"
            title={ru ? `Искать: ${track.artists[0]}` : `Search: ${track.artists[0]}`}
            onClick={() => onSearch(track.artists[0])}
          >
            {artistLabel(track.artists.slice(0, 1))}
          </button>
        ))}
      </div>
    </section>
  );
}
