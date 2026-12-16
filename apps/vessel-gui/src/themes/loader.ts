import type { ThemeSkinId } from "./ids";
import type { ThemeSlots } from "./types";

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

  let loader: Promise<void>;
  switch (skin) {
    case "industrial-press":
      loader = Promise.all([
        import("./industrial-press/styles/index.css"),
        import("./industrial-press"),
      ]).then(([, mod]) => {
        loadedSlots["industrial-press"] = mod.INDUSTRIAL_PRESS_SLOTS;
        emitChange();
      });
      break;
    case "frutiger-aero":
      loader = Promise.all([
        import("./frutiger-aero/styles/index.css"),
        import("./frutiger-aero"),
      ]).then(([, mod]) => {
        loadedSlots["frutiger-aero"] = mod.FRUTIGER_AERO_SLOTS;
        emitChange();
      });
      break;
    case "opium-archive":
      loader = Promise.all([
        import("./opium-archive/styles/index.css"),
        import("./opium-archive"),
      ]).then(([, mod]) => {
        loadedSlots["opium-archive"] = mod.OPIUM_ARCHIVE_SLOTS;
        emitChange();
      });
      break;
    case "sugar-kitty":
      loader = Promise.all([
        import("./sugar-kitty/styles/index.css"),
        import("./sugar-kitty"),
      ]).then(([, mod]) => {
        loadedSlots["sugar-kitty"] = mod.SUGAR_KITTY_SLOTS;
        emitChange();
      });
      break;
    case "digital-rain":
      loader = Promise.all([
        import("./digital-rain/styles/index.css"),
        import("./digital-rain"),
      ]).then(([, mod]) => {
        loadedSlots["digital-rain"] = mod.DIGITAL_RAIN_SLOTS;
        emitChange();
      });
      break;
  }

  inflightLoads.set(skin, loader);
  loader.catch(() => {
    inflightLoads.delete(skin);
  });
  return loader;
}
