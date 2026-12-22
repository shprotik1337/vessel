export interface SyncedLineLike {
  time: number;
}

export function computeLyricLineIndex(
  lines: readonly SyncedLineLike[] | null | undefined,
  synced: boolean,
  posMs: number,
  offsetMs: number,
): number {
  if (!synced || !lines || lines.length === 0) return -1;
  const curSeconds = Math.max(0, (posMs + offsetMs) / 1000);
  for (let i = lines.length - 1; i >= 0; i--) {
    if (curSeconds >= lines[i].time) {
      return i;
    }
  }
  return -1;
}
