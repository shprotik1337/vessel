import { useMemo, useRef, type Dispatch, type SetStateAction } from "react";
import type {
  BorderRadiusPreset,
  CustomizationConfig,
  ImageLibraryItem,
  ThemeColors,
  ThemePreset,
} from "./types";
import { DEFAULT_CUSTOMIZATION, STORAGE_KEY, USER_PRESETS_KEY } from "./defaults";
import { DARK_THEME_PRESET, LIGHT_THEME_PRESET } from "./builtinThemes";
import { sanitizeConfig, sanitizeThemePreset } from "./configSanitizer";
import * as api from "../api/commands";
import { notifySettingsDirty } from "./useCustomizationSync";
import type { ThemeSkinId } from "../themes/ids";

interface UseThemePresetsProps {
  savedConfig: CustomizationConfig;
  setSavedConfig: Dispatch<SetStateAction<CustomizationConfig>>;
  activeConfig: CustomizationConfig;
  userPresets: (ThemePreset | null)[];
  setUserPresets: Dispatch<SetStateAction<(ThemePreset | null)[]>>;
  previewPreset: ThemePreset | null;
  setPreviewPreset: Dispatch<SetStateAction<ThemePreset | null>>;
  prePreviewConfig: CustomizationConfig | null;
  setPrePreviewConfig: Dispatch<SetStateAction<CustomizationConfig | null>>;
  systemPrefersDark: boolean;
  updateThemeDirectly: (partial: Partial<ThemeColors>) => void;
  setBorderRadius: (preset: BorderRadiusPreset) => void;
}

