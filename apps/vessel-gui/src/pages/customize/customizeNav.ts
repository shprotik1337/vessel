/** Разделы группы «Оформление» в настройках и переход к нужному из любого места приложения. */
export type CustomizeTab = "themes" | "look" | "layout" | "media";

/** id вкладки настроек для раздела оформления */
export const CUSTOMIZE_SETTINGS_TAB = {
  themes: "look_themes",
  look: "look_style",
  layout: "look_layout",
  media: "look_media",
} as const;

export type CustomizeSettingsTab = (typeof CUSTOMIZE_SETTINGS_TAB)[CustomizeTab];

/** Событие: переключить открытые настройки на вкладку (detail — id вкладки). */
export const SETTINGS_TAB_EVENT = "vessel:settings-tab";
const LAST_SETTINGS_TAB_KEY = "vessel_settings_last_tab";

/** Открыть настройки на разделе оформления (по умолчанию — «Темы»). */
export function openCustomize(navigateTo: (view: string) => void, tab: CustomizeTab = "themes"): void {
  const id = CUSTOMIZE_SETTINGS_TAB[tab];
  try {
    localStorage.setItem(LAST_SETTINGS_TAB_KEY, id);
  } catch {}
  window.dispatchEvent(new CustomEvent<string>(SETTINGS_TAB_EVENT, { detail: id }));
  navigateTo("settings");
}
