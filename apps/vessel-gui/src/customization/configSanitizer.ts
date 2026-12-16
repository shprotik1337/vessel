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

type RawRecord = Record<string, unknown>;

function asRecord(value: unknown): RawRecord | null {
  return value && typeof value === "object" && !Array.isArray(value)
    ? (value as RawRecord)
    : null;
}

function isForbiddenProtoKey(key: string): boolean {
  return key === "__proto__" || key === "constructor" || key === "prototype";
}

export function hasLegacyCustomizationFields(raw: unknown): boolean {
  const obj = asRecord(raw);
  if (!obj) return false;
  const player = asRecord(obj.player);
  const sidebar = asRecord(obj.sidebar);
  return Boolean(
    player?.miniPlayerShape === "capsule" ||
    (player?.miniPlayerPreset && player.miniPlayerPreset !== "default") ||
    player?.hideDetails === true ||
    (typeof player?.widthPercent === "number" && player.widthPercent !== 100) ||
    (player?.queuePosition && player.queuePosition !== "right") ||
    player?.fullscreenFollowTrack === false ||
    (player?.fullscreenLyricsPosition && player.fullscreenLyricsPosition !== "right") ||
    sidebar?.style === "floating" ||
    (sidebar?.variant && sidebar.variant !== "compact") ||
    (obj.borderRadius && obj.borderRadius !== "medium")
  );
}