export function useThemePresets({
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
  updateThemeDirectly,
  setBorderRadius,
}: UseThemePresetsProps) {
  const stateRef = useRef({
    savedConfig,
    userPresets,
    previewPreset,
    prePreviewConfig,
    systemPrefersDark,
  });
  stateRef.current = {
    savedConfig,
    userPresets,
    previewPreset,
    prePreviewConfig,
    systemPrefersDark,
  };

  const isPreviewActive = previewPreset !== null;
  const customTrackArt = activeConfig.theme?.customTrackArt ?? null;
  const imageLibrary = activeConfig.imageLibrary ?? [];

  return useMemo(() => {
  const setThemeMode = (mode: "system" | "light" | "dark") => {
    const resolved = mode === "system"
      ? (stateRef.current.systemPrefersDark ? DARK_THEME_PRESET : LIGHT_THEME_PRESET)
      : (mode === "light" ? LIGHT_THEME_PRESET : DARK_THEME_PRESET);
    updateThemeDirectly({
      skin: null,
      themeMode: mode,
      accentColor: resolved.accentColor,
      secondaryColor: resolved.secondaryColor,
      appBgColor: resolved.appBgColor,
      sidebarBgColor: resolved.sidebarBgColor,
      playerBgColor: resolved.playerBgColor,
      cardBgColor: resolved.cardBgColor,
      textColor: resolved.textColor,
      // Стекло и прозрачность (glassMode, glassOpacity, windowOpacity, glassForce, backdropBlur)
      // — выбор пользователя: смена базового режима меняет только цвета и не сбрасывает их.
    });
  };

  // Скин накладывается поверх: палитра, стекло и обои пользователя остаются в конфиге нетронутыми.
  const setThemeSkin = (skin: ThemeSkinId | null) => updateThemeDirectly({ skin });

  const applyPreset = (preset: ThemePreset) => {
    const safePreset = sanitizeThemePreset(preset);
    if (!safePreset) return;
    updateThemeDirectly({
      skin: null,
      themeMode: safePreset.themeMode ?? "custom",
      accentColor: safePreset.accentColor,
      secondaryColor: safePreset.secondaryColor,
      appBgColor: safePreset.appBgColor,
      sidebarBgColor: safePreset.sidebarBgColor,
      playerBgColor: safePreset.playerBgColor,
      cardBgColor: safePreset.cardBgColor,
      textColor: safePreset.textColor,
      ...(safePreset.wallpaperData !== undefined ? { wallpaperData: safePreset.wallpaperData } : {}),
      ...(safePreset.wallpaperBlur !== undefined ? { wallpaperBlur: safePreset.wallpaperBlur } : {}),
      ...(safePreset.wallpaperDim !== undefined ? { wallpaperDim: safePreset.wallpaperDim } : {}),
      ...(safePreset.ambientMode !== undefined ? { ambientMode: safePreset.ambientMode } : {}),
    });
    if (safePreset.borderRadius) {
      setBorderRadius(safePreset.borderRadius);
    }
  };

  const saveToUserSlot = (
    slotIndex: number,
    customName?: string,
    themeOverride?: Partial<ThemeColors>,
  ) => {
    if (slotIndex < 0 || slotIndex >= 3) return;
    const { savedConfig: curSavedConfig, userPresets: curUserPresets } = stateRef.current;
    const slotName = customName?.trim() || `Пользовательский пресет ${slotIndex + 1}`;
    // Основа — сохранённая тема, а не активная: иначе в палитру попали бы цвета скина.
    const nextConfig = themeOverride
      ? sanitizeConfig({ ...curSavedConfig, theme: { ...curSavedConfig.theme, ...themeOverride, skin: null } })
      : curSavedConfig;

    const newPreset = sanitizeThemePreset({
      id: `user_slot_${slotIndex + 1}`,
      name: slotName,
      desc: `Сохранено ${new Date().toLocaleDateString()}`,
      accentColor: nextConfig.theme.accentColor,
      appBgColor: nextConfig.theme.appBgColor,
      sidebarBgColor: nextConfig.theme.sidebarBgColor,
      playerBgColor: nextConfig.theme.playerBgColor,
      cardBgColor: nextConfig.theme.cardBgColor,
      textColor: nextConfig.theme.textColor,
      glassMode: nextConfig.theme.glassMode,
      glassOpacity: nextConfig.theme.glassOpacity,
      wallpaperData: nextConfig.theme.wallpaperData,
      wallpaperBlur: nextConfig.theme.wallpaperBlur,
      wallpaperDim: nextConfig.theme.wallpaperDim,
      borderRadius: nextConfig.borderRadius,
    });

    const nextPresets = [...curUserPresets];
    nextPresets[slotIndex] = newPreset;
    if (themeOverride) {
      setSavedConfig(nextConfig);
      try {
        localStorage.setItem(STORAGE_KEY, JSON.stringify(nextConfig));
      } catch {}
    }
    setUserPresets(nextPresets);
    try {
      localStorage.setItem(USER_PRESETS_KEY, JSON.stringify(nextPresets));
    } catch {}
    void api.saveCustomization(nextConfig, nextPresets).catch(() => {});
    notifySettingsDirty();
  };

  const deleteUserSlot = (slotIndex: number) => {
    if (slotIndex < 0 || slotIndex >= 3) return;
    const { savedConfig: curSavedConfig, userPresets: curUserPresets } = stateRef.current;
    const nextPresets = [...curUserPresets];
    nextPresets[slotIndex] = null;
    setUserPresets(nextPresets);
    try {
      localStorage.setItem(USER_PRESETS_KEY, JSON.stringify(nextPresets));
    } catch {}
    void api.saveCustomization(curSavedConfig, nextPresets).catch(() => {});
    notifySettingsDirty();
  };

  /** Возвращает ранее удалённую палитру в слот как есть (для «Отменить» после удаления). */
  const restoreUserSlot = (slotIndex: number, preset: ThemePreset) => {
    if (slotIndex < 0 || slotIndex >= 3) return;
    const safePreset = sanitizeThemePreset(preset);
    if (!safePreset) return;
    const { savedConfig: curSavedConfig, userPresets: curUserPresets } = stateRef.current;
    const nextPresets = [...curUserPresets];
    nextPresets[slotIndex] = safePreset;
    setUserPresets(nextPresets);
    try {
      localStorage.setItem(USER_PRESETS_KEY, JSON.stringify(nextPresets));
    } catch {}
    void api.saveCustomization(curSavedConfig, nextPresets).catch(() => {});
    notifySettingsDirty();
  };

  const loadFromUserSlot = (slotIndex: number) => {
    const p = stateRef.current.userPresets[slotIndex];
    if (p) applyPreset(p);
  };

  const startPreview = (preset: ThemePreset) => {
    setPrePreviewConfig(JSON.parse(JSON.stringify(stateRef.current.savedConfig)));
    setPreviewPreset(preset);
    applyPreset(preset);
  };

  const applyPreview = () => {
    if (stateRef.current.previewPreset) {
      applyPreset(stateRef.current.previewPreset);
    }
    setPreviewPreset(null);
    setPrePreviewConfig(null);
  };

  const cancelPreview = () => {
    const backup = stateRef.current.prePreviewConfig;
    if (backup) {
      setSavedConfig(backup);
      try {
        localStorage.setItem(STORAGE_KEY, JSON.stringify(backup));
      } catch {}
    }
    setPreviewPreset(null);
    setPrePreviewConfig(null);
  };

  const resetToDefaults = () => {
    const def = sanitizeConfig(DEFAULT_CUSTOMIZATION);
    setSavedConfig(def);
    try {
      localStorage.removeItem(STORAGE_KEY);
      localStorage.removeItem("vessel_customization_v1");
      localStorage.setItem(STORAGE_KEY, JSON.stringify(def));
    } catch {}
    void api.saveCustomization(def, stateRef.current.userPresets).catch(() => {});
    notifySettingsDirty();
  };

  const setCustomTrackArt = (url: string | null) => {
    updateThemeDirectly({ customTrackArt: url });
  };

  const setWallpaperData = (url: string | null) => {
    updateThemeDirectly({ wallpaperData: url });
  };

  const addToImageLibrary = (item: { url: string; name: string; kind?: "image" | "gif" }) => {
    const inferredKind: "image" | "gif" =
      item.kind ?? (/\.gif($|\?)/i.test(item.name) || /\.gif($|&)/i.test(item.url) ? "gif" : "image");
    const newItem: ImageLibraryItem = {
      id: "img_" + Date.now() + "_" + Math.random().toString(36).substring(2, 7),
      url: item.url,
      name: item.name || "Изображение",
      kind: inferredKind,
    };
    setSavedConfig((prev) => {
      const existing = prev.imageLibrary ?? [];
      const updated = [newItem, ...existing.filter((x) => x.url !== item.url)];
      const next = { ...prev, imageLibrary: updated };
      try {
        localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
      } catch (e) {
        console.error("Failed to save imageLibrary", e);
      }
      void api.saveCustomization(next, stateRef.current.userPresets).catch(() => {});
      return next;
    });
  };

  const removeFromImageLibrary = (id: string) => {
    setSavedConfig((prev) => {
      const existing = prev.imageLibrary ?? [];
      const updated = existing.filter((x) => x.id !== id);
      const next = { ...prev, imageLibrary: updated };
      try {
        localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
      } catch (e) {
        console.error("Failed to save imageLibrary", e);
      }
      void api.saveCustomization(next, stateRef.current.userPresets).catch(() => {});
      return next;
    });
  };

  return {
    setThemeMode,
    setThemeSkin,
    applyPreset,
    saveToUserSlot,
    deleteUserSlot,
    restoreUserSlot,
    loadFromUserSlot,
    isPreviewActive,
    startPreview,
    applyPreview,
    cancelPreview,
    resetToDefaults,
    customTrackArt,
    imageLibrary,
    setCustomTrackArt,
    setWallpaperData,
    addToImageLibrary,
    removeFromImageLibrary,
  };
  }, [
    customTrackArt,
    imageLibrary,
    isPreviewActive,
    setBorderRadius,
    setPrePreviewConfig,
    setPreviewPreset,
    setSavedConfig,
    setUserPresets,
    updateThemeDirectly,
  ]);
}
