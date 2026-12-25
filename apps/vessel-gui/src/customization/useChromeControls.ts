import { useMemo } from "react";
import type {
  ComponentStyle,
  CustomizationConfig,
  FullscreenLayoutMode,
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

    const setFullscreenLayoutMode = (fullscreenLayoutMode: FullscreenLayoutMode) => {
      persistConfig((prev) => ({
        ...prev,
        player: { ...prev.player, fullscreenLayoutMode },
      }));
    };

    return {
      updateThemeDirectly,
      setSidebarPosition,
      setSidebarStyle,
      setSidebarAutoHide,
      setPlayerPosition,
      setPlayerStyle,
      setFullscreenLayoutMode,
    };
  }, [persistConfig]);
}
