import { useMemo, useRef } from "react";
import type {
  BlockAlign,
  BlockCanvasPos,
  BlockWidth,
  BorderRadiusPreset,
  ComponentStyle,
  CustomizationConfig,
  ThemeColors,
} from "./types";
import {
  applyAddBlock,
  applyAddSection,
  applyDeleteBlock,
  applyJoinBlockWithRowAbove,
  applyMoveBlock,
  applyMoveBlockRow,
  applyMovePanel,
  applyRemoveSection,
  applyReorderBlocks,
  applyResetSectionOffsets,
  applySeparateBlockToNewRow,
  applySetBlockAlign,
  applySetBlockCanvasPos,
  applySetBlockGridColumns,
  applySetBlockWidth,
  applyShiftBlockInRow,
  applyToggleBlockVisibility,
  applyToggleSectionLayoutMode,
} from "./layoutTransforms";

type ConfigUpdater = (updater: (prev: CustomizationConfig) => CustomizationConfig) => void;

export function useChromeControls({
  activeConfig,
  updateDraft,
  persistOrDraft,
}: {
  activeConfig: CustomizationConfig;
  updateDraft: ConfigUpdater;
  persistOrDraft: ConfigUpdater;
}) {
  const sidebarPositionRef = useRef(activeConfig.sidebar.position);
  sidebarPositionRef.current = activeConfig.sidebar.position;

  return useMemo(() => {
  const updateThemeDirectly = (partial: Partial<ThemeColors>) => {
    persistOrDraft((prev) => ({
      ...prev,
      theme: { ...prev.theme, ...partial },
    }));
  };

  const setSidebarPosition = (pos: "left" | "right" | "top" | "bottom") => {
    persistOrDraft((prev) => ({
      ...prev,
      sidebar: { ...prev.sidebar, position: pos },
    }));
  };

  const setSidebarStyle = (style: ComponentStyle) => {
    persistOrDraft((prev) => ({
      ...prev,
      sidebar: { ...prev.sidebar, style },
    }));
  };

  const setSidebarWidth = (width: number) => {
    const clamped = Math.max(160, Math.min(360, Math.round(width)));
    persistOrDraft((prev) => ({
      ...prev,
      sidebar: { ...prev.sidebar, width: clamped },
    }));
  };

  const setSidebarHeight = (height: number) => {
    const clamped = Math.max(50, Math.min(130, Math.round(height)));
    persistOrDraft((prev) => ({
      ...prev,
      sidebar: { ...prev.sidebar, height: clamped },
    }));
  };

  const setSidebarTopVariant = (variant: "compact" | "full") => {
    persistOrDraft((prev) => ({
      ...prev,
      sidebar: { ...prev.sidebar, topVariant: variant },
    }));
  };

  const setSidebarVariant = (variant: "standard" | "compact") => {
    persistOrDraft((prev) => ({
      ...prev,
      sidebar: { ...prev.sidebar, variant },
    }));
  };

  const setSidebarAutoHide = (autoHide: boolean) => {
    persistOrDraft((prev) => ({
      ...prev,
      sidebar: { ...prev.sidebar, autoHide },
    }));
  };

  const setPlayerPosition = (pos: "bottom" | "top" | "left" | "right") => {
    const normalized: "bottom" | "top" = pos === "top" ? "top" : "bottom";
    persistOrDraft((prev) => ({
      ...prev,
      player: { ...prev.player, position: normalized },
    }));
  };

  const setPlayerStyle = (style: ComponentStyle) => {
    persistOrDraft((prev) => ({
      ...prev,
      player: { ...prev.player, style },
    }));
  };

  const setPlayerHeight = (height: number) => {
    const clamped = Math.max(68, Math.min(120, Math.round(height)));
    persistOrDraft((prev) => ({
      ...prev,
      player: { ...prev.player, height: clamped },
    }));
  };

  const setPlayerWidthPercent = (widthPercent: number) => {
    const clamped = Math.max(50, Math.min(100, Math.round(widthPercent)));
    persistOrDraft((prev) => ({
      ...prev,
      player: { ...prev.player, widthPercent: clamped },
    }));
  };

  const setPlayerOptions = (options: { largeIcons?: boolean; hideDetails?: boolean }) => {
    persistOrDraft((prev) => ({
      ...prev,
      player: {
        ...prev.player,
        ...(options.largeIcons !== undefined ? { largeIcons: options.largeIcons } : {}),
        ...(options.hideDetails !== undefined ? { hideDetails: options.hideDetails } : {}),
      },
    }));
  };

  const setQueuePosition = (pos: "right" | "left" | "bottom") => {
    persistOrDraft((prev) => ({
      ...prev,
      player: { ...prev.player, queuePosition: pos },
    }));
  };

  const setShowMiniPlayer = (show: boolean) => {
    persistOrDraft((prev) => ({
      ...prev,
      player: { ...prev.player, showMiniPlayer: show },
    }));
  };

  const setFullscreenFollowTrack = (follow: boolean) => {
    persistOrDraft((prev) => ({
      ...prev,
      player: { ...prev.player, fullscreenFollowTrack: follow },
    }));
  };

  const setFullscreenLyricsPosition = (pos: "right" | "left") => {
    persistOrDraft((prev) => ({
      ...prev,
      player: { ...prev.player, fullscreenLyricsPosition: pos },
    }));
  };

  const setDefaultLyricsProvider = (provider: string) => {
    persistOrDraft((prev) => ({
      ...prev,
      player: { ...prev.player, defaultLyricsProvider: provider },
    }));
  };

  const setMiniPlayerPreset = (preset: "default" | "compact" | "minimal" | "expanded") => {
    persistOrDraft((prev) => ({
      ...prev,
      player: { ...prev.player, miniPlayerPreset: preset },
    }));
  };

  const setMiniPlayerBg = (bg: "blur" | "solid" | "theme" | "artwork" | "dominant" | "dense_glass") => {
    persistOrDraft((prev) => ({
      ...prev,
      player: { ...prev.player, miniPlayerBg: bg },
    }));
  };

  const setMiniPlayerShape = (shape: "default" | "capsule") => {
    persistOrDraft((prev) => ({
      ...prev,
      player: { ...prev.player, miniPlayerShape: shape },
    }));
  };

  const setHorizontalNavButtons = (buttons: string[]) => {
    persistOrDraft((prev) => ({
      ...prev,
      sidebar: { ...prev.sidebar, horizontalNavButtons: buttons },
    }));
  };

  const setBorderRadius = (preset: BorderRadiusPreset) => {
    persistOrDraft((prev) => ({
      ...prev,
      borderRadius: preset,
    }));
  };

  const setBlockWidth = (id: string, width: BlockWidth) => {
    persistOrDraft((prev) => applySetBlockWidth(prev, id, width));
  };

  const setBlockCanvasPos = (id: string, pos: Partial<BlockCanvasPos>) => {
    persistOrDraft((prev) => applySetBlockCanvasPos(prev, id, pos));
  };

  const toggleSectionLayoutMode = (rowIndex: number) => {
    persistOrDraft((prev) => applyToggleSectionLayoutMode(prev, rowIndex));
  };

  const resetSectionOffsets = (rowIndex: number) => {
    persistOrDraft((prev) => applyResetSectionOffsets(prev, rowIndex));
  };

  const toggleSidebarPosition = () => {
    const current = sidebarPositionRef.current;
    const next =
      current === "left" ? "right" : current === "right" ? "top" : current === "top" ? "bottom" : "left";
    setSidebarPosition(next);
  };

  const moveBlock = (id: string, direction: "up" | "down") => {
    updateDraft((prev) => applyMoveBlock(prev, id, direction));
  };

  const reorderBlocks = (sourceId: string, targetId: string) => {
    if (sourceId === targetId) return;
    updateDraft((prev) => applyReorderBlocks(prev, sourceId, targetId));
  };

  const toggleBlockVisibility = (id: string) => {
    updateDraft((prev) => applyToggleBlockVisibility(prev, id));
  };

  const moveBlockRow = (id: string, direction: "up" | "down") => {
    persistOrDraft((prev) => applyMoveBlockRow(prev, id, direction));
  };

  const shiftBlockInRow = (id: string, direction: "left" | "right") => {
    persistOrDraft((prev) => applyShiftBlockInRow(prev, id, direction));
  };

  const setBlockAlign = (id: string, align: BlockAlign) => {
    persistOrDraft((prev) => applySetBlockAlign(prev, id, align));
  };

  const separateBlockToNewRow = (id: string) => {
    persistOrDraft((prev) => applySeparateBlockToNewRow(prev, id));
  };

  const joinBlockWithRowAbove = (id: string) => {
    persistOrDraft((prev) => applyJoinBlockWithRowAbove(prev, id));
  };

  const addSection = () => {
    persistOrDraft(applyAddSection);
  };

  const removeSection = (sectionIndex: number) => {
    persistOrDraft((prev) => applyRemoveSection(prev, sectionIndex));
  };

  const movePanel = (panelId: string, targetSectionIndex: number, targetSlotIndex?: number) => {
    persistOrDraft((prev) => applyMovePanel(prev, panelId, targetSectionIndex, targetSlotIndex));
  };

  const deleteBlock = (id: string) => {
    persistOrDraft((prev) => applyDeleteBlock(prev, id));
  };

  const addBlock = (id: string, targetSectionIndex?: number) => {
    persistOrDraft((prev) => applyAddBlock(prev, id, targetSectionIndex));
  };

  const setBlockGridColumns = (id: string, cols: number) => {
    updateDraft((prev) => applySetBlockGridColumns(prev, id, cols));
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
    setBlockWidth,
    setBlockCanvasPos,
    toggleSectionLayoutMode,
    resetSectionOffsets,
    toggleSidebarPosition,
    moveBlock,
    reorderBlocks,
    toggleBlockVisibility,
    moveBlockRow,
    shiftBlockInRow,
    setBlockAlign,
    separateBlockToNewRow,
    joinBlockWithRowAbove,
    addSection,
    removeSection,
    movePanel,
    deleteBlock,
    addBlock,
    setBlockGridColumns,
  };
  }, [persistOrDraft, updateDraft]);
}
