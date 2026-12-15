import type { HistoryEntry, TrackRef } from "../../api/types";
import { trackKey } from "../../lib/utils";

/** Последние разные записи из истории, от новых к старым. */
export function recentTracks(history: readonly HistoryEntry[], limit: number): TrackRef[] {
  const seen = new Set<string>();
  const out: TrackRef[] = [];
  const byTime = [...history].sort((a, b) => b.played_at_ms - a.played_at_ms);
  for (const { track } of byTime) {
    if (out.length >= limit) break;
    const key = trackKey(track);
    if (seen.has(key)) continue;
    seen.add(key);
    out.push(track);
  }
  return out;
}
