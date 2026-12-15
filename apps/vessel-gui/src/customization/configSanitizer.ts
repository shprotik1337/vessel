import type {
  CustomizationConfig,
  BorderRadiusPreset,
  ComponentStyle,
  BlockWidth,
  BlockAlign,
  BlockCanvasPos,
  ThemeColors,
  ThemePreset,
} from "./types";
import { DEFAULT_CUSTOMIZATION } from "./defaults.ts";
import { sanitizeHexColor } from "./colorUtils.ts";
import { resolveArtworkUrl } from "../lib/utils.ts";
import { isThemeSkinId } from "../themes/ids.ts";

function isForbiddenProtoKey(key: string): boolean {
  return key === "__proto__" || key === "constructor" || key === "prototype";
}

export function hasLegacyCustomizationFields(raw: any): boolean {
  if (!raw || typeof raw !== "object") return false;
  return (
    raw.player?.miniPlayerShape === "capsule" ||
    (raw.player?.miniPlayerPreset && raw.player.miniPlayerPreset !== "default") ||
    raw.player?.hideDetails === true ||
    (typeof raw.player?.widthPercent === "number" && raw.player.widthPercent !== 100) ||
    (raw.player?.queuePosition && raw.player.queuePosition !== "right") ||
    raw.player?.fullscreenFollowTrack === false ||
    (raw.player?.fullscreenLyricsPosition && raw.player.fullscreenLyricsPosition !== "right") ||
    raw.sidebar?.style === "floating" ||
    (raw.sidebar?.variant && raw.sidebar.variant !== "compact") ||
    (raw.borderRadius && raw.borderRadius !== "medium")
  );
}