export function sanitizeConfig(raw: unknown): CustomizationConfig {
  const obj = asRecord(raw);
  if (!obj) {
    return JSON.parse(JSON.stringify(DEFAULT_CUSTOMIZATION));
  }
  const rawSidebar = asRecord(obj.sidebar);
  const rawPlayer = asRecord(obj.player);
  const rawHome = asRecord(obj.home);
  const rawTheme = asRecord(obj.theme);

  // Удалённые опции кастомизации принудительно мигрируем к актуальным дефолтам,
  // чтобы старые конфиги не ломали UI (в т.ч. бывший плеер-пилюля miniPlayerShape: "capsule").
  const borderRadius: BorderRadiusPreset = "medium";

  const validPositions = ["left", "right", "top", "bottom"] as const;
  const sidebarPos =
    typeof rawSidebar?.position === "string" &&
    (validPositions as readonly string[]).includes(rawSidebar.position)
      ? (rawSidebar.position as (typeof validPositions)[number])
      : "left";
  const rawSidebarStyle = rawSidebar?.style === "floating" ? "island" : rawSidebar?.style;
  const validSidebarStyles: ComponentStyle[] = ["dock", "compact", "round", "island"];
  const sidebarStyle: ComponentStyle =
    typeof rawSidebarStyle === "string" && validSidebarStyles.includes(rawSidebarStyle as ComponentStyle)
      ? (rawSidebarStyle as ComponentStyle)
      : "dock";
  const sidebarAutoHide = Boolean(rawSidebar?.autoHide);
  const sidebarWidth =
    typeof rawSidebar?.width === "number" && !isNaN(rawSidebar.width)
      ? Math.max(58, Math.min(360, rawSidebar.width))
      : 68;
  const sidebarHeight = 58;
  const sidebarCollapsed = false;
  const horizontalNavButtons = Array.isArray(rawSidebar?.horizontalNavButtons)
    ? rawSidebar.horizontalNavButtons.filter((b): b is string => typeof b === "string")
    : ["player", "home", "wave", "search", "favorites", "playlists", "recent", "queue"];

  const validPlayerPositions = ["bottom", "top"] as const;
  const playerPos =
    typeof rawPlayer?.position === "string" &&
    (validPlayerPositions as readonly string[]).includes(rawPlayer.position)
      ? (rawPlayer.position as (typeof validPlayerPositions)[number])
      : "bottom";
  const validPlayerStyles: ComponentStyle[] = ["dock", "floating", "progress_fill"];
  const playerStyle: ComponentStyle =
    typeof rawPlayer?.style === "string" && validPlayerStyles.includes(rawPlayer.style as ComponentStyle)
      ? (rawPlayer.style as ComponentStyle)
      : "progress_fill";
  const playerHeight =
    typeof rawPlayer?.height === "number" && !isNaN(rawPlayer.height) && rawPlayer.height >= 58 && rawPlayer.height <= 120
      ? rawPlayer.height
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
  if (Array.isArray(rawHome?.blockOrder)) {
    blockOrder = rawHome.blockOrder.filter((b): b is string => typeof b === "string");
  } else {
    blockOrder = [...defaultOrder];
  }

  const hiddenBlocks = Array.isArray(rawHome?.hiddenBlocks)
    ? rawHome.hiddenBlocks.filter((b): b is string => typeof b === "string")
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
  const rawBlockWidths = asRecord(rawHome?.blockWidths);
  if (rawBlockWidths) {
    for (const [k, v] of Object.entries(rawBlockWidths)) {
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
  const rawGridColumns = asRecord(rawHome?.gridColumns);
  if (rawGridColumns) {
    if (typeof rawGridColumns.recent === "number") gridColumns.recent = rawGridColumns.recent;
    if (typeof rawGridColumns.playlists === "number") gridColumns.playlists = rawGridColumns.playlists;
    if (typeof rawGridColumns.library === "number") gridColumns.library = rawGridColumns.library;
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
  const rawCanvasPositions = asRecord(rawHome?.canvasPositions);
  if (rawCanvasPositions) {
    for (const [k, v] of Object.entries(rawCanvasPositions)) {
      const item = asRecord(v);
      if (!isForbiddenProtoKey(k) && item) {
        const wp = item.widthPreset;
        const widthPreset =
          typeof wp === "string" && validWidths.includes(wp as BlockWidth)
            ? (wp as BlockWidth)
            : undefined;
        canvasPositions[k] = {
          x: typeof item.x === "number" ? item.x : 0,
          y: typeof item.y === "number" ? item.y : 0,
          w: typeof item.w === "number" || typeof item.w === "string" ? item.w : "100%",
          h: typeof item.h === "number" || typeof item.h === "string" ? item.h : undefined,
          widthPreset,
          offsetX: typeof item.offsetX === "number" ? item.offsetX : 0,
        };
      }
    }
  }

  let freeLayoutSections: number[] = [];
  if (Array.isArray(rawHome?.freeLayoutSections)) {
    freeLayoutSections = rawHome.freeLayoutSections.filter((i): i is number => typeof i === "number");
  }

  const validThemeModes = ["system", "light", "dark", "custom"] as const;
  const rawAppBg = typeof rawTheme?.appBgColor === "string" ? rawTheme.appBgColor : undefined;
  const themeMode =
    typeof rawTheme?.themeMode === "string" &&
    (validThemeModes as readonly string[]).includes(rawTheme.themeMode)
      ? (rawTheme.themeMode as (typeof validThemeModes)[number])
      : (rawAppBg && rawAppBg.toLowerCase() !== "#000000" ? "custom" : "dark");

  const theme: ThemeColors = {
    themeMode,
    skin: isThemeSkinId(rawTheme?.skin) ? rawTheme.skin : null,
    accentColor: sanitizeHexColor(rawTheme?.accentColor, "#ffffff"),
    appBgColor: sanitizeHexColor(rawTheme?.appBgColor, "#000000"),
    sidebarBgColor: sanitizeHexColor(rawTheme?.sidebarBgColor, "#000000"),
    playerBgColor: sanitizeHexColor(rawTheme?.playerBgColor, "#000000"),
    cardBgColor: sanitizeHexColor(rawTheme?.cardBgColor, "#000000"),
    textColor: sanitizeHexColor(rawTheme?.textColor, "#ffffff"),
    wallpaperData:
      typeof rawTheme?.wallpaperData === "string"
        ? (resolveArtworkUrl(rawTheme.wallpaperData) ?? null)
        : null,
    wallpaperBlur: typeof rawTheme?.wallpaperBlur === "number" && Number.isFinite(rawTheme.wallpaperBlur)
      ? Math.max(0, Math.min(40, rawTheme.wallpaperBlur))
      : 0,
    wallpaperDim: typeof rawTheme?.wallpaperDim === "number" && Number.isFinite(rawTheme.wallpaperDim)
      ? Math.max(0, Math.min(90, rawTheme.wallpaperDim))
      : 0,
    glassMode: rawTheme?.glassMode !== undefined ? Boolean(rawTheme.glassMode) : true,
    glassOpacity: typeof rawTheme?.glassOpacity === "number" && Number.isFinite(rawTheme.glassOpacity)
      ? Math.max(0.1, Math.min(0.95, rawTheme.glassOpacity))
      : 0.35,
    trackRowOpacity: typeof rawTheme?.trackRowOpacity === "number" ? Math.max(0, Math.min(1, rawTheme.trackRowOpacity)) : 0,
    trackRowStyle: rawTheme?.trackRowStyle === "glass" ? "glass" : "none",
    trackRowActiveOpacity: typeof rawTheme?.trackRowActiveOpacity === "number" ? Math.max(0, Math.min(1, rawTheme.trackRowActiveOpacity)) : 0.08,
    trackRowActiveStyle: (rawTheme?.trackRowActiveStyle === "accent" || rawTheme?.trackRowActiveStyle === "dark")
      ? rawTheme.trackRowActiveStyle
      : "glass",
    ambientMode: "dynamic",
    windowOpacity: typeof rawTheme?.windowOpacity === "number" ? Math.max(0, Math.min(100, rawTheme.windowOpacity)) : 35,
    glassForce: typeof rawTheme?.glassForce === "number" ? Math.max(0, Math.min(100, rawTheme.glassForce)) : 55,
    backdropBlur: typeof rawTheme?.backdropBlur === "number" ? Math.max(0, Math.min(40, rawTheme.backdropBlur)) : 10,
    customTrackArt:
      typeof rawTheme?.customTrackArt === "string"
        ? (resolveArtworkUrl(rawTheme.customTrackArt) ?? null)
        : null,
    customTrackArtMode:
      rawTheme?.customTrackArtMode === "missing_only" ? "missing_only" : "always",
    customCursor:
      typeof rawTheme?.customCursor === "string" &&
      (rawTheme.customCursor.startsWith("data:image/") || Boolean(resolveArtworkUrl(rawTheme.customCursor)))
        ? rawTheme.customCursor
        : null,
    customCursorSourceUrl:
      typeof rawTheme?.customCursorSourceUrl === "string"
        ? (resolveArtworkUrl(rawTheme.customCursorSourceUrl) ?? null)
        : null,
    customThumb:
      typeof rawTheme?.customThumb === "string"
        ? (resolveArtworkUrl(rawTheme.customThumb) ?? null)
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
  const rawBlockAligns = asRecord(rawHome?.blockAligns);
  if (rawBlockAligns) {
    for (const [k, v] of Object.entries(rawBlockAligns)) {
      if (!isForbiddenProtoKey(k) && typeof v === "string" && validAligns.includes(v as BlockAlign)) {
        blockAligns[k] = v as BlockAlign;
      }
    }
  }

  // Row lines (sections): string[][]
  let rows: string[][] = [];
  if (Array.isArray(rawHome?.rows) && rawHome.rows.length > 0) {
    rows = rawHome.rows.map((r: unknown) =>
      Array.isArray(r) ? r.filter((b): b is string => typeof b === "string") : []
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

  const imageLibrary = Array.isArray(obj.imageLibrary)
    ? obj.imageLibrary
        .map((entry: unknown) => asRecord(entry))
        .filter((item): item is RawRecord => Boolean(item && typeof item.id === "string" && typeof item.url === "string"))
        .map((item) => ({
          id: item.id as string,
          url: resolveArtworkUrl(item.url as string) ?? "",
          name: typeof item.name === "string" ? item.name : "Изображение",
          kind: item.kind === "gif" ? ("gif" as const) : ("image" as const),
        }))
        .filter((item) => Boolean(item.url))
    : [];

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
    imageLibrary,
  };
}

export function sanitizeThemePreset(raw: unknown): ThemePreset | null {
  const obj = asRecord(raw);
  if (!obj) return null;

  const validThemeModes = ["system", "light", "dark", "custom"] as const;
  const themeMode =
    typeof obj.themeMode === "string" && (validThemeModes as readonly string[]).includes(obj.themeMode)
      ? (obj.themeMode as (typeof validThemeModes)[number])
      : undefined;
  const validRadii: BorderRadiusPreset[] = ["sharp", "small", "medium", "round"];
  const borderRadius: BorderRadiusPreset =
    typeof obj.borderRadius === "string" && validRadii.includes(obj.borderRadius as BorderRadiusPreset)
      ? (obj.borderRadius as BorderRadiusPreset)
      : "medium";
  const validAmbient = ["off", "dynamic", "theme"] as const;
  const ambientMode =
    typeof obj.ambientMode === "string" && (validAmbient as readonly string[]).includes(obj.ambientMode)
      ? (obj.ambientMode as (typeof validAmbient)[number])
      : undefined;

  const safeId =
    typeof obj.id === "string" && obj.id.trim()
      ? obj.id.trim().slice(0, 64)
      : "user_slot";
  const safeName =
    typeof obj.name === "string" && obj.name.trim()
      ? obj.name.trim().slice(0, 64)
      : "Пользовательский пресет";
  const safeDesc =
    typeof obj.desc === "string"
      ? obj.desc.trim().slice(0, 120)
      : "";

  return {
    id: safeId,
    name: safeName,
    desc: safeDesc,
    ...(themeMode ? { themeMode } : {}),
    accentColor: sanitizeHexColor(obj.accentColor, "#ffffff"),
    ...(typeof obj.secondaryColor === "string"
      ? { secondaryColor: sanitizeHexColor(obj.secondaryColor, "#888888") }
      : {}),
    appBgColor: sanitizeHexColor(obj.appBgColor, "#000000"),
    sidebarBgColor: sanitizeHexColor(obj.sidebarBgColor, "#000000"),
    playerBgColor: sanitizeHexColor(obj.playerBgColor, "#000000"),
    cardBgColor: sanitizeHexColor(obj.cardBgColor, "#000000"),
    textColor: sanitizeHexColor(obj.textColor, "#ffffff"),
    glassMode: obj.glassMode !== undefined ? Boolean(obj.glassMode) : true,
    glassOpacity:
      typeof obj.glassOpacity === "number" && Number.isFinite(obj.glassOpacity)
        ? Math.max(0.1, Math.min(0.95, obj.glassOpacity))
        : 0.35,
    ...(typeof obj.windowOpacity === "number" && Number.isFinite(obj.windowOpacity)
      ? { windowOpacity: Math.max(0, Math.min(100, obj.windowOpacity)) }
      : {}),
    ...(typeof obj.glassForce === "number" && Number.isFinite(obj.glassForce)
      ? { glassForce: Math.max(0, Math.min(100, obj.glassForce)) }
      : {}),
    ...(typeof obj.backdropBlur === "number" && Number.isFinite(obj.backdropBlur)
      ? { backdropBlur: Math.max(0, Math.min(40, obj.backdropBlur)) }
      : {}),
    wallpaperData:
      typeof obj.wallpaperData === "string"
        ? (resolveArtworkUrl(obj.wallpaperData) ?? null)
        : null,
    ...(typeof obj.wallpaperBlur === "number" && Number.isFinite(obj.wallpaperBlur)
      ? { wallpaperBlur: Math.max(0, Math.min(40, obj.wallpaperBlur)) }
      : {}),
    ...(typeof obj.wallpaperDim === "number" && Number.isFinite(obj.wallpaperDim)
      ? { wallpaperDim: Math.max(0, Math.min(90, obj.wallpaperDim)) }
      : {}),
    borderRadius,
    ...(ambientMode ? { ambientMode } : {}),
    customTrackArt:
      typeof obj.customTrackArt === "string"
        ? (resolveArtworkUrl(obj.customTrackArt) ?? null)
        : null,
  };
}

export function sanitizeUserPresets(raw: unknown): (ThemePreset | null)[] {
  if (!Array.isArray(raw)) return [null, null, null];
  const slots: (ThemePreset | null)[] = [null, null, null];
  for (let i = 0; i < 3; i++) {
    slots[i] = sanitizeThemePreset(raw[i]);
  }
  return slots;
}
