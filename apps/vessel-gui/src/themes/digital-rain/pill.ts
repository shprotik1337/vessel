import { useSyncExternalStore } from "react";

/**
 * Выбор таблетки. Красная: «Моя волна» ищет новое, обложки переводятся в код, дождь гуще.
 * Синяя: волна остаётся со знакомым, обложки в своих цветах, дождь тихий.
 */
export type Pill = "red" | "blue" | null;

const STORAGE_KEY = "vessel_digital_rain_pill";
const listeners = new Set<() => void>();

function read(): Pill {
  try {
    const saved = localStorage.getItem(STORAGE_KEY);
    return saved === "red" || saved === "blue" ? saved : null;
  } catch {
    return null;
  }
}

let current = read();

export function takePill(pill: Exclude<Pill, null>): void {
  current = pill;
  try {
    localStorage.setItem(STORAGE_KEY, pill);
  } catch {
    // Без хранилища выбор живёт до перезапуска
  }
  for (const listener of listeners) listener();
}

function onPillTaken(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export const usePill = (): Pill => useSyncExternalStore(onPillTaken, () => current);
