import type {
  CustomizationConfig,
  BorderRadiusPreset,
  ComponentStyle,
  FullscreenLayoutMode,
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

function clampFinite(value: unknown, min: number, max: number, fallback: number): number {
  return typeof value === "number" && Number.isFinite(value)
    ? Math.max(min, Math.min(max, value))
    : fallback;
}

export function sanitizePersistedAssetUrl(raw: unknown): string | null {
  if (typeof raw !== "string" || raw.length > 524_288) return null;
  if (raw.trim().toLowerCase().startsWith("blob:")) return null;
  return resolveArtworkUrl(raw) ?? null;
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
    ? rawSidebar.horizontalNavButtons
        .filter((b): b is string => typeof b === "string" && b.length <= 32)
        .slice(0, 16)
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
  const validFullscreenModes: readonly FullscreenLayoutMode[] = [
    "cover_only",
    "cover_and_lyrics",
    "lyrics_only",
  ];
  const fullscreenLayoutMode: FullscreenLayoutMode =
    typeof rawPlayer?.fullscreenLayoutMode === "string" &&
    (validFullscreenModes as readonly string[]).includes(rawPlayer.fullscreenLayoutMode)
      ? (rawPlayer.fullscreenLayoutMode as FullscreenLayoutMode)
      : "cover_and_lyrics";
  const defaultLyricsProvider = "Vessel" as const;
  const miniPlayerBg = "theme" as const;
  const miniPlayerShape = "default" as const;

  const defaultOrder = ["wave", "recommendations", "mixes", "explore", "library"];
  let blockOrder: string[] = [];
  if (Array.isArray(rawHome?.blockOrder)) {
    blockOrder = rawHome.blockOrder
      .filter((b): b is string => typeof b === "string" && b.length <= 32)
      .slice(0, 20);
  } else {
    blockOrder = [...defaultOrder];
  }

  const hiddenBlocks = Array.isArray(rawHome?.hiddenBlocks)
    ? rawHome.hiddenBlocks
        .filter((b): b is string => typeof b === "string" && b.length <= 32)
        .slice(0, 20)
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
    gridColumns.recent = Math.round(clampFinite(rawGridColumns.recent, 1, 8, gridColumns.recent));
    gridColumns.playlists = Math.round(clampFinite(rawGridColumns.playlists, 1, 8, gridColumns.playlists));
    gridColumns.library = Math.round(clampFinite(rawGridColumns.library, 1, 4, gridColumns.library));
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
          x: clampFinite(item.x, -4000, 4000, 0),
          y: clampFinite(item.y, -4000, 12000, 0),
          w:
            typeof item.w === "number" && Number.isFinite(item.w)
              ? Math.max(120, Math.min(4000, item.w))
              : typeof item.w === "string" && item.w.length <= 16
                ? item.w
                : "100%",
          h:
            typeof item.h === "number" && Number.isFinite(item.h)
              ? Math.max(40, Math.min(4000, item.h))
              : typeof item.h === "string" && item.h.length <= 16
                ? item.h
                : undefined,
          widthPreset,
          offsetX: clampFinite(item.offsetX, -2000, 2000, 0),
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
    ...(typeof rawTheme?.secondaryColor === "string"
      ? { secondaryColor: sanitizeHexColor(rawTheme.secondaryColor, "#000000") }
      : {}),
    appBgColor: sanitizeHexColor(rawTheme?.appBgColor, "#000000"),
    sidebarBgColor: sanitizeHexColor(rawTheme?.sidebarBgColor, "#000000"),
    playerBgColor: sanitizeHexColor(rawTheme?.playerBgColor, "#000000"),
    cardBgColor: sanitizeHexColor(rawTheme?.cardBgColor, "#000000"),
    textColor: sanitizeHexColor(rawTheme?.textColor, "#ffffff"),
    wallpaperData: sanitizePersistedAssetUrl(rawTheme?.wallpaperData),
    wallpaperBlur: clampFinite(rawTheme?.wallpaperBlur, 0, 40, 0),
    wallpaperDim: clampFinite(rawTheme?.wallpaperDim, 0, 90, 0),
    glassMode: rawTheme?.glassMode !== undefined ? Boolean(rawTheme.glassMode) : true,
    glassOpacity: clampFinite(rawTheme?.glassOpacity, 0.1, 0.95, 0.35),
    trackRowOpacity: clampFinite(rawTheme?.trackRowOpacity, 0, 1, 0),
    trackRowStyle: rawTheme?.trackRowStyle === "glass" ? "glass" : "none",
    trackRowActiveOpacity: clampFinite(rawTheme?.trackRowActiveOpacity, 0, 1, 0.08),
    trackRowActiveStyle: (rawTheme?.trackRowActiveStyle === "accent" || rawTheme?.trackRowActiveStyle === "dark")
      ? rawTheme.trackRowActiveStyle
      : "glass",
    ambientMode: "dynamic",
    windowOpacity: clampFinite(rawTheme?.windowOpacity, 0, 100, 35),
    glassForce: clampFinite(rawTheme?.glassForce, 0, 100, 55),
    backdropBlur: clampFinite(rawTheme?.backdropBlur, 0, 40, 10),
    customTrackArt: sanitizePersistedAssetUrl(rawTheme?.customTrackArt),
    customTrackArtMode:
      rawTheme?.customTrackArtMode === "missing_only" ? "missing_only" : "always",
    customCursor: sanitizePersistedAssetUrl(rawTheme?.customCursor),
    customCursorSourceUrl: sanitizePersistedAssetUrl(rawTheme?.customCursorSourceUrl),
    customThumb: sanitizePersistedAssetUrl(rawTheme?.customThumb),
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
          url: sanitizePersistedAssetUrl(item.url) ?? "",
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
      fullscreenLayoutMode,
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
    ...(obj.wallpaperData !== undefined
      ? { wallpaperData: sanitizePersistedAssetUrl(obj.wallpaperData) }
      : {}),
    ...(typeof obj.wallpaperBlur === "number" && Number.isFinite(obj.wallpaperBlur)
      ? { wallpaperBlur: Math.max(0, Math.min(40, obj.wallpaperBlur)) }
      : {}),
    ...(typeof obj.wallpaperDim === "number" && Number.isFinite(obj.wallpaperDim)
      ? { wallpaperDim: Math.max(0, Math.min(90, obj.wallpaperDim)) }
      : {}),
    borderRadius,
    ...(ambientMode ? { ambientMode } : {}),
    ...(obj.customTrackArt !== undefined
      ? { customTrackArt: sanitizePersistedAssetUrl(obj.customTrackArt) }
      : {}),
  };
}

export function sanitizeUserPresets(raw: unknown): (ThemePreset | null)[] {
  if (!Array.isArray(raw)) return [null, null, null];
  const slots: (ThemePreset | null)[] = [null, null, null];
  for (let i = 0; i < 3; i++) {
    const preset = sanitizeThemePreset(raw[i]);
    // TOML strips null keys on save; restore absent device/art fields to explicit null
    // so applying a saved user preset without wallpaper/custom art clears prior values.
    slots[i] = preset
      ? {
          ...preset,
          wallpaperData: preset.wallpaperData ?? null,
          customTrackArt: preset.customTrackArt ?? null,
        }
      : null;
  }
  return slots;
}
