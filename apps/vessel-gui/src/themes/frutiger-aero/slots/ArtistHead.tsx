import { useMemo } from "react";
import { useApp } from "../../../store";
import { listeningIndex } from "../../shared/listening";
import { longDate, plural } from "../../shared/text";

/** Стеклянная плашка с личной статистикой: из истории и любимых треков. */
export function ArtistHead({ artist }: { artist: string }) {
  const { state, lang } = useApp();
  const ru = lang === "ru";
  const index = useMemo(
    () => listeningIndex(state?.history ?? [], state?.library ?? [], artist),
    [state?.history, state?.library, artist],
  );
  if (index.plays === 0 && index.favorites === 0) return null;

  return (
    <aside className="fa-artist-stats">
      <div>
        <strong>{index.plays}</strong>
        <span>
          {ru
            ? plural(index.plays, "прослушивание", "прослушивания", "прослушиваний")
            : index.plays === 1 ? "play" : "plays"}
        </span>
      </div>
      <div>
        <strong>{index.favorites}</strong>
        <span>{ru ? "в любимых" : "in favourites"}</span>
      </div>
      {index.lastPlayedMs !== null && (
        <small>
          {ru ? "Последний раз" : "Last played"} {longDate(index.lastPlayedMs, ru).toLowerCase()}
        </small>
      )}
    </aside>
  );
}
