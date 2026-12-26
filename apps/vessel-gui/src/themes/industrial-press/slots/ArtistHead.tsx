import { useMemo } from "react";
import { useLibrary, useSession } from "../../../store";
import { longDate, plural } from "../edition";
import { listeningIndex } from "../../shared/listening";

/** Колонтитул профиля и личная статистика слушателя. */
export function ArtistHead({ artist }: { artist: string }) {
  const { history, library } = useLibrary();
  const { lang } = useSession();
  const ru = lang === "ru";
  const index = useMemo(
    () => listeningIndex(history, library, artist),
    [history, library, artist],
  );

  return (
    <>
      <div className="ip-folio" data-long={artist.length > 18 || undefined}>
        <span>{ru ? "Личное дело" : "Artist profile"}</span>
      </div>
      {(index.plays > 0 || index.favorites > 0) && (
        <aside className="ip-listening">
          <div className="ip-listening-title">{ru ? "Индекс прослушивания" : "Listening index"}</div>
          <div className="ip-listening-count">
            <strong>{index.plays}</strong>
            <span>
              {ru
                ? `${plural(index.plays, "прослушивание", "прослушивания", "прослушиваний")} в вашей истории`
                : `${index.plays === 1 ? "play" : "plays"} in your history`}
            </span>
          </div>
          <dl>
            {index.place > 0 && (
              <div>
                <dt>{ru ? "Место среди исполнителей" : "Rank among artists"}</dt>
                <dd>{index.place}</dd>
              </div>
            )}
            <div>
              <dt>{ru ? "Записей в любимых" : "Favourite records"}</dt>
              <dd>{index.favorites}</dd>
            </div>
            {index.lastPlayedMs !== null && (
              <div>
                <dt>{ru ? "Последний раз" : "Last played"}</dt>
                <dd>{longDate(index.lastPlayedMs, ru)}</dd>
              </div>
            )}
          </dl>
        </aside>
      )}
    </>
  );
}
