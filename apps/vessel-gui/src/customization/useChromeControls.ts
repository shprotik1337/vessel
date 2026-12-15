import { useMemo } from "react";
import type {
  BorderRadiusPreset,
  ComponentStyle,
  CustomizationConfig,
  ThemeColors,
} from "./types";

type ConfigUpdater = (updater: (prev: CustomizationConfig) => CustomizationConfig) => void;

export function useChromeControls({
  persistConfig,
}: {
  persistConfig: ConfigUpdater;
}) {
  return useMemo(() => {
    const updateThemeDirectly = (partial: Partial<ThemeColors>) => {
      persistConfig((prev) => ({
        ...prev,
        theme: { ...prev.theme, ...partial },
      }));
    };

    const setSidebarPosition = (pos: "left" | "right" | "top" | "bottom") => {
      persistConfig((prev) => ({
        ...prev,
        sidebar: { ...prev.sidebar, position: pos },
      }));
    };

    const setSidebarStyle = (style: ComponentStyle) => {
      persistConfig((prev) => ({
        ...prev,
        sidebar: { ...prev.sidebar, style },
      }));
    };

    const setSidebarWidth = (width: number) => {
      const clamped = Math.max(160, Math.min(360, Math.round(width)));
      persistConfig((prev) => ({
        ...prev,
        sidebar: { ...prev.sidebar, width: clamped },
      }));
    };

    const setSidebarHeight = (height: number) => {
      const clamped = Math.max(50, Math.min(130, Math.round(height)));
      persistConfig((prev) => ({
        ...prev,
        sidebar: { ...prev.sidebar, height: clamped },
      }));
    };

    const setSidebarTopVariant = (variant: "compact" | "full") => {
      persistConfig((prev) => ({
        ...prev,
        sidebar: { ...prev.sidebar, topVariant: variant },
      }));
    };

    const setSidebarVariant = (variant: "standard" | "compact") => {
      persistConfig((prev) => ({
        ...prev,
        sidebar: { ...prev.sidebar, variant },
      }));
    };

    const setSidebarAutoHide = (autoHide: boolean) => {
      persistConfig((prev) => ({
        ...prev,
        sidebar: { ...prev.sidebar, autoHide },
      }));
    };

    const setPlayerPosition = (pos: "bottom" | "top" | "left" | "right") => {
      const normalized: "bottom" | "top" = pos === "top" ? "top" : "bottom";
      persistConfig((prev) => ({
        ...prev,
        player: { ...prev.player, position: normalized },
      }));
    };

    const setPlayerStyle = (style: ComponentStyle) => {
      persistConfig((prev) => ({
        ...prev,
        player: { ...prev.player, style },
      }));
    };

    const setPlayerHeight = (height: number) => {
      const clamped = Math.max(68, Math.min(120, Math.round(height)));
      persistConfig((prev) => ({
        ...prev,
        player: { ...prev.player, height: clamped },
      }));
    };

    const setPlayerWidthPercent = (widthPercent: number) => {
      const clamped = Math.max(50, Math.min(100, Math.round(widthPercent)));
      persistConfig((prev) => ({
        ...prev,
        player: { ...prev.player, widthPercent: clamped },
      }));
    };

    const setPlayerOptions = (options: { largeIcons?: boolean; hideDetails?: boolean }) => {
      persistConfig((prev) => ({
        ...prev,
        player: {
          ...prev.player,
          ...(options.largeIcons !== undefined ? { largeIcons: options.largeIcons } : {}),
          ...(options.hideDetails !== undefined ? { hideDetails: options.hideDetails } : {}),
        },
      }));
    };

    const setQueuePosition = (pos: "right" | "left" | "bottom") => {
      persistConfig((prev) => ({
        ...prev,
        player: { ...prev.player, queuePosition: pos },
      }));
    };

    const setShowMiniPlayer = (show: boolean) => {
      persistConfig((prev) => ({
        ...prev,
        player: { ...prev.player, showMiniPlayer: show },
      }));
    };

    const setFullscreenFollowTrack = (follow: boolean) => {
      persistConfig((prev) => ({
        ...prev,
        player: { ...prev.player, fullscreenFollowTrack: follow },
      }));
    };

    const setFullscreenLyricsPosition = (pos: "right" | "left") => {
      persistConfig((prev) => ({
        ...prev,
        player: { ...prev.player, fullscreenLyricsPosition: pos },
      }));
    };

    const setDefaultLyricsProvider = (provider: string) => {
      persistConfig((prev) => ({
        ...prev,
        player: { ...prev.player, defaultLyricsProvider: provider },
      }));
    };

    const setMiniPlayerPreset = (preset: "default" | "compact" | "minimal" | "expanded") => {
      persistConfig((prev) => ({
        ...prev,
        player: { ...prev.player, miniPlayerPreset: preset },
      }));
    };

    const setMiniPlayerBg = (bg: "blur" | "solid" | "theme" | "artwork" | "dominant" | "dense_glass") => {
      persistConfig((prev) => ({
        ...prev,
        player: { ...prev.player, miniPlayerBg: bg },
      }));
    };

    const setMiniPlayerShape = (shape: "default" | "capsule") => {
      persistConfig((prev) => ({
        ...prev,
        player: { ...prev.player, miniPlayerShape: shape },
      }));
    };

    const setHorizontalNavButtons = (buttons: string[]) => {
      persistConfig((prev) => ({
        ...prev,
        sidebar: { ...prev.sidebar, horizontalNavButtons: buttons },
      }));
    };

    const setBorderRadius = (preset: BorderRadiusPreset) => {
      persistConfig((prev) => ({
        ...prev,
        borderRadius: preset,
      }));
    };

    return {
      updateThemeDirectly,
      setSidebarPosition,
      setSidebarStyle,
      setSidebarWidth,
      setSidebarHeight,
      setSidebarTopVariant,
      setSidebarVariant,
      setSidebarAutoHide,
      setPlayerPosition,
      setPlayerStyle,
      setPlayerHeight,
      setPlayerWidthPercent,
      setPlayerOptions,
      setQueuePosition,
      setShowMiniPlayer,
      setFullscreenFollowTrack,
      setFullscreenLyricsPosition,
      setDefaultLyricsProvider,
      setMiniPlayerPreset,
      setMiniPlayerBg,
      setMiniPlayerShape,
      setHorizontalNavButtons,
      setBorderRadius,
    };
  }, [persistConfig]);
}
