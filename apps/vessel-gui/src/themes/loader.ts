import type { ThemeSkinId } from "./ids";
import type { ThemeSlots } from "./types";
import { loadPremiumSkin } from "@vessel-premium-themes";

const loadedSlots: Partial<Record<ThemeSkinId, ThemeSlots>> = {};
const inflightLoads = new Map<ThemeSkinId, Promise<void>>();
const listeners = new Set<() => void>();
let snapshotVersion = 0;

function emitChange(): void {
  snapshotVersion += 1;
  for (const listener of listeners) listener();
}

export function subscribeSkinLoaded(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function getSkinLoadVersion(): number {
  return snapshotVersion;
}

export function getLoadedSkinSlots(skin: ThemeSkinId | null | undefined): ThemeSlots | undefined {
  return skin ? loadedSlots[skin] : undefined;
}

/**
 * Лениво загружает CSS и слоты выбранного премиум-скина (кэшируется навсегда в рамках сессии).
 * Вызывается до `render()` на холодном старте и до `withThemeTransition()` при переключении,
 * чтобы полностью исключить FOUC и мигание шрифтов.
 */
export function loadSkin(skin: ThemeSkinId | null | undefined): Promise<void> {
  if (!skin) return Promise.resolve();
  if (loadedSlots[skin]) return Promise.resolve();

  const existing = inflightLoads.get(skin);
  if (existing) return existing;

  const loader = loadPremiumSkin(skin).then((slots) => {
    if (slots) {
      loadedSlots[skin] = slots;
      emitChange();
    }
  });

  inflightLoads.set(skin, loader);
  loader.catch(() => {
    inflightLoads.delete(skin);
  });
  return loader;
}
