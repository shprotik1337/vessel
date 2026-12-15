import type { ThemeSkinId } from "./ids";
import type { ThemeDefinition, ThemeSlots } from "./types";
import { CustomPreview, DarkPreview, LightPreview } from "./previews/PalettePreviews";
import { INDUSTRIAL_PRESS_SLOTS } from "./industrial-press";
import { IndustrialPressPreview } from "./industrial-press/Preview";

/**
 * Библиотека тем в порядке показа. Новая тема добавляется так: идентификатор в
 * ids.ts, палитра в skins.ts, слоты в SKIN_SLOTS и карточка здесь. Полноту
 * первых трёх проверяет TypeScript.
 */
export const THEME_LIBRARY: ThemeDefinition[] = [
  {
    id: "dark",
    name: "Dark",
    description: {
      ru: "Глубокий чёрный фон и матовое стекло. Основной вид Vessel.",
      en: "Deep black with frosted glass. The default Vessel look.",
    },
    Preview: DarkPreview,
  },
  {
    id: "light",
    name: "Light",
    description: {
      ru: "Светлые поверхности и тёмный текст для дневного света.",
      en: "Light surfaces and dark text for daytime.",
    },
    Preview: LightPreview,
  },
  {
    id: "custom",
    name: "Custom",
    description: {
      ru: "Ваши цвета, ваш фон. До трёх сохранённых палитр.",
      en: "Your colours and your wallpaper. Up to three saved palettes.",
    },
    Preview: CustomPreview,
  },
  {
    id: "industrial-press",
    name: "The Daily Edition",
    description: {
      ru: "Ночная редакция Нью-Йорка 1930-х: газетные полосы, серебро, бумага и радиоэфир.",
      en: "A 1930s New York newsroom at night: newsprint, silver, paper and radio.",
    },
    Preview: IndustrialPressPreview,
  },
];

export const SKIN_SLOTS: Record<ThemeSkinId, ThemeSlots> = {
  "industrial-press": INDUSTRIAL_PRESS_SLOTS,
};
