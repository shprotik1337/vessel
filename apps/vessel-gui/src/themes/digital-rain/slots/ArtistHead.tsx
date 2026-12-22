import { useMemo } from "react";
import { useLibrary, useSession } from "../../../store";
import { listeningIndex } from "../../shared/listening";
import { longDate, plural } from "../../shared/text";
import type { ThemeSlotProps } from "../../slots";

/** Что приложение знает о слушателе и этом исполнителе: история и любимые. */
export function ArtistHead({ artist }: ThemeSlotProps["artist.head"]) {
  const { history, library } = useLibrary();
  const { lang } = useSession();
  const ru = lang === "ru";
  const index = useMemo(
    () => listeningIndex(history, library, artist),
    [history, library, artist],
  );
  if (index.plays === 0 && index.favorites === 0) return null;

  const plays = ru
    ? plural(index.plays, "прослушивание", "прослушивания", "прослушиваний")
    : index.plays === 1 ? "play" : "plays";
  return (
    <div className="dr-trace">
      <span><b>{index.plays}</b> {plays}</span>
      <span><b>{index.favorites}</b> {ru ? "в любимых" : "in favourites"}</span>
      {index.lastPlayedMs !== null && (
        <span>{ru ? "Последний раз" : "Last played"} {longDate(index.lastPlayedMs, ru).toLowerCase()}</span>
      )}
    </div>
  );
}
