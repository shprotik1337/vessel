import type { HistoryEntry, TrackRef } from "../../api/types";

export interface ListeningIndex {
  /** Сколько раз исполнитель встречается в истории. */
  plays: number;
  /** Место среди исполнителей той же истории; 0, если прослушиваний нет. */
  place: number;
  lastPlayedMs: number | null;
  /** Сколько его записей в любимых. */
  favorites: number;
}

const key = (name: string) => name.trim().toLowerCase();

/**
 * Личная статистика по исполнителю: считается из истории прослушиваний и
 * любимых треков, которые уже загружены в приложение.
 */
export function listeningIndex(
  history: readonly HistoryEntry[],
  library: readonly TrackRef[],
  artist: string,
): ListeningIndex {
  const target = key(artist);
  const plays = new Map<string, number>();
  let lastPlayedMs: number | null = null;

  for (const entry of history) {
    for (const name of new Set(entry.track.artists.map(key))) {
      plays.set(name, (plays.get(name) ?? 0) + 1);
      if (name === target && (lastPlayedMs === null || entry.played_at_ms > lastPlayedMs)) {
        lastPlayedMs = entry.played_at_ms;
      }
    }
  }

  const own = plays.get(target) ?? 0;
  return {
    plays: own,
    place: own ? 1 + [...plays.values()].filter((count) => count > own).length : 0,
    lastPlayedMs,
    favorites: library.filter((track) => track.artists.some((name) => key(name) === target)).length,
  };
}
