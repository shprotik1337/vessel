import type { ThemeColors } from "../customization/types";
import type { ThemeSkinId } from "./ids";
import { INDUSTRIAL_PRESS_PALETTE } from "./industrial-press/palette";
import { FRUTIGER_AERO_PALETTE } from "./frutiger-aero/palette";
import { OPIUM_ARCHIVE_PALETTE } from "./opium-archive/palette";
import { SUGAR_KITTY_PALETTE } from "./sugar-kitty/palette";
import { DIGITAL_RAIN_PALETTE } from "./digital-rain/palette";

/**
 * Базовая палитра скина. Нужна коду, который читает цвета темы из конфига
 * (холст «Моей волны», подбор контраста), и служит основой для токенов `:root`.
 * Всё остальное оформление скин описывает сам в своих CSS под `:root[data-theme]`.
 */
export type SkinPalette = Pick<
  ThemeColors,
  | "accentColor"
  | "secondaryColor"
  | "appBgColor"
  | "sidebarBgColor"
  | "playerBgColor"
  | "cardBgColor"
  | "textColor"
>;

export const SKIN_PALETTES: Record<ThemeSkinId, SkinPalette> = {
  "industrial-press": INDUSTRIAL_PRESS_PALETTE,
  "frutiger-aero": FRUTIGER_AERO_PALETTE,
  "opium-archive": OPIUM_ARCHIVE_PALETTE,
  "sugar-kitty": SUGAR_KITTY_PALETTE,
  "digital-rain": DIGITAL_RAIN_PALETTE,
};

/**
 * Накладывает скин поверх сохранённых настроек. Сами настройки не меняются:
 * палитра, стекло и обои пользователя возвращаются, как только скин выключен.
 */
export function withSkin(theme: ThemeColors): ThemeColors {
  if (!theme.skin) return theme;
  return {
    ...theme,
    ...SKIN_PALETTES[theme.skin],
    wallpaperData: null,
    customCursor: null,
    customThumb: null,
    customTrackArt: null,
    glassMode: false,
    glassOpacity: 1,
    windowOpacity: 100,
  };
}

/** Включает стили скина. Возврат к обычной палитре — вызов с null. */
export function applySkinAttribute(skin: ThemeSkinId | null | undefined): void {
  if (typeof document === "undefined") return;
  if (skin) document.documentElement.setAttribute("data-theme", skin);
  else document.documentElement.removeAttribute("data-theme");
}
