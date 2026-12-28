import type { ThemeSkinId } from "./ids";
import type { SkinPalette } from "./skins";
import type { ThemeDefinition, ThemeSlots } from "./types";

/**
 * Публичная (OSS) заглушка премиум-тем.
 * В официальных релизных сборках вместо неё подключается приватный пакет
 * `src/themes/premium/index.ts` через alias `@vessel-premium-themes`.
 */
export const PREMIUM_THEME_DEFINITIONS: ThemeDefinition[] = [];

export const PREMIUM_SKIN_PALETTES: Partial<Record<ThemeSkinId, SkinPalette>> = {};

export async function loadPremiumSkin(_skin: ThemeSkinId): Promise<ThemeSlots | undefined> {
  return undefined;
}
