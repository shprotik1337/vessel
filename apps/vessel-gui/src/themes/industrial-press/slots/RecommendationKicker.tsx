import { useLibrary, useSession } from "../../../store";
import type { TrackRef } from "../../../api/types";
import { trackKey } from "../../../lib/utils";
import { recentTracks } from "../../shared/recent";

const artistKey = (track: TrackRef) => (track.artists[0] ?? "").trim().toLowerCase();

/** Множества считаются один раз на каждый список, а не на каждую карточку. */
const artistSets = new WeakMap<object, Set<string>>();
function artistsOf(list: readonly unknown[], tracks: () => TrackRef[]): Set<string> {
  let set = artistSets.get(list);
  if (!set) {
    set = new Set(tracks().map(artistKey));
    artistSets.set(list, set);
  }
  return set;
}

/**
 * Рубрика над рекомендацией. Говорит только то, что известно о записи: новый
 * ли это исполнитель, слышали ли его недавно, с SoundCloud ли она. Для знакомых
 * исполнителей остаётся жанр, если он указан.
 */
export function RecommendationKicker({
  track,
  index,
  tracks,
}: {
  track: TrackRef;
  index: number;
  tracks: TrackRef[];
}) {
  const { libraryLoaded, library: libraryTracks, history } = useLibrary();
  const { lang } = useSession();
  const ru = lang === "ru";
  if (!libraryLoaded) return null;

  const library = artistsOf(libraryTracks, () => libraryTracks);
  const recent = artistsOf(history, () => recentTracks(history, 40));
  const isNew = (t: TrackRef) => !library.has(artistKey(t)) && !recent.has(artistKey(t));

  if (index === 0) return <div className="ip-kicker">{ru ? "Выбор редакции" : "Editor’s pick"}</div>;

  // Срочная новость в номере одна: первый совсем незнакомый исполнитель.
  const breaking = tracks.findIndex((t, i) => i > 0 && isNew(t));
  if (index === breaking && trackKey(tracks[breaking]) === trackKey(track)) {
    return <div className="ip-kicker ip-kicker-breaking">{ru ? "Срочно: открытие" : "Breaking discovery"}</div>;
  }
  if (recent.has(artistKey(track)) && !library.has(artistKey(track))) {
    return <div className="ip-kicker">{ru ? "Недавнее открытие" : "Recently discovered"}</div>;
  }
  if (track.provider === "soundcloud") return <div className="ip-kicker">{ru ? "Андеграунд" : "Underground"}</div>;
  return <div className="ip-kicker ip-kicker-quiet">{track.genres[0] || "\u00a0"}</div>;
}
