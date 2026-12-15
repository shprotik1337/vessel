import {
  createContext,
  useCallback,
  useContext,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import type {
  CustomizationConfig,
  ThemePreset,
  CustomizationContextType,
} from "./types";
import { STORAGE_KEY } from "./defaults";
import { sanitizeConfig } from "./configSanitizer";
import { applyThemeVariables } from "./cssVariables";
import { isLightColor } from "./colorUtils";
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
import type { ThemeId } from "../themes/ids";
import { applySkinAttribute } from "../themes/skins";

// Re-export all types, utilities, constants, and themes for complete backward compatibility
export * from "./types";
export * from "./colorUtils";
export * from "./builtinThemes";
export * from "./defaults";
export * from "./configSanitizer";
export * from "./cssVariables";
export * from "./savedPresets";

export let globalDraggingPanelId: string | null = null;
export function setGlobalDraggingPanelId(id: string | null) {
  globalDraggingPanelId = id;
}

export let globalDragStartX: number | null = null;
export function setGlobalDragStartX(x: number | null) {
  globalDragStartX = x;
}

const CustomizationContext = createContext<CustomizationContextType | null>(null);

import { QueueDrawerProvider } from "./QueueDrawerContext";

export function CustomizationProvider({ children }: { children: ReactNode }) {
  const [savedConfig, setSavedConfig] = useState<CustomizationConfig>(readInitialCustomization);
  const [draftConfig, setDraftConfig] = useState<CustomizationConfig>(() => sanitizeConfig(savedConfig));
  const [isEditMode, setIsEditMode] = useState(false);

  const savedConfigRef = useRef(savedConfig);
  savedConfigRef.current = savedConfig;
  const draftConfigRef = useRef(draftConfig);
  draftConfigRef.current = draftConfig;
  const [activeDragTarget, setActiveDragTarget] = useState<"sidebar" | "player" | null>(null);
  const [activeDropZone, setActiveDropZone] = useState<"left" | "right" | "top" | "bottom" | null>(null);
  const [isAddModalOpen, setIsAddModalOpen] = useState(false);

  // User preset slots (up to 3 slots)
  const [userPresets, setUserPresets] = useState<(ThemePreset | null)[]>(readInitialUserPresets);
  const userPresetsRef = useRef(userPresets);
  userPresetsRef.current = userPresets;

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

  const rawActiveConfig = useMemo(
    () => sanitizeConfig(isEditMode ? draftConfig : savedConfig),
    [isEditMode, draftConfig, savedConfig],
  );
  const activeConfig = useMemo(
    () => resolveActiveConfig(rawActiveConfig, systemPrefersDark),
    [rawActiveConfig, systemPrefersDark],
  );

  const savedTheme = rawActiveConfig.theme;
  const activeThemeId: ThemeId =
    savedTheme.skin ??
    (savedTheme.themeMode === "custom"
      ? "custom"
      : isLightColor(activeConfig.theme.appBgColor) ? "light" : "dark");

  // Переменные палитры и стили скина меняются вместе и до отрисовки кадра
  useLayoutEffect(() => {
    applyThemeVariables(activeConfig);
    applySkinAttribute(activeConfig.theme.skin);
  }, [activeConfig]);

  const enterEditMode = useCallback(() => {
    setDraftConfig(JSON.parse(JSON.stringify(savedConfigRef.current)));
    setIsEditMode(true);
  }, []);

  const saveEditMode = useCallback(() => {
    const draft = draftConfigRef.current;
    setSavedConfig(draft);
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(draft));
    } catch (e) {
      console.error("Failed to save customization config to localStorage", e);
    }
    void api.saveCustomization(draft, userPresetsRef.current).catch(() => {});
    setIsEditMode(false);
  }, []);

  const cancelEditMode = useCallback(() => {
    setDraftConfig(JSON.parse(JSON.stringify(savedConfigRef.current)));
    setIsEditMode(false);
  }, []);

  const updateDraft = useCallback((updater: (prev: CustomizationConfig) => CustomizationConfig) => {
    setDraftConfig((prev) => sanitizeConfig(updater(prev)));
  }, []);

  const persistOrDraft = useCallback(
    (updater: (prev: CustomizationConfig) => CustomizationConfig) => {
      if (isEditMode) {
        updateDraft(updater);
      } else {
        const next = sanitizeConfig(updater(savedConfigRef.current));
        savedConfigRef.current = next;
        setSavedConfig(next);
        setDraftConfig(next);
        try {
          localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
        } catch {}
        void api.saveCustomization(next, userPresetsRef.current).catch(() => {});
        notifySettingsDirty();
      }
    },
    [isEditMode, updateDraft],
  );

  const replaceConfig = useCallback((nextRaw: CustomizationConfig, persist = true) => {
    const next = sanitizeConfig(nextRaw);
    savedConfigRef.current = next;
    draftConfigRef.current = next;
    setSavedConfig(next);
    setDraftConfig(next);
    setIsEditMode(false);
    if (persist) {
      try {
        localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
      } catch {}
      void api.saveCustomization(next, userPresetsRef.current).catch(() => {});
      notifySettingsDirty();
    }
  }, []);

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

  const contextValue = useMemo(
    () => ({
      config: activeConfig,
      savedConfig: rawActiveConfig,
      savedTheme,
      activeThemeId,
      isEditMode,
      enterEditMode,
      saveEditMode,
      cancelEditMode,
      updateDraft,
      replaceConfig,
      ...chrome,
      previewPreset,
      ...presets,
      userPresets,
      isAddModalOpen,
      setIsAddModalOpen,
      activeDragTarget,
      setActiveDragTarget,
      activeDropZone,
      setActiveDropZone,
    }),
    [
      activeConfig,
      rawActiveConfig,
      savedTheme,
      activeThemeId,
      isEditMode,
      enterEditMode,
      saveEditMode,
      cancelEditMode,
      updateDraft,
      replaceConfig,
      chrome,
      previewPreset,
      presets,
      userPresets,
      isAddModalOpen,
      activeDragTarget,
      activeDropZone,
    ],
  );

  return (
    <CustomizationContext.Provider value={contextValue}>
      <QueueDrawerProvider>{children}</QueueDrawerProvider>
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
