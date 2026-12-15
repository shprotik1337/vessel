import type { ComponentType } from "react";
import type { Lang } from "../i18n";
import type { ThemeColors } from "../customization/types";
import type { ThemeId } from "./ids";
import type { ThemeSlotProps } from "./slots";

export type { ThemeId, ThemeSkinId } from "./ids";

/** Палитра, которую рисует превью карточки Custom. */
export type PreviewPalette = Pick<
  ThemeColors,
  "accentColor" | "appBgColor" | "sidebarBgColor" | "playerBgColor" | "cardBgColor" | "textColor"
> & { wallpaperData?: string | null };

export interface ThemePreviewProps {
  lang: Lang;
  customPalette: PreviewPalette;
}

/** Компоненты, которые скин вставляет в отведённые места экранов. */
export type ThemeSlots = {
  [K in keyof ThemeSlotProps]?: ComponentType<ThemeSlotProps[K]>;
};

export type ThemeTier = "base" | "premium";

export interface ThemeDefinition {
  id: ThemeId;
  name: string;
  description: Record<Lang, string>;
  Preview: ComponentType<ThemePreviewProps>;
  tier?: ThemeTier;
  /** Ключ косметического права в AccountEntitlements для будущей подписки Vessel Pro. */
  entitlementKey?: string;
  /** Временно открыто бесплатно для всех пользователей. */
  freeDuringBeta?: boolean;
}
