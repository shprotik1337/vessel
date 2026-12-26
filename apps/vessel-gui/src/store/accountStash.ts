import * as api from "../api/commands";
import {
  loadStoredEqualizer,
  saveStoredEqualizer,
  type EqualizerStoredState,
} from "../components/player/equalizerData";
import { syncEqualizer } from "../components/player/equalizerSync";
import { getHotkeyState, resetHotkeys, setVolumeKeys } from "../hotkeys/store";
import { sanitizeHotkeySettings } from "../hotkeys/bindings";
import { STORAGE_KEYS } from "../lib/storageKeys";
import { applyUserFont, notifyAccountChanged } from "../lib/utils";

// Префиксы не "vessel_": очистка при выходе эти записи не трогает.
const OWNER_KEY = "vessel-stash-owner";
const STASH_PREFIX = "vessel-stash:";

/** Только то, что человек создал или настроил сам. Токенов, истории, лайков и кэшей здесь быть не должно. */
const USER_DATA_KEYS: string[] = [
  STORAGE_KEYS.CUSTOMIZATION,
  STORAGE_KEYS.USER_PRESETS,
  STORAGE_KEYS.SAVED_CUSTOM_PRESETS,
  STORAGE_KEYS.LAST_CUSTOM_PALETTE,
  STORAGE_KEYS.WORKSHOP_INSTALLED,
  STORAGE_KEYS.WORKSHOP_BACKUP,
  STORAGE_KEYS.HOTKEYS,
  STORAGE_KEYS.EQUALIZER,
  STORAGE_KEYS.FONT,
  STORAGE_KEYS.SIDEBAR_COLLAPSED,
  STORAGE_KEYS.LIBRARY_VIEW_MODE,
  STORAGE_KEYS.LYRICS_TYPOGRAPHY,
  STORAGE_KEYS.LYRICS_OFFSETS,
  STORAGE_KEYS.DIGITAL_RAIN_PILL,
  STORAGE_KEYS.IP_READING_MODE,
];

function applyEqualizer(state: EqualizerStoredState): void {
  saveStoredEqualizer(state);
  syncEqualizer(state.enabled, state.bands);
  void api.setAudioPreamp(state.preampDb).catch(() => {});
  void api.setPlaybackSpeed(state.playbackRate).catch(() => {});
}

/**
 * Выход из аккаунта: стирает ключи `vessel_*` (кроме `keep`), а личные настройки
 * откладывает под id аккаунта — другой пользователь их не увидит.
 */
export function stashAndClearAccountStorage(keep: ReadonlySet<string>): void {
  try {
    const owner = localStorage.getItem(OWNER_KEY);
    const data: Record<string, string> = {};
    for (const key of USER_DATA_KEYS) {
      const value = localStorage.getItem(key);
      if (value !== null) data[key] = value;
    }
    for (const key of Object.keys(localStorage)) {
      if (key.startsWith("vessel_") && !keep.has(key)) localStorage.removeItem(key);
    }
    localStorage.removeItem(OWNER_KEY);
    if (!owner) return;
    // Пишем после очистки, чтобы не упереться в квоту хранилища двумя копиями.
    localStorage.setItem(STASH_PREFIX + owner, JSON.stringify(data));
    // Горячие клавиши и эквалайзер живут ещё и в памяти/движке — сбрасываем и там.
    resetHotkeys();
    localStorage.removeItem(STORAGE_KEYS.HOTKEYS);
    applyEqualizer(loadStoredEqualizer());
  } catch {}
}

/** Вход: возвращает отложенные настройки этого аккаунта. */
export async function restoreAccountStorage(userId: string): Promise<void> {
  try {
    localStorage.setItem(OWNER_KEY, userId);
    const raw = localStorage.getItem(STASH_PREFIX + userId);
    if (!raw) return;
    const data = JSON.parse(raw) as Record<string, string>;
    const config = data[STORAGE_KEYS.CUSTOMIZATION];
    const presets = data[STORAGE_KEYS.USER_PRESETS];
    // Кастомизация хранится и в config.toml: сначала пишем туда, затем перечитываем.
    if (config) {
      await api.saveCustomization(JSON.parse(config), presets ? JSON.parse(presets) : undefined);
      notifyAccountChanged("login");
    }
    for (const key of USER_DATA_KEYS) {
      if (data[key] !== undefined) localStorage.setItem(key, data[key]);
    }
    localStorage.removeItem(STASH_PREFIX + userId);
    const hotkeys = data[STORAGE_KEYS.HOTKEYS];
    if (hotkeys) setVolumeKeys({ ...getHotkeyState().settings, ...sanitizeHotkeySettings(JSON.parse(hotkeys)) });
    applyEqualizer(loadStoredEqualizer());
    applyUserFont(data[STORAGE_KEYS.FONT] || "Inter");
  } catch (err) {
    console.warn("[vessel] не удалось вернуть настройки аккаунта:", err);
  }
}