export function sanitizeConfig(raw: any): CustomizationConfig {
  if (!raw || typeof raw !== "object") {
    return JSON.parse(JSON.stringify(DEFAULT_CUSTOMIZATION));
  }

  // Удалённые опции кастомизации принудительно мигрируем к актуальным дефолтам,
  // чтобы старые конфиги не ломали UI (в т.ч. бывший плеер-пилюля miniPlayerShape: "capsule").
  const borderRadius: BorderRadiusPreset = "medium";

  const validPositions = ["left", "right", "top", "bottom"] as const;
  const sidebarPos = validPositions.includes(raw.sidebar?.position)
    ? raw.sidebar.position
    : "left";
  const rawSidebarStyle = raw.sidebar?.style === "floating" ? "island" : raw.sidebar?.style;
  const validSidebarStyles: ComponentStyle[] = ["dock", "compact", "round", "island"];
  const sidebarStyle: ComponentStyle = validSidebarStyles.includes(rawSidebarStyle)
    ? rawSidebarStyle
    : "dock";
  const sidebarAutoHide = Boolean(raw.sidebar?.autoHide);
  const sidebarWidth =
    typeof raw.sidebar?.width === "number" && !isNaN(raw.sidebar.width)
      ? Math.max(58, Math.min(360, raw.sidebar.width))
      : 68;
  const sidebarHeight = 58;
  const sidebarCollapsed = false;
  const horizontalNavButtons = Array.isArray(raw.sidebar?.horizontalNavButtons)
    ? raw.sidebar.horizontalNavButtons.filter((b: any) => typeof b === "string")
    : ["player", "home", "wave", "search", "favorites", "playlists", "recent", "queue"];

  const validPlayerPositions = ["bottom", "top"] as const;
  const playerPos = validPlayerPositions.includes(raw.player?.position)
    ? raw.player.position
    : "bottom";
  const validPlayerStyles: ComponentStyle[] = ["dock", "floating", "progress_fill"];
  const playerStyle: ComponentStyle = validPlayerStyles.includes(raw.player?.style)
    ? raw.player.style
    : "progress_fill";
  const playerHeight =
    typeof raw.player?.height === "number" && !isNaN(raw.player.height) && raw.player.height >= 58 && raw.player.height <= 120
      ? raw.player.height
      : 68;
  const playerWidthPercent = 100;
  const playerLargeIcons = false;
  const playerHideDetails = false;
  const queuePosition = "right" as const;
  const miniPlayerPreset = "default" as const;
  const showMiniPlayer = true;
  const fullscreenFollowTrack = true;
  const fullscreenLyricsPosition = "right" as const;
  const defaultLyricsProvider = "Vessel" as const;
  const miniPlayerBg = "theme" as const;
  const miniPlayerShape = "default" as const;

  const defaultOrder = ["wave", "recommendations", "mixes", "explore", "library"];
  let blockOrder: string[] = [];
  if (Array.isArray(raw.home?.blockOrder)) {
    blockOrder = raw.home.blockOrder.filter((b: any) => typeof b === "string");
  } else {
    blockOrder = [...defaultOrder];
  }

  const hiddenBlocks = Array.isArray(raw.home?.hiddenBlocks)
    ? raw.home.hiddenBlocks.filter((b: any) => typeof b === "string")
    : [];

  const validWidths: BlockWidth[] = ["third", "half", "two-thirds", "full"];
  const blockWidths: Record<string, BlockWidth> = {
    wave: "full",
    recommendations: "full",
    mixes: "full",
    explore: "full",
    library: "full",
    header: "full",
    recent: "full",
    playlists: "full",
  };
  if (typeof raw.home?.blockWidths === "object" && raw.home.blockWidths !== null) {
    for (const [k, v] of Object.entries(raw.home.blockWidths)) {
      if (!isForbiddenProtoKey(k) && typeof v === "string" && validWidths.includes(v as BlockWidth)) {
        blockWidths[k] = v as BlockWidth;
      }
    }
  }

  const gridColumns = {
    recommendations: 5,
    mixes: 4,
    explore: 4,
    library: 1,
    recent: 4,
    playlists: 3,
  };
  if (typeof raw.home?.gridColumns === "object" && raw.home?.gridColumns !== null) {
    if (typeof raw.home.gridColumns.recent === "number") gridColumns.recent = raw.home.gridColumns.recent;
    if (typeof raw.home.gridColumns.playlists === "number") gridColumns.playlists = raw.home.gridColumns.playlists;
    if (typeof raw.home.gridColumns.library === "number") gridColumns.library = raw.home.gridColumns.library;
  }

  const sidebarTopVariant = "compact" as const;
  const sidebarVariant = "compact" as const;

  const defaultCanvasPositions: Record<string, BlockCanvasPos> = {
    header: { x: 0, y: 0, w: "100%", widthPreset: "full", offsetX: 0 },
    wave: { x: 0, y: 72, w: "100%", widthPreset: "full", offsetX: 0 },
    playlists: { x: 0, y: 264, w: 576, widthPreset: "half", offsetX: 0 },
    recent: { x: 0, y: 264, w: 576, widthPreset: "half", offsetX: 0 },
    library: { x: 0, y: 552, w: "100%", widthPreset: "full", offsetX: 0 },
  };

  const canvasPositions: Record<string, BlockCanvasPos> = { ...defaultCanvasPositions };
  if (typeof raw.home?.canvasPositions === "object" && raw.home?.canvasPositions !== null) {
    for (const [k, v] of Object.entries(raw.home.canvasPositions)) {
      if (!isForbiddenProtoKey(k) && typeof v === "object" && v !== null) {
        const item = v as any;
        canvasPositions[k] = {
          x: typeof item.x === "number" ? item.x : 0,
          y: typeof item.y === "number" ? item.y : 0,
          w: typeof item.w === "number" || typeof item.w === "string" ? item.w : "100%",
          h: typeof item.h === "number" || typeof item.h === "string" ? item.h : undefined,
          widthPreset: item.widthPreset,
          offsetX: typeof item.offsetX === "number" ? item.offsetX : 0,
        };
      }
    }
  }

  let freeLayoutSections: number[] = [];
  if (Array.isArray(raw.home?.freeLayoutSections)) {
    freeLayoutSections = raw.home.freeLayoutSections.filter((i: any) => typeof i === "number");
  }

  const validThemeModes = ["system", "light", "dark", "custom"] as const;
  const themeMode = validThemeModes.includes(raw.theme?.themeMode)
    ? raw.theme.themeMode
    : (raw.theme?.appBgColor && raw.theme.appBgColor.toLowerCase() !== "#000000" ? "custom" : "dark");

  const theme: ThemeColors = {
    themeMode,
    skin: isThemeSkinId(raw.theme?.skin) ? raw.theme.skin : null,
    accentColor: sanitizeHexColor(raw.theme?.accentColor, "#ffffff"),
    appBgColor: sanitizeHexColor(raw.theme?.appBgColor, "#000000"),
    sidebarBgColor: sanitizeHexColor(raw.theme?.sidebarBgColor, "#000000"),
    playerBgColor: sanitizeHexColor(raw.theme?.playerBgColor, "#000000"),
    cardBgColor: sanitizeHexColor(raw.theme?.cardBgColor, "#000000"),
    textColor: sanitizeHexColor(raw.theme?.textColor, "#ffffff"),
    wallpaperData:
      typeof raw.theme?.wallpaperData === "string"
        ? (resolveArtworkUrl(raw.theme.wallpaperData) ?? null)
        : null,
    wallpaperBlur: typeof raw.theme?.wallpaperBlur === "number" && Number.isFinite(raw.theme.wallpaperBlur)
      ? Math.max(0, Math.min(40, raw.theme.wallpaperBlur))
      : 0,
    wallpaperDim: typeof raw.theme?.wallpaperDim === "number" && Number.isFinite(raw.theme.wallpaperDim)
      ? Math.max(0, Math.min(90, raw.theme.wallpaperDim))
      : 0,
    glassMode: raw.theme?.glassMode !== undefined ? Boolean(raw.theme.glassMode) : true,
    glassOpacity: typeof raw.theme?.glassOpacity === "number" && Number.isFinite(raw.theme.glassOpacity)
      ? Math.max(0.1, Math.min(0.95, raw.theme.glassOpacity))
      : 0.35,
    trackRowOpacity: typeof raw.theme?.trackRowOpacity === "number" ? Math.max(0, Math.min(1, raw.theme.trackRowOpacity)) : 0,
    trackRowStyle: raw.theme?.trackRowStyle === "glass" ? "glass" : "none",
    trackRowActiveOpacity: typeof raw.theme?.trackRowActiveOpacity === "number" ? Math.max(0, Math.min(1, raw.theme.trackRowActiveOpacity)) : 0.08,
    trackRowActiveStyle: (raw.theme?.trackRowActiveStyle === "accent" || raw.theme?.trackRowActiveStyle === "dark")
      ? raw.theme.trackRowActiveStyle
      : "glass",
    ambientMode: "dynamic",
    windowOpacity: typeof raw.theme?.windowOpacity === "number" ? Math.max(0, Math.min(100, raw.theme.windowOpacity)) : 35,
    glassForce: typeof raw.theme?.glassForce === "number" ? Math.max(0, Math.min(100, raw.theme.glassForce)) : 55,
    backdropBlur: typeof raw.theme?.backdropBlur === "number" ? Math.max(0, Math.min(40, raw.theme.backdropBlur)) : 10,
    customTrackArt:
      typeof raw.theme?.customTrackArt === "string"
        ? (resolveArtworkUrl(raw.theme.customTrackArt) ?? null)
        : null,
    customTrackArtMode:
      raw.theme?.customTrackArtMode === "missing_only" ? "missing_only" : "always",
    customCursor:
      typeof raw.theme?.customCursor === "string" &&
      (raw.theme.customCursor.startsWith("data:image/") || Boolean(resolveArtworkUrl(raw.theme.customCursor)))
        ? raw.theme.customCursor
        : null,
    customCursorSourceUrl:
      typeof raw.theme?.customCursorSourceUrl === "string"
        ? (resolveArtworkUrl(raw.theme.customCursorSourceUrl) ?? null)
        : null,
    customThumb:
      typeof raw.theme?.customThumb === "string"
        ? (resolveArtworkUrl(raw.theme.customThumb) ?? null)
        : null,
  };

  const validAligns: BlockAlign[] = ["left", "center", "right"];
  const blockAligns: Record<string, BlockAlign> = {
    header: "left",
    wave: "left",
    playlists: "left",
    recent: "left",
    library: "left",
  };
  if (typeof raw.home?.blockAligns === "object" && raw.home.blockAligns !== null) {
    for (const [k, v] of Object.entries(raw.home.blockAligns)) {
      if (!isForbiddenProtoKey(k) && typeof v === "string" && validAligns.includes(v as BlockAlign)) {
        blockAligns[k] = v as BlockAlign;
      }
    }
  }

  // Row lines (sections): string[][]
  let rows: string[][] = [];
  if (Array.isArray(raw.home?.rows) && raw.home.rows.length > 0) {
    rows = raw.home.rows.map((r: any) =>
      Array.isArray(r) ? r.filter((b: any) => typeof b === "string") : []
    );
  }
  if (rows.length === 0) {
    rows = [
      ["header"],
      ["wave"],
      ["playlists", "recent"],
      ["library"],
      [],
    ];
  }
  const existingInRows = new Set(rows.flat());
  for (const b of blockOrder) {
    if (!existingInRows.has(b) && !hiddenBlocks.includes(b)) {
      const emptyIdx = rows.findIndex((r) => r.length === 0);
      if (emptyIdx !== -1) {
        rows[emptyIdx].push(b);
      } else {
        rows.push([b]);
      }
      existingInRows.add(b);
    }
  }

  return {
    borderRadius,
    sidebar: {
      position: sidebarPos,
      style: sidebarStyle,
      width: sidebarWidth,
      height: sidebarHeight,
      collapsed: sidebarCollapsed,
      topVariant: sidebarTopVariant,
      variant: sidebarVariant,
      horizontalNavButtons,
      autoHide: sidebarAutoHide,
    },
    player: {
      position: playerPos,
      style: playerStyle,
      height: playerHeight,
      widthPercent: playerWidthPercent,
      largeIcons: playerLargeIcons,
      hideDetails: playerHideDetails,
      showMiniPlayer,
      queuePosition,
      fullscreenFollowTrack,
      fullscreenLyricsPosition,
      defaultLyricsProvider,
      miniPlayerPreset,
      miniPlayerBg,
      miniPlayerShape,
    },
    home: {
      blockOrder,
      hiddenBlocks,
      blockWidths,
      blockAligns,
      rows,
      gridColumns,
      canvasPositions,
      freeLayoutSections,
    },
    theme,
    imageLibrary: Array.isArray(raw.imageLibrary)
      ? raw.imageLibrary
          .filter((item: any) => item && typeof item.id === "string" && typeof item.url === "string")
          .map((item: any) => ({
            id: item.id,
            url: resolveArtworkUrl(item.url) ?? "",
            name: typeof item.name === "string" ? item.name : "Изображение",
            kind: item.kind === "gif" ? ("gif" as const) : ("image" as const),
          }))
          .filter((item: any) => Boolean(item.url))
      : [],
  };
}

