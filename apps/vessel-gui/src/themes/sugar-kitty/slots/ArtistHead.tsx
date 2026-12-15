import { useMemo } from "react";
import { useApp } from "../../../store";
import { listeningIndex } from "../../shared/listening";
import { plural } from "../../shared/text";

/** Карточка поклонницы: сколько раз слушали исполнителя и сколько записей в любимых. */
export function ArtistHead({ artist }: { artist: string }) {
  const { state, lang } = useApp();
  const ru = lang === "ru";
  const { plays, favorites, place } = useMemo(
    () => listeningIndex(state?.history ?? [], state?.library ?? [], artist),
    [state?.history, state?.library, artist],
  );
  if (plays === 0 && favorites === 0) return null;
  return (
    <aside className="sk-fan">
      {place > 0 && (
        <span className="sk-fan-place">{ru ? `№ ${place} в моём сердечке` : `No. ${place} in my heart`}</span>
      )}
      <span>
        <b>{plays}</b>{" "}
        {ru ? plural(plays, "прослушивание", "прослушивания", "прослушиваний") : plays === 1 ? "play" : "plays"}
      </span>
      <span>
        <b>{favorites}</b> {ru ? "в любимых" : "in favourites"}
      </span>
    </aside>
  );
}
