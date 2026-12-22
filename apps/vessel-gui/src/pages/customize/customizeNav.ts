import { LAST_SETTINGS_TAB_KEY, type SettingsTab } from "../settings/types";

/** Событие: переключить открытые настройки на вкладку (detail — id вкладки). */
export const SETTINGS_TAB_EVENT = "vessel:settings-tab";

/** Открыть настройки на нужной вкладке, даже если они уже открыты. */
export function openSettingsTab(navigateTo: (view: string) => void, tab: SettingsTab): void {
  try {
    localStorage.setItem(LAST_SETTINGS_TAB_KEY, tab);
  } catch {}
  window.dispatchEvent(new CustomEvent<string>(SETTINGS_TAB_EVENT, { detail: tab }));
  navigateTo("settings");
}
