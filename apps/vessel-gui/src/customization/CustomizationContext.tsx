import { createContext, useContext, useState, useEffect, useRef, type ReactNode } from "react";
import type {
  CustomizationConfig,
  ThemePreset,
  CustomizationContextType,
} from "./types";
import { STORAGE_KEY } from "./defaults";
import { sanitizeConfig } from "./configSanitizer";
import { applyThemeVariables } from "./cssVariables";
import * as api from "../api/commands";
import {
  notifySettingsDirty,
  readInitialCustomization,
  readInitialUserPresets,
  resolveActiveConfig,
  useCustomizationSync,
} from "./useCustomizationSync";
import { useChromeControls } from "./useChromeControls";
import { useThemePresets } from "./useThemePresets";

// Re-export all types, utilities, constants, and themes for complete backward compatibility
export * from "./types";
export * from "./colorUtils";
export * from "./builtinThemes";
export * from "./defaults";
export * from "./configSanitizer";
export * from "./cssVariables";

export let globalDraggingPanelId: string | null = null;
export function setGlobalDraggingPanelId(id: string | null) {
  globalDraggingPanelId = id;
}

export let globalDragStartX: number | null = null;
export function setGlobalDragStartX(x: number | null) {
  globalDragStartX = x;
}

const CustomizationContext = createContext<CustomizationContextType | null>(null);

export function CustomizationProvider({ children }: { children: ReactNode }) {
  const [savedConfig, setSavedConfig] = useState<CustomizationConfig>(readInitialCustomization);
  const [draftConfig, setDraftConfig] = useState<CustomizationConfig>(() => sanitizeConfig(savedConfig));
  const [isEditMode, setIsEditMode] = useState(false);
  const [activeDragTarget, setActiveDragTarget] = useState<"sidebar" | "player" | null>(null);
  const [activeDropZone, setActiveDropZone] = useState<"left" | "right" | "top" | "bottom" | null>(null);
  const [isAddModalOpen, setIsAddModalOpen] = useState(false);

  // User preset slots (up to 3 slots)
  const [userPresets, setUserPresets] = useState<(ThemePreset | null)[]>(readInitialUserPresets);

  // Queue drawer state
  const [isQueueOpen, setIsQueueOpen] = useState(false);
  const toggleQueue = () => setIsQueueOpen((prev) => !prev);

  // Fullscreen theme preview state
  const [previewPreset, setPreviewPreset] = useState<ThemePreset | null>(null);
  const [prePreviewConfig, setPrePreviewConfig] = useState<CustomizationConfig | null>(null);
  const loadGenRef = useRef(0);

  const { systemPrefersDark } = useCustomizationSync({
    loadGenRef,
    setSavedConfig,
    setDraftConfig,
    setUserPresets,
    setIsEditMode,
    setPreviewPreset,
    setPrePreviewConfig,
  });

  const rawActiveConfig = sanitizeConfig(isEditMode ? draftConfig : savedConfig);
  const activeConfig = resolveActiveConfig(rawActiveConfig, systemPrefersDark);

  // Dynamically inject CSS variables into document.documentElement
  useEffect(() => {
    applyThemeVariables(activeConfig);
  }, [activeConfig]);

  const enterEditMode = () => {
    setDraftConfig(JSON.parse(JSON.stringify(savedConfig)));
    setIsEditMode(true);
  };

  const saveEditMode = () => {
    setSavedConfig(draftConfig);
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(draftConfig));
    } catch (e) {
      console.error("Failed to save customization config to localStorage", e);
    }
    void api.saveCustomization(draftConfig, userPresets).catch(() => {});
    setIsEditMode(false);
  };

  const cancelEditMode = () => {
    setDraftConfig(JSON.parse(JSON.stringify(savedConfig)));
    setIsEditMode(false);
  };

  const updateDraft = (updater: (prev: CustomizationConfig) => CustomizationConfig) => {
    setDraftConfig((prev) => sanitizeConfig(updater(prev)));
  };

  const persistOrDraft = (updater: (prev: CustomizationConfig) => CustomizationConfig) => {
    if (isEditMode) {
      updateDraft(updater);
    } else {
      setSavedConfig((prev) => {
        const next = sanitizeConfig(updater(prev));
        try {
          localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
        } catch {}
        void api.saveCustomization(next, userPresets).catch(() => {});
        notifySettingsDirty();
        return next;
      });
      setDraftConfig((prev) => sanitizeConfig(updater(prev)));
    }
  };

  const chrome = useChromeControls({
    activeConfig,
    updateDraft,
    persistOrDraft,
  });

  const presets = useThemePresets({
    savedConfig,
    setSavedConfig,
    setDraftConfig,
    setIsEditMode,
    activeConfig,
    userPresets,
    setUserPresets,
    previewPreset,
    setPreviewPreset,
    prePreviewConfig,
    setPrePreviewConfig,
    systemPrefersDark,
    updateThemeDirectly: chrome.updateThemeDirectly,
    setBorderRadius: chrome.setBorderRadius,
  });

  return (
    <CustomizationContext.Provider
      value={{
        config: activeConfig,
        isEditMode,
        enterEditMode,
        saveEditMode,
        cancelEditMode,
        updateDraft,
        ...chrome,
        isQueueOpen,
        setIsQueueOpen,
        toggleQueue,
        previewPreset,
        ...presets,
        userPresets,
        isAddModalOpen,
        setIsAddModalOpen,
        activeDragTarget,
        setActiveDragTarget,
        activeDropZone,
        setActiveDropZone,
      }}
    >
      {children}
    </CustomizationContext.Provider>
  );
}

export function useCustomization() {
  const ctx = useContext(CustomizationContext);
  if (!ctx) {
    throw new Error("useCustomization must be used within CustomizationProvider");
  }
  return ctx;
}
