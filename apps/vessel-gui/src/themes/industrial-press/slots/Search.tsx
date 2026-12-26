import { useMemo } from "react";
import { useLibrary, useSession } from "../../../store";
import { artistLabel, trackKey } from "../../../lib/utils";
import { archiveRef, pad } from "../edition";
import { recentTracks } from "../../shared/recent";
import { Cutout } from "../components/Cutout";
import { Typed } from "../components/Typed";

/** Шапка «Картотеки»: название раздела и шифр текущего запроса. */
export function SearchMasthead({ query }: { query: string }) {
  const ref = archiveRef(query);
  const { lang } = useSession();
  const ru = lang === "ru";
  return (
    <div className="ip-archive-head">
      <div className="ip-archive-title">
        <Cutout text={ru ? "Секретный архив" : "Classified Archives"} />
      </div>
      <div className="ip-archive-ref">
        {ref ? (
          <>
            {ru ? "Шифр" : "Archive ref."} <Typed text={ref} />
          </>
        ) : (
          ru ? "Музыкальный указатель, А–Я" : "Music index, A–Z"
        )}
      </div>
    </div>
  );
}

export function SearchCount({ count }: { count: number | null }) {
  return count === null ? null : <span className="ip-archive-count">{count}</span>;
}

const RECENT_LIMIT = 6;

/** Последние прослушанные записи. Карточка ищет в архиве выбранного исполнителя. */
export function RecentlyIndexed({ onSearch }: { onSearch: (query: string) => void }) {
  const { history } = useLibrary();
  const { lang } = useSession();
  const recent = useMemo(() => recentTracks(history ?? [], RECENT_LIMIT), [history]);

  if (recent.length === 0) return null;

  return (
    <div className="ip-indexed">
      <div className="ip-kicker">{lang === "ru" ? "Недавно слушали" : "Recently indexed"}</div>
      <div className="ip-indexed-list">
        {recent.map((track, i) => {
          const artist = artistLabel(track.artists);
          return (
            <button
              key={trackKey(track)}
              type="button"
              className="ip-indexed-entry"
              title={lang === "ru" ? `Искать: ${artist}` : `Search: ${artist}`}
              onClick={() => onSearch(track.artists[0] || track.title)}
            >
              <span>{pad(i + 1, 2)}</span>
              <strong>{track.title}</strong>
              <em>{artist}</em>
            </button>
          );
        })}
      </div>
    </div>
  );
}
