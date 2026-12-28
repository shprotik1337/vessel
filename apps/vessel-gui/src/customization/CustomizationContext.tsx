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
  SkinTrialState,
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
import type { ThemeId, ThemeSkinId } from "../themes/ids";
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

export interface CustomizationLayoutSlice {
  wallpaperData: string | null;
  isGlass: boolean;
  ambientMode: "off" | "dynamic" | "theme" | undefined;
  sidebarPosition: "left" | "right" | "top" | "bottom";
  sidebarStyle: string | undefined;
  sidebarAutoHide: boolean;
  playerPosition: "bottom" | "top" | "left" | "right";
  playerStyle: string | undefined;
}

/** Контекст + действия, ещё не вынесенные в общий CustomizationContextType. */
export type CustomizationContextValue = CustomizationContextType & {
  /** Вернуть удалённую палитру в слот (отмена удаления). */
  restoreUserSlot: (slotIndex: number, preset: ThemePreset) => void;
};

const CustomizationContext = createContext<CustomizationContextValue | null>(null);
const CustomizationLayoutContext = createContext<CustomizationLayoutSlice | null>(null);

import { QueueDrawerProvider } from "./QueueDrawerContext";

export function CustomizationProvider({ children }: { children: ReactNode }) {
  const [savedConfig, setSavedConfig] = useState<CustomizationConfig>(readInitialCustomization);

  const savedConfigRef = useRef(savedConfig);
  savedConfigRef.current = savedConfig;

  // User preset slots (up to 3 slots) — synced synchronously via userPresetsRef to avoid stale flushes.
  const [userPresets, setUserPresets] = useState<(ThemePreset | null)[]>(readInitialUserPresets);
  const userPresetsRef = useRef(userPresets);

  // Fullscreen theme preview state — backed by ref so rapid preview switches never clobber rollback backup.
  const [previewPreset, setPreviewPreset] = useState<ThemePreset | null>(null);
  const [prePreviewConfig, setPrePreviewConfig] = useState<CustomizationConfig | null>(null);
  const previewPresetRef = useRef<ThemePreset | null>(null);
  const prePreviewConfigRef = useRef<CustomizationConfig | null>(null);

  // 3-minute Live Try-On state for premium skins (never persisted to localStorage or cloud).
  const [skinTrial, setSkinTrial] = useState<SkinTrialState | null>(null);
  const skinTrialRef = useRef<SkinTrialState | null>(null);
  const skinTrialBackupRef = useRef<ThemeSkinId | null | undefined>(undefined);
  const skinTrialTimerRef = useRef<number | null>(null);
  const skinTrialTokenRef = useRef(0);

  const configLoadGenRef = useRef(0);
  const presetsLoadGenRef = useRef(0);
  const configLoadedRef = useRef(false);
  const pendingPresetsSaveRef = useRef(false);

  const saveDebounceRef = useRef<number | null>(null);

  const cancelPendingSave = useCallback((): boolean => {
    if (saveDebounceRef.current !== null) {
      window.clearTimeout(saveDebounceRef.current);
      saveDebounceRef.current = null;
      return true;
    }
    return false;
  }, []);

  const applyTransientConfig = useCallback(
    (updater: (prev: CustomizationConfig) => CustomizationConfig) => {
      configLoadGenRef.current += 1;
      cancelPendingSave();
      const next = sanitizeConfig(updater(savedConfigRef.current));
      savedConfigRef.current = next;
      setSavedConfig(next);
    },
    [cancelPendingSave],
  );

  const { systemPrefersDark } = useCustomizationSync({
    configLoadGenRef,
    presetsLoadGenRef,
    configLoadedRef,
    pendingPresetsSaveRef,
    savedConfigRef,
    userPresetsRef,
    previewPresetRef,
    prePreviewConfigRef,
    cancelPendingSave,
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
      void loadSkin(activeConfig.theme.skin).catch(() => {});
    }
  }, [activeConfig.theme.skin]);

  const clearSkinTrialStateOnly = useCallback(() => {
    skinTrialTokenRef.current += 1;
    if (skinTrialTimerRef.current !== null) {
      window.clearTimeout(skinTrialTimerRef.current);
      skinTrialTimerRef.current = null;
    }
    skinTrialRef.current = null;
    skinTrialBackupRef.current = undefined;
    setSkinTrial(null);
  }, []);

  const stopSkinTrial = useCallback(() => {
    if (!skinTrialRef.current && skinTrialBackupRef.current === undefined) return;
    const backupSkin = skinTrialBackupRef.current ?? null;
    clearSkinTrialStateOnly();
    applyTransientConfig((prev) => ({
      ...prev,
      theme: {
        ...prev.theme,
        skin: backupSkin,
      },
    }));
  }, [applyTransientConfig, clearSkinTrialStateOnly]);

  const startSkinTrial = useCallback(
    async (skinId: ThemeSkinId, name: string, durationMs = 180_000) => {
      const token = ++skinTrialTokenRef.current;
      await loadSkin(skinId);
      if (skinTrialTokenRef.current !== token) return;

      if (skinTrialBackupRef.current === undefined) {
        skinTrialBackupRef.current = savedConfigRef.current.theme.skin ?? null;
      }
      if (skinTrialTimerRef.current !== null) {
        window.clearTimeout(skinTrialTimerRef.current);
        skinTrialTimerRef.current = null;
      }

      const nextTrial: SkinTrialState = {
        skinId,
        name,
        expiresAt: Date.now() + durationMs,
      };
      skinTrialRef.current = nextTrial;
      setSkinTrial(nextTrial);

      applyTransientConfig((prev) => ({
        ...prev,
        theme: {
          ...prev.theme,
          skin: skinId,
        },
      }));

      skinTrialTimerRef.current = window.setTimeout(() => {
        skinTrialTimerRef.current = null;
        stopSkinTrial();
      }, durationMs);
    },
    [applyTransientConfig, stopSkinTrial],
  );

  useEffect(() => {
    return () => {
      if (skinTrialTimerRef.current !== null) {
        window.clearTimeout(skinTrialTimerRef.current);
        skinTrialTimerRef.current = null;
      }
    };
  }, []);

  const flushPersistIpc = useCallback((next: CustomizationConfig) => {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
    } catch {}
    void api.saveCustomization(next).catch(() => {});
    notifySettingsDirty();
  }, []);

  useEffect(() => {
    return () => {
      if (saveDebounceRef.current !== null) {
        window.clearTimeout(saveDebounceRef.current);
        saveDebounceRef.current = null;
        flushPersistIpc(savedConfigRef.current);
      }
    };
  }, [flushPersistIpc]);

  const persistConfig = useCallback(
    (updater: (prev: CustomizationConfig) => CustomizationConfig) => {
      configLoadGenRef.current += 1;
      const hadTrial = skinTrialRef.current !== null;
      const trialBackupSkin = skinTrialBackupRef.current;
      if (hadTrial) {
        clearSkinTrialStateOnly();
      }
      const baseBackup = prePreviewConfigRef.current;
      if (baseBackup || previewPresetRef.current) {
        previewPresetRef.current = null;
        prePreviewConfigRef.current = null;
        setPreviewPreset(null);
        setPrePreviewConfig(null);
      }
      const sourceConfig = baseBackup
        ?? (hadTrial && trialBackupSkin !== undefined
          ? {
              ...savedConfigRef.current,
              theme: { ...savedConfigRef.current.theme, skin: trialBackupSkin },
            }
          : savedConfigRef.current);
      const next = sanitizeConfig(updater(sourceConfig));
      savedConfigRef.current = next;
      // UI и CSS-переменные обновляются мгновенно (60 FPS),
      // а запись на диск / IPC / облачная синхронизация дебаунсятся (250 мс).
      setSavedConfig(next);
      if (saveDebounceRef.current !== null) {
        window.clearTimeout(saveDebounceRef.current);
      }
      saveDebounceRef.current = window.setTimeout(() => {
        saveDebounceRef.current = null;
        flushPersistIpc(savedConfigRef.current);
      }, 250);
    },
    [clearSkinTrialStateOnly, flushPersistIpc],
  );

  const replaceConfig = useCallback((nextRaw: CustomizationConfig, persist = true) => {
    configLoadGenRef.current += 1;
    if (skinTrialRef.current) {
      clearSkinTrialStateOnly();
    }
    // Не теряем отложенную правку, если замена не персистится (например, примерка Мастерской).
    if (cancelPendingSave() && !persist && !prePreviewConfigRef.current) {
      flushPersistIpc(savedConfigRef.current);
    }
    prePreviewConfigRef.current = null;
    previewPresetRef.current = null;
    setPreviewPreset(null);
    setPrePreviewConfig(null);
    const next = sanitizeConfig(nextRaw);
    savedConfigRef.current = next;
    setSavedConfig(next);
    if (persist) {
      try {
        localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
      } catch {}
      void api.saveCustomization(next).catch(() => {});
      notifySettingsDirty();
    }
  }, [cancelPendingSave, clearSkinTrialStateOnly, flushPersistIpc]);

  const chrome = useChromeControls({
    persistConfig,
  });

  const presets = useThemePresets({
    configLoadGenRef,
    presetsLoadGenRef,
    configLoadedRef,
    pendingPresetsSaveRef,
    savedConfig,
    savedConfigRef,
    setSavedConfig,
    activeConfig,
    userPresets,
    userPresetsRef,
    setUserPresets,
    previewPreset,
    previewPresetRef,
    setPreviewPreset,
    prePreviewConfig,
    prePreviewConfigRef,
    setPrePreviewConfig,
    systemPrefersDark,
    persistConfig,
    updateThemeDirectly: chrome.updateThemeDirectly,
    applyTransientConfig,
    cancelPendingSave,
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
      skinTrial,
      startSkinTrial,
      stopSkinTrial,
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
      skinTrial,
      startSkinTrial,
      stopSkinTrial,
      userPresets,
    ],
  );

  const wallpaperData = activeConfig.theme?.wallpaperData ?? null;
  const isGlass = Boolean(activeConfig.theme?.glassMode);
  const ambientMode = activeConfig.theme?.ambientMode;
  const sidebarPosition = activeConfig.sidebar?.position ?? "left";
  const sidebarStyle = activeConfig.sidebar?.style;
  const sidebarAutoHide = Boolean(activeConfig.sidebar?.autoHide);
  const playerPosition = activeConfig.player?.position ?? "bottom";
  const playerStyle = activeConfig.player?.style;

  const layoutSlice = useMemo<CustomizationLayoutSlice>(
    () => ({
      wallpaperData,
      isGlass,
      ambientMode,
      sidebarPosition,
      sidebarStyle,
      sidebarAutoHide,
      playerPosition,
      playerStyle,
    }),
    [
      wallpaperData,
      isGlass,
      ambientMode,
      sidebarPosition,
      sidebarStyle,
      sidebarAutoHide,
      playerPosition,
      playerStyle,
    ],
  );

  return (
    <CustomizationLayoutContext.Provider value={layoutSlice}>
      <CustomizationContext.Provider value={contextValue}>
        <QueueDrawerProvider>{children}</QueueDrawerProvider>
      </CustomizationContext.Provider>
    </CustomizationLayoutContext.Provider>
  );
}

export function useCustomizationLayout(): CustomizationLayoutSlice {
  const ctx = useContext(CustomizationLayoutContext);
  if (!ctx) {
    throw new Error("useCustomizationLayout must be used within CustomizationProvider");
  }
  return ctx;
}

export function useCustomization() {
  const ctx = useContext(CustomizationContext);
  if (!ctx) {
    throw new Error("useCustomization must be used within CustomizationProvider");
  }
  return ctx;
}
