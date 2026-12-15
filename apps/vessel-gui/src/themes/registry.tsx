import type { ThemeSkinId } from "./ids";
import type { ThemeDefinition, ThemeSlots } from "./types";
import { CustomPreview, DarkPreview, LightPreview } from "./previews/PalettePreviews";
import { INDUSTRIAL_PRESS_SLOTS } from "./industrial-press";
import { IndustrialPressPreview } from "./industrial-press/Preview";
import { FRUTIGER_AERO_SLOTS } from "./frutiger-aero";
import { FrutigerAeroPreview } from "./frutiger-aero/Preview";
import { OPIUM_ARCHIVE_SLOTS } from "./opium-archive";
import { OpiumArchivePreview } from "./opium-archive/Preview";
import { SUGAR_KITTY_SLOTS } from "./sugar-kitty";
import { SugarKittyPreview } from "./sugar-kitty/Preview";

/**
 * Библиотека тем в порядке показа. Новая тема добавляется так: идентификатор в
 * ids.ts, палитра в skins.ts, слоты в SKIN_SLOTS и карточка здесь. Полноту
 * первых трёх проверяет TypeScript.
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
  {
    id: "industrial-press",
    name: "The Daily Edition",
    tier: "premium",
    entitlementKey: "theme.industrial_press",
    freeDuringBeta: true,
    description: {
      ru: "Ночная редакция Нью-Йорка 1930-х: газетные полосы, серебро, бумага и радиоэфир.",
      en: "A 1930s New York newsroom at night: newsprint, silver, paper and radio.",
    },
    Preview: IndustrialPressPreview,
  },
  {
    id: "frutiger-aero",
    name: "Frutiger Aero",
    tier: "premium",
    entitlementKey: "theme.frutiger_aero",
    freeDuringBeta: true,
    description: {
      ru: "Светлое будущее из 2007-го: стекло, глянец, небо, трава и вода.",
      en: "The bright future as seen from 2007: glass, gloss, sky, grass and water.",
    },
    Preview: FrutigerAeroPreview,
  },
  {
    id: "opium-archive",
    name: "Opium Archive",
    tier: "premium",
    entitlementKey: "theme.opium_archive",
    freeDuringBeta: true,
    description: {
      ru: "Мрачный архив: туман, вороны, черепа, дым и шпили чёрного собора.",
      en: "A grim archive: fog, ravens, skulls, smoke and the spires of a black cathedral.",
    },
    Preview: OpiumArchivePreview,
  },
  {
    id: "sugar-kitty",
    name: "Sugar Kitty",
    tier: "premium",
    entitlementKey: "theme.sugar_kitty",
    freeDuringBeta: true,
    description: {
      ru: "Ночная кондитерская: глазурь, бантики, сладости и розовый неон.",
      en: "A candy shop at night: icing, bows, sweets and pink neon.",
    },
    Preview: SugarKittyPreview,
  },
];

export const PREMIUM_THEMES: ThemeDefinition[] = THEME_LIBRARY.filter(
  (theme) => theme.tier === "premium",
);

export const SKIN_SLOTS: Record<ThemeSkinId, ThemeSlots> = {
  "industrial-press": INDUSTRIAL_PRESS_SLOTS,
  "frutiger-aero": FRUTIGER_AERO_SLOTS,
  "opium-archive": OPIUM_ARCHIVE_SLOTS,
  "sugar-kitty": SUGAR_KITTY_SLOTS,
};
