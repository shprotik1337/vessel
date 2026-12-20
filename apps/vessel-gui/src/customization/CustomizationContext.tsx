import {
  createContext,
  useCallback,
  useContext,
  useEffect,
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
import { loadSkin } from "../themes/loader";

// Re-export all types, utilities, constants, and themes for complete backward compatibility
export * from "./types";
export * from "./colorUtils";
export * from "./builtinThemes";
export * from "./defaults";
export * from "./configSanitizer";
export * from "./cssVariables";
export * from "./savedPresets";

/** Контекст + действия, ещё не вынесенные в общий CustomizationContextType. */
export type CustomizationContextValue = CustomizationContextType & {
  /** Вернуть удалённую палитру в слот (отмена удаления). */
  restoreUserSlot: (slotIndex: number, preset: ThemePreset) => void;
};

const CustomizationContext = createContext<CustomizationContextValue | null>(null);

import { QueueDrawerProvider } from "./QueueDrawerContext";

export function CustomizationProvider({ children }: { children: ReactNode }) {
  const [savedConfig, setSavedConfig] = useState<CustomizationConfig>(readInitialCustomization);

  const savedConfigRef = useRef(savedConfig);
  savedConfigRef.current = savedConfig;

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
    setUserPresets,
    setPreviewPreset,
    setPrePreviewConfig,
  });

  const rawActiveConfig = useMemo(
    () => sanitizeConfig(savedConfig),
    [savedConfig],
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

  // Гарантируем подгрузку CSS-чанка и слотов скина при любом способе его активации
  // (replaceConfig, cancelPreview, импорт, восстановление бэкапа Мастерской)
  useEffect(() => {
    if (activeConfig.theme.skin) {
      void loadSkin(activeConfig.theme.skin);
    }
  }, [activeConfig.theme.skin]);

  const persistConfig = useCallback(
    (updater: (prev: CustomizationConfig) => CustomizationConfig) => {
      loadGenRef.current += 1;
      const next = sanitizeConfig(updater(savedConfigRef.current));
      savedConfigRef.current = next;
      setSavedConfig(next);
      try {
        localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
      } catch {}
      void api.saveCustomization(next, userPresetsRef.current).catch(() => {});
      notifySettingsDirty();
    },
    [],
  );

  const replaceConfig = useCallback((nextRaw: CustomizationConfig, persist = true) => {
    loadGenRef.current += 1;
    const next = sanitizeConfig(nextRaw);
    savedConfigRef.current = next;
    setSavedConfig(next);
    if (persist) {
      try {
        localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
      } catch {}
      void api.saveCustomization(next, userPresetsRef.current).catch(() => {});
      notifySettingsDirty();
    }
  }, []);

  const chrome = useChromeControls({
    persistConfig,
  });

  const presets = useThemePresets({
    savedConfig,
    setSavedConfig,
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

  const contextValue = useMemo<CustomizationContextValue>(
    () => ({
      config: activeConfig,
      savedConfig: rawActiveConfig,
      savedTheme,
      activeThemeId,
      replaceConfig,
      ...chrome,
      previewPreset,
      ...presets,
      userPresets,
    }),
    [
      activeConfig,
      rawActiveConfig,
      savedTheme,
      activeThemeId,
      replaceConfig,
      chrome,
      previewPreset,
      presets,
      userPresets,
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