export function sanitizeThemePreset(raw: any): ThemePreset | null {
  if (!raw || typeof raw !== "object") return null;

  const validThemeModes = ["system", "light", "dark", "custom"] as const;
  const themeMode = validThemeModes.includes(raw.themeMode) ? raw.themeMode : undefined;
  const validRadii: BorderRadiusPreset[] = ["sharp", "small", "medium", "round"];
  const borderRadius = validRadii.includes(raw.borderRadius) ? raw.borderRadius : "medium";
  const validAmbient = ["off", "dynamic", "theme"] as const;
  const ambientMode = validAmbient.includes(raw.ambientMode) ? raw.ambientMode : undefined;

  const safeId =
    typeof raw.id === "string" && raw.id.trim()
      ? raw.id.trim().slice(0, 64)
      : "user_slot";
  const safeName =
    typeof raw.name === "string" && raw.name.trim()
      ? raw.name.trim().slice(0, 64)
      : "Пользовательский пресет";
  const safeDesc =
    typeof raw.desc === "string"
      ? raw.desc.trim().slice(0, 120)
      : "";

  return {
    id: safeId,
    name: safeName,
    desc: safeDesc,
    ...(themeMode ? { themeMode } : {}),
    accentColor: sanitizeHexColor(raw.accentColor, "#ffffff"),
    ...(typeof raw.secondaryColor === "string"
      ? { secondaryColor: sanitizeHexColor(raw.secondaryColor, "#888888") }
      : {}),
    appBgColor: sanitizeHexColor(raw.appBgColor, "#000000"),
    sidebarBgColor: sanitizeHexColor(raw.sidebarBgColor, "#000000"),
    playerBgColor: sanitizeHexColor(raw.playerBgColor, "#000000"),
    cardBgColor: sanitizeHexColor(raw.cardBgColor, "#000000"),
    textColor: sanitizeHexColor(raw.textColor, "#ffffff"),
    glassMode: raw.glassMode !== undefined ? Boolean(raw.glassMode) : true,
    glassOpacity:
      typeof raw.glassOpacity === "number" && Number.isFinite(raw.glassOpacity)
        ? Math.max(0.1, Math.min(0.95, raw.glassOpacity))
        : 0.35,
    ...(typeof raw.windowOpacity === "number" && Number.isFinite(raw.windowOpacity)
      ? { windowOpacity: Math.max(0, Math.min(100, raw.windowOpacity)) }
      : {}),
    ...(typeof raw.glassForce === "number" && Number.isFinite(raw.glassForce)
      ? { glassForce: Math.max(0, Math.min(100, raw.glassForce)) }
      : {}),
    ...(typeof raw.backdropBlur === "number" && Number.isFinite(raw.backdropBlur)
      ? { backdropBlur: Math.max(0, Math.min(40, raw.backdropBlur)) }
      : {}),
    wallpaperData:
      typeof raw.wallpaperData === "string"
        ? (resolveArtworkUrl(raw.wallpaperData) ?? null)
        : null,
    ...(typeof raw.wallpaperBlur === "number" && Number.isFinite(raw.wallpaperBlur)
      ? { wallpaperBlur: Math.max(0, Math.min(40, raw.wallpaperBlur)) }
      : {}),
    ...(typeof raw.wallpaperDim === "number" && Number.isFinite(raw.wallpaperDim)
      ? { wallpaperDim: Math.max(0, Math.min(90, raw.wallpaperDim)) }
      : {}),
    borderRadius,
    ...(ambientMode ? { ambientMode } : {}),
    customTrackArt:
      typeof raw.customTrackArt === "string"
        ? (resolveArtworkUrl(raw.customTrackArt) ?? null)
        : null,
  };
}

export function sanitizeUserPresets(raw: any): (ThemePreset | null)[] {
  if (!Array.isArray(raw)) return [null, null, null];
  const slots: (ThemePreset | null)[] = [null, null, null];
  for (let i = 0; i < 3; i++) {
    slots[i] = sanitizeThemePreset(raw[i]);
  }
  return slots;
}
