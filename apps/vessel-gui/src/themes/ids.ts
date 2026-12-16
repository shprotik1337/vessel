/**
 * Идентификаторы тем с собственным оформлением («скинов»).
 * Файл без зависимостей: его читают и ядро кастомизации, и интерфейс.
 */
export const THEME_SKIN_IDS = [
  "industrial-press",
  "frutiger-aero",
  "opium-archive",
  "sugar-kitty",
  "digital-rain",
] as const;

export type ThemeSkinId = (typeof THEME_SKIN_IDS)[number];

/** Запись библиотеки тем: три палитры Vessel и все скины. */
export type ThemeId = "dark" | "light" | "custom" | ThemeSkinId;

export function isThemeSkinId(value: unknown): value is ThemeSkinId {
  return typeof value === "string" && (THEME_SKIN_IDS as readonly string[]).includes(value);
}
