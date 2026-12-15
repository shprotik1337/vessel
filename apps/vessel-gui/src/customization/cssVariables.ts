import type { CustomizationConfig, BorderRadiusPreset } from "./types";
import { hexToRgba, getContrastTextColor, isLightColor } from "./colorUtils";

const THEME_VARS_STYLE_ID = "vessel-theme-vars";
const LAYOUT_VARS_STYLE_ID = "vessel-layout-vars";

function isNeutralDarkHex(hex: string): boolean {
  const clean = (hex || "").trim().replace(/^#/, "");
  if (clean.length !== 6) return false;
  const r = parseInt(clean.slice(0, 2), 16);
  const g = parseInt(clean.slice(2, 4), 16);
  const b = parseInt(clean.slice(4, 6), 16);
  if ([r, g, b].some((v) => Number.isNaN(v))) return false;
  return Math.max(r, g, b) <= 28 && Math.max(r, g, b) - Math.min(r, g, b) <= 8;
}

function getOrCreateStyleElement(id: string): HTMLStyleElement {
  let el = document.getElementById(id) as HTMLStyleElement | null;
  if (!el) {
    el = document.createElement("style");
    el.id = id;
    document.head.appendChild(el);
  }
  return el;
}

/**
 * Обновляет динамические layout-метрики (`--sidebar-width`, `--player-height`, `--safe-area-bottom`)
 * в отдельном `<style id="vessel-layout-vars">` внутри `@layer tokens` (после `vessel-theme-vars`),
 * чтобы `App.tsx` и `cssVariables.ts` не конфликтовали через inline-атрибут `style` на `:root`.
 */
export function applyLayoutMetrics(metrics: {
  sidebarWidth: number;
  playerHeight: number;
  safeAreaBottom: number;
}): void {
  if (typeof document === "undefined") return;
  const el = getOrCreateStyleElement(LAYOUT_VARS_STYLE_ID);
  el.textContent = `@layer tokens {\n  :root {\n    --sidebar-width: ${metrics.sidebarWidth}px;\n    --player-height: ${metrics.playerHeight}px;\n    --safe-area-bottom: ${metrics.safeAreaBottom}px;\n  }\n}\n`;
}

/**
 * Injects dynamic CSS variables into `<style id="vessel-theme-vars">` inside `@layer tokens`
 * so unlayered premium skin `tokens.css` override them cleanly without `!important`.
 */
export function applyThemeVariables(activeConfig: CustomizationConfig): void {
  if (typeof document === "undefined") return;
  const root = document.documentElement;
  const { theme, borderRadius, sidebar, player } = activeConfig;
  const isLight = isLightColor(theme.appBgColor);

  const effectiveAccent = isLight && isLightColor(theme.accentColor) ? "#111114" : theme.accentColor;

  root.setAttribute("data-theme-mode", isLight ? "light" : "dark");

  const decls: string[] = [];
  const setVar = (name: string, value: string) => {
    decls.push(`    ${name}: ${value};`);
  };

  setVar("color-scheme", isLight ? "light" : "dark");
  setVar("--accent", effectiveAccent);
  setVar("--accent-hover", hexToRgba(effectiveAccent, 0.85));
  setVar("--accent-glow", hexToRgba(effectiveAccent, 0.35));
  setVar("--accent-contrast-text", getContrastTextColor(effectiveAccent));
  setVar("--text", theme.textColor);
  setVar("--text2", hexToRgba(theme.textColor, 0.72));
  setVar("--text3", hexToRgba(theme.textColor, 0.48));
  setVar("--wp-blur", `${theme.wallpaperBlur}px`);
  setVar("--wp-dim", `${theme.wallpaperDim / 100}`);

  const isRowDisabled =
    theme.trackRowStyle === "none" ||
    (theme.trackRowStyle === undefined && (theme.trackRowOpacity ?? 0) === 0);
  const trowAlpha = isRowDisabled
    ? 0
    : typeof theme.trackRowOpacity === "number"
      ? Math.max(0, Math.min(1, theme.trackRowOpacity))
      : 0.08;

  setVar("--trow-bg-opacity", `${trowAlpha}`);
  const trowBg = !isRowDisabled && trowAlpha > 0 ? hexToRgba(theme.cardBgColor, trowAlpha * 0.95) : "transparent";
  const trowBorder =
    !isRowDisabled && trowAlpha > 0
      ? `1px solid ${hexToRgba(theme.textColor, Math.max(0.04, trowAlpha * 0.08))}`
      : "none";
  const trowFilter = !isRowDisabled && trowAlpha > 0 ? "blur(10px)" : "none";

  setVar("--trow-bg", trowBg);
  setVar("--trow-border", trowBorder);
  setVar("--trow-filter", trowFilter);

  const trowActiveAlpha =
    typeof theme.trackRowActiveOpacity === "number" ? Math.max(0, Math.min(1, theme.trackRowActiveOpacity)) : 0.08;
  setVar("--trow-active-opacity", `${trowActiveAlpha}`);

  const activeStyle = theme.trackRowActiveStyle || "glass";
  let activeBg = hexToRgba(theme.textColor, trowActiveAlpha);
  let activeBorder = "transparent";

  if (activeStyle === "accent") {
    activeBg = hexToRgba(theme.accentColor, trowActiveAlpha);
    activeBorder = hexToRgba(theme.accentColor, Math.min(1, trowActiveAlpha * 1.5));
  } else if (activeStyle === "dark") {
    activeBg = `rgba(0, 0, 0, ${trowActiveAlpha})`;
    activeBorder = "transparent";
  }

  setVar("--trow-now-bg", activeBg);
  setVar("--trow-now-border", activeBorder);

  const radiusMap: Record<BorderRadiusPreset, { card: string; panel: string; btn: string; player: string }> = {
    sharp: { card: "0px", panel: "0px", btn: "0px", player: "0px" },
    small: { card: "6px", panel: "8px", btn: "4px", player: "8px" },
    medium: { card: "14px", panel: "16px", btn: "8px", player: "16px" },
    round: { card: "24px", panel: "24px", btn: "9999px", player: "26px" },
  };
  const r = radiusMap[borderRadius] || radiusMap.medium;
  setVar("--radius-card", r.card);
  setVar("--radius-panel", r.panel);
  setVar("--radius-btn", r.btn);
  setVar("--radius-player", r.player);

  const isCompactRail = sidebar.variant === "compact";
  const effectiveSidebarWidth = isCompactRail ? 58 : sidebar.width || 232;
  setVar("--sidebar-width", `${effectiveSidebarWidth}px`);
  setVar("--sidebar-height", `${sidebar.height || 64}px`);

  const isProgressFill = player.style === "progress_fill";
  const playerHeight = isProgressFill ? 66 : 68;
  const safeAreaBottom = Math.max(180, playerHeight + 112);
  setVar("--player-height", `${playerHeight}px`);
  setVar("--safe-area-bottom", `${safeAreaBottom}px`);
  setVar("--player-width", `${player.widthPercent || 100}%`);

  const isGlass = Boolean(theme.glassMode);
  const glassForceVal =
    typeof theme.glassForce === "number" && !isNaN(theme.glassForce)
      ? Math.max(0, Math.min(1, theme.glassForce / 100))
      : 0.25;
  const winOpacity =
    typeof theme.windowOpacity === "number" ? theme.windowOpacity : Math.round((theme.glassOpacity ?? 0.35) * 100);
  const baseAlpha = isGlass ? Math.max(0.08, Math.min(1, winOpacity / 100)) : 1;
  // Сила стекла (glassForce) усиливает матовость и размытие поверхностей при активном glassMode
  const alpha = isGlass ? Math.max(0.08, Math.min(0.92, baseAlpha * (0.75 + glassForceVal * 0.55))) : 1;
  const surfaceAlpha = isLight ? (isGlass ? Math.max(0.55, alpha) : 1) : alpha;

  // Серый матовый glass-стиль: нейтрально-тёмный #000..#1c не даёт «чёрной дыры»,
  // а использует полупрозрачную серую базу #464646 (~20-24%), мягко пропускающую фон под собой.
  const useNeutralDarkSidebarGlass = !isLight && isGlass && isNeutralDarkHex(theme.sidebarBgColor);
  const useNeutralDarkPlayerGlass = !isLight && isGlass && isNeutralDarkHex(theme.playerBgColor);
  const darkGlassBase = "#464646";
  const darkSidebarAlpha = Math.max(0.14, Math.min(0.62, alpha * 0.62));
  const darkPlayerAlpha = Math.max(0.16, Math.min(0.68, alpha * 0.68));

  const sidebarGlassColor = useNeutralDarkSidebarGlass
    ? hexToRgba(darkGlassBase, darkSidebarAlpha)
    : hexToRgba(theme.sidebarBgColor, surfaceAlpha);
  const sidebarPanel2Color = useNeutralDarkSidebarGlass
    ? hexToRgba(darkGlassBase, Math.max(0.12, darkSidebarAlpha * 0.85))
    : hexToRgba(theme.sidebarBgColor, Math.max(0.08, surfaceAlpha * 0.85));
  const playerGlassColor = useNeutralDarkPlayerGlass
    ? hexToRgba(darkGlassBase, darkPlayerAlpha)
    : hexToRgba(theme.playerBgColor, surfaceAlpha);

  const playerBlurAlpha = isLight
    ? isGlass
      ? Math.max(0.68, surfaceAlpha)
      : 0.94
    : useNeutralDarkPlayerGlass
      ? darkPlayerAlpha
      : isGlass
        ? Math.max(0.1, Math.min(0.9, surfaceAlpha * 0.9))
        : 0.85;
  const playerBlurColor = useNeutralDarkPlayerGlass
    ? hexToRgba(darkGlassBase, playerBlurAlpha)
    : hexToRgba(theme.playerBgColor, playerBlurAlpha);

  const baseBlurPx = typeof theme.backdropBlur === "number" ? theme.backdropBlur : theme.wallpaperBlur || 16;
  const blurPx = isGlass ? Math.round(Math.max(4, Math.min(48, baseBlurPx * (0.65 + glassForceVal * 0.85)))) : 0;

  setVar("--glass-blur", `${blurPx}px`);
  setVar("--glass-blur-val", `${blurPx}px`);
  setVar("--glass-force", `${glassForceVal}`);

  setVar("--bg", theme.wallpaperData ? "transparent" : theme.appBgColor);
  setVar("--panel", sidebarGlassColor);
  setVar("--panel2", sidebarPanel2Color);
  setVar("--sidebar-bg", sidebarGlassColor);
  const sidebarFg =
    !isGlass || surfaceAlpha >= 0.72
      ? useNeutralDarkSidebarGlass
        ? theme.textColor
        : getContrastTextColor(theme.sidebarBgColor)
      : theme.textColor;
  setVar("--sidebar-icon", hexToRgba(sidebarFg, 0.55));
  setVar("--sidebar-icon-active", sidebarFg);
  setVar("--player-bg", playerGlassColor);
  setVar("--player-blur-bg", playerBlurColor);
  setVar("--panel-bg-glass", sidebarGlassColor);
  setVar("--player-bg-glass", playerBlurColor);
  setVar("--player-contrast-text", getContrastTextColor(theme.playerBgColor));
  setVar(
    "--card-bg",
    hexToRgba(theme.cardBgColor, Math.min(0.96, isLight && isGlass ? surfaceAlpha : alpha + 0.05)),
  );
  setVar(
    "--card-bg-glass",
    hexToRgba(theme.cardBgColor, Math.min(0.96, isLight && isGlass ? surfaceAlpha : alpha + 0.05)),
  );
  setVar(
    "--elev",
    isLight
      ? hexToRgba(theme.textColor, 0.045)
      : hexToRgba(theme.cardBgColor, Math.min(0.95, alpha + 0.05)),
  );
  setVar(
    "--elev2",
    isLight
      ? hexToRgba(theme.textColor, 0.08)
      : hexToRgba(theme.cardBgColor, Math.min(0.95, alpha + 0.12)),
  );
  setVar(
    "--hover",
    isLight
      ? hexToRgba(theme.textColor, 0.10)
      : hexToRgba(theme.cardBgColor, Math.min(0.95, alpha + 0.18)),
  );
  setVar("--track", hexToRgba(theme.textColor, isLight ? 0.09 : 0.14));
  setVar("--track2", hexToRgba(theme.textColor, isLight ? 0.13 : 0.20));
  setVar("--track3", hexToRgba(theme.textColor, isLight ? 0.18 : 0.26));
  setVar("--border", hexToRgba(theme.textColor, isLight ? 0.09 : 0.10));
  setVar("--border2", hexToRgba(theme.textColor, isLight ? 0.15 : 0.18));
  setVar("--border3", hexToRgba(theme.textColor, isLight ? 0.24 : 0.28));
  setVar("--glass-border", hexToRgba(theme.textColor, 0.12));
  setVar("--app-bg", theme.appBgColor);
  setVar("--titlebar-bg", "transparent");
  const waveBgAlpha = isLight ? (isGlass ? Math.max(0.86, alpha) : 1) : isGlass ? alpha : 1;
  setVar("--wave-bg-alpha", `${waveBgAlpha}`);

  // Settings modal adaptive surface tokens (respond to light/dark/custom themes & transparency)
  const sameCardAsApp = theme.cardBgColor.toLowerCase() === theme.appBgColor.toLowerCase();
  const contentAlpha = isGlass ? Math.max(0.24, Math.min(0.98, alpha + 0.12)) : 1;
  const sidebarAlpha = isGlass ? Math.max(0.22, Math.min(0.96, alpha + 0.06)) : 1;
  setVar("--sett-modal-sidebar", hexToRgba(theme.sidebarBgColor, sidebarAlpha));
  setVar("--sett-modal-content", hexToRgba(isLight ? theme.cardBgColor : theme.appBgColor, contentAlpha));
  setVar(
    "--sett-card-bg",
    sameCardAsApp
      ? hexToRgba(theme.textColor, isLight ? 0.04 : 0.055)
      : hexToRgba(theme.cardBgColor, isGlass ? Math.max(0.32, Math.min(0.94, alpha + 0.14)) : 1),
  );
  setVar("--sett-surface", hexToRgba(theme.textColor, isLight ? 0.06 : 0.07));
  setVar("--sett-surface-hover", hexToRgba(theme.textColor, isLight ? 0.10 : 0.12));
  setVar("--sett-active-pill", hexToRgba(theme.textColor, isLight ? 0.095 : 0.12));
  setVar("--sett-backdrop", isLight ? "rgba(15, 18, 25, 0.22)" : "rgba(0, 0, 0, 0.65)");
  setVar(
    "--sett-shadow",
    isLight ? "0 24px 64px rgba(0, 0, 0, 0.16)" : "0 24px 64px rgba(0, 0, 0, 0.72)",
  );
  setVar("--sett-switch-off", hexToRgba(theme.textColor, isLight ? 0.18 : 0.22));
  setVar("--sett-switch-thumb-off", isLight ? theme.cardBgColor : theme.textColor);
  setVar("--sett-switch-thumb-on", getContrastTextColor(effectiveAccent));

  // Кастомный курсор (32x32 PNG data URL) и кастомный бегунок ползунков
  const safeCursor =
    typeof theme.customCursor === "string" &&
    theme.customCursor.trim().length > 0 &&
    !theme.customCursor.includes('"') &&
    !theme.customCursor.includes(")") &&
    !theme.customCursor.includes("\n")
      ? theme.customCursor.trim()
      : null;
  if (safeCursor) {
    setVar("--custom-cursor-url", `url("${safeCursor}") 4 4, auto`);
    setVar("--custom-cursor-pointer", `url("${safeCursor}") 4 4, pointer`);
    root.classList.add("vessel-custom-cursor");
  } else {
    root.classList.remove("vessel-custom-cursor");
  }

  const safeThumb =
    typeof theme.customThumb === "string" &&
    theme.customThumb.trim().length > 0 &&
    !theme.customThumb.includes('"') &&
    !theme.customThumb.includes(")") &&
    !theme.customThumb.includes("\n")
      ? theme.customThumb.trim()
      : null;
  if (safeThumb) {
    setVar("--custom-thumb-url", `url("${safeThumb}")`);
    root.classList.add("vessel-custom-thumb");
  } else {
    root.classList.remove("vessel-custom-thumb");
  }

  const themeEl = getOrCreateStyleElement(THEME_VARS_STYLE_ID);
  themeEl.textContent = `@layer tokens {\n  :root {\n${decls.join("\n")}\n  }\n}\n`;
  // Ensure layout-vars always stays AFTER theme-vars in <head> so runtime layout overrides win
  const layoutEl = document.getElementById(LAYOUT_VARS_STYLE_ID);
  if (layoutEl && layoutEl.compareDocumentPosition(themeEl) & Node.DOCUMENT_POSITION_FOLLOWING) {
    document.head.appendChild(layoutEl);
  }
}
