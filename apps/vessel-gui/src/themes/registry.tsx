import type { ThemeDefinition } from "./types";
import { CustomPreview, DarkPreview, LightPreview } from "./previews/PalettePreviews";
import { PREMIUM_THEME_DEFINITIONS } from "@vessel-premium-themes";

/**
 * Библиотека тем в порядке показа.
 * Базовые палитры (Dark, Light, Custom) входят в публичную сборку,
 * а авторские премиум-темы подключаются через `@vessel-premium-themes`
 * (в публичном OSS-клоне — пустой массив из `premium.oss.ts`).
 */
export const THEME_LIBRARY: ThemeDefinition[] = [
  {
    id: "dark",
    name: "Dark",
    tier: "base",
    description: {
      ru: "Глубокий чёрный фон и матовое стекло. Основной вид Vessel.",
      en: "Deep black with frosted glass. The default Vessel look.",
    },
    Preview: DarkPreview,
  },
  {
    id: "light",
    name: "Light",
    tier: "base",
    description: {
      ru: "Светлые поверхности и тёмный текст для дневного света.",
      en: "Light surfaces and dark text for daytime.",
    },
    Preview: LightPreview,
  },
  {
    id: "custom",
    name: "Custom",
    tier: "base",
    description: {
      ru: "Ваши цвета, ваш фон. До трёх сохранённых палитр.",
      en: "Your colours and your wallpaper. Up to three saved palettes.",
    },
    Preview: CustomPreview,
  },
  ...PREMIUM_THEME_DEFINITIONS,
];

export const PREMIUM_THEMES: ThemeDefinition[] = THEME_LIBRARY.filter(
  (theme) => theme.tier === "premium",
);
