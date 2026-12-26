import { useMemo, useRef, type Dispatch, type MutableRefObject, type SetStateAction } from "react";
import type {
  CustomizationConfig,
  ImageLibraryItem,
  ThemeColors,
  ThemePreset,
} from "./types";
import { DEFAULT_CUSTOMIZATION, STORAGE_KEY, USER_PRESETS_KEY } from "./defaults";
import { DARK_THEME_PRESET, LIGHT_THEME_PRESET } from "./builtinThemes";
import { sanitizeConfig, sanitizePersistedAssetUrl, sanitizeThemePreset } from "./configSanitizer";
import * as api from "../api/commands";
import { notifySettingsDirty } from "./useCustomizationSync";
import type { ThemeSkinId } from "../themes/ids";
import { STORAGE_KEYS } from "../lib/storageKeys";

interface UseThemePresetsProps {
  configLoadGenRef: MutableRefObject<number>;
  presetsLoadGenRef: MutableRefObject<number>;
  configLoadedRef: MutableRefObject<boolean>;
  pendingPresetsSaveRef: MutableRefObject<boolean>;
  savedConfig: CustomizationConfig;
  savedConfigRef: MutableRefObject<CustomizationConfig>;
  setSavedConfig: Dispatch<SetStateAction<CustomizationConfig>>;
  activeConfig: CustomizationConfig;
  userPresets: (ThemePreset | null)[];
  userPresetsRef: MutableRefObject<(ThemePreset | null)[]>;
  setUserPresets: Dispatch<SetStateAction<(ThemePreset | null)[]>>;
  previewPreset: ThemePreset | null;
  previewPresetRef: MutableRefObject<ThemePreset | null>;
  setPreviewPreset: Dispatch<SetStateAction<ThemePreset | null>>;
  prePreviewConfig: CustomizationConfig | null;
  prePreviewConfigRef: MutableRefObject<CustomizationConfig | null>;
  setPrePreviewConfig: Dispatch<SetStateAction<CustomizationConfig | null>>;
  systemPrefersDark: boolean;
  persistConfig: (updater: (prev: CustomizationConfig) => CustomizationConfig) => void;
  updateThemeDirectly: (partial: Partial<ThemeColors>) => void;
  applyTransientConfig: (updater: (prev: CustomizationConfig) => CustomizationConfig) => void;
  cancelPendingSave: () => boolean;
}

export function useThemePresets({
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
  updateThemeDirectly,
  applyTransientConfig,
  cancelPendingSave,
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

  const buildPresetThemePatch = (safePreset: ThemePreset): Partial<ThemeColors> => ({
    skin: null,
    themeMode: safePreset.themeMode ?? "custom",
    accentColor: safePreset.accentColor,
    ...(safePreset.secondaryColor !== undefined ? { secondaryColor: safePreset.secondaryColor } : {}),
    appBgColor: safePreset.appBgColor,
    sidebarBgColor: safePreset.sidebarBgColor,
    playerBgColor: safePreset.playerBgColor,
    cardBgColor: safePreset.cardBgColor,
    textColor: safePreset.textColor,
    ...(safePreset.glassMode !== undefined ? { glassMode: safePreset.glassMode } : {}),
    ...(safePreset.glassOpacity !== undefined ? { glassOpacity: safePreset.glassOpacity } : {}),
    ...(safePreset.windowOpacity !== undefined ? { windowOpacity: safePreset.windowOpacity } : {}),
    ...(safePreset.glassForce !== undefined ? { glassForce: safePreset.glassForce } : {}),
    ...(safePreset.backdropBlur !== undefined ? { backdropBlur: safePreset.backdropBlur } : {}),
    ...(safePreset.wallpaperData !== undefined ? { wallpaperData: safePreset.wallpaperData } : {}),
    ...(safePreset.wallpaperBlur !== undefined ? { wallpaperBlur: safePreset.wallpaperBlur } : {}),
    ...(safePreset.wallpaperDim !== undefined ? { wallpaperDim: safePreset.wallpaperDim } : {}),
    ...(safePreset.ambientMode !== undefined ? { ambientMode: safePreset.ambientMode } : {}),
    ...(safePreset.customTrackArt !== undefined ? { customTrackArt: safePreset.customTrackArt } : {}),
  });

  const applyPreset = (preset: ThemePreset) => {
    const safePreset = sanitizeThemePreset(preset);
    if (!safePreset) return;
    const patch = buildPresetThemePatch(safePreset);
    if (safePreset.borderRadius) {
      persistConfig((prev) => ({
        ...prev,
        borderRadius: safePreset.borderRadius!,
        theme: { ...prev.theme, ...patch },
      }));
      return;
    }
    updateThemeDirectly(patch);
  };

  const flushDroppedSave = (cfg: CustomizationConfig) => {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(cfg));
    } catch {}
    void api.saveCustomization(cfg).catch(() => {});
    notifySettingsDirty();
  };

  const saveToUserSlot = (
    slotIndex: number,
    customName?: string,
    themeOverride?: Partial<ThemeColors>,
  ) => {
    if (!Number.isInteger(slotIndex) || slotIndex < 0 || slotIndex >= 3) return;
    const hadPendingSave = cancelPendingSave();
    presetsLoadGenRef.current += 1;
    if (themeOverride) {
      configLoadGenRef.current += 1;
    }
    const curSavedConfig = savedConfigRef.current;
    const activePrePreview = prePreviewConfigRef.current;
    const curUserPresets = userPresetsRef.current;
    // Если активен предпросмотр — берём оригинальный сохранённый конфиг, чтобы цвета превью не утекли в слот/БД.
    const baseConfig = activePrePreview ?? curSavedConfig;
    const slotName = customName?.trim() || `Пользовательский пресет ${slotIndex + 1}`;
    // Основа — сохранённая тема, а не активная: иначе в палитру попали бы цвета скина.
    const nextConfig = themeOverride
      ? sanitizeConfig({ ...baseConfig, theme: { ...baseConfig.theme, ...themeOverride, skin: null } })
      : baseConfig;

    const newPreset = sanitizeThemePreset({
      id: `user_slot_${slotIndex + 1}`,
      name: slotName,
      desc: `Сохранено ${new Date().toLocaleDateString()}`,
      ...(nextConfig.theme.themeMode !== undefined ? { themeMode: nextConfig.theme.themeMode } : {}),
      accentColor: nextConfig.theme.accentColor,
      ...(nextConfig.theme.secondaryColor !== undefined ? { secondaryColor: nextConfig.theme.secondaryColor } : {}),
      appBgColor: nextConfig.theme.appBgColor,
      sidebarBgColor: nextConfig.theme.sidebarBgColor,
      playerBgColor: nextConfig.theme.playerBgColor,
      cardBgColor: nextConfig.theme.cardBgColor,
      textColor: nextConfig.theme.textColor,
      glassMode: nextConfig.theme.glassMode,
      glassOpacity: nextConfig.theme.glassOpacity,
      ...(nextConfig.theme.windowOpacity !== undefined ? { windowOpacity: nextConfig.theme.windowOpacity } : {}),
      ...(nextConfig.theme.glassForce !== undefined ? { glassForce: nextConfig.theme.glassForce } : {}),
      ...(nextConfig.theme.backdropBlur !== undefined ? { backdropBlur: nextConfig.theme.backdropBlur } : {}),
      wallpaperData: nextConfig.theme.wallpaperData ?? null,
      wallpaperBlur: nextConfig.theme.wallpaperBlur,
      wallpaperDim: nextConfig.theme.wallpaperDim,
      borderRadius: nextConfig.borderRadius,
      ...(nextConfig.theme.ambientMode !== undefined ? { ambientMode: nextConfig.theme.ambientMode } : {}),
      customTrackArt: nextConfig.theme.customTrackArt ?? null,
    });

    const nextPresets = [...curUserPresets];
    nextPresets[slotIndex] = newPreset
      ? {
          ...newPreset,
          wallpaperData: newPreset.wallpaperData ?? null,
          customTrackArt: newPreset.customTrackArt ?? null,
        }
      : null;
    if (themeOverride) {
      if (activePrePreview) {
        prePreviewConfigRef.current = nextConfig;
        setPrePreviewConfig(nextConfig);
      } else {
        savedConfigRef.current = nextConfig;
        setSavedConfig(nextConfig);
      }
      try {
        localStorage.setItem(STORAGE_KEY, JSON.stringify(nextConfig));
      } catch {}
    } else if (hadPendingSave) {
      try {
        localStorage.setItem(STORAGE_KEY, JSON.stringify(nextConfig));
      } catch {}
    }
    userPresetsRef.current = nextPresets;
    setUserPresets(nextPresets);
    try {
      localStorage.setItem(USER_PRESETS_KEY, JSON.stringify(nextPresets));
    } catch {}
    if (configLoadedRef.current) {
      void api.saveCustomization(nextConfig, nextPresets).catch(() => {});
    } else {
      pendingPresetsSaveRef.current = true;
    }
    notifySettingsDirty();
  };

  const deleteUserSlot = (slotIndex: number) => {
    if (!Number.isInteger(slotIndex) || slotIndex < 0 || slotIndex >= 3) return;
    const hadPendingSave = cancelPendingSave();
    presetsLoadGenRef.current += 1;
    const persistBase = prePreviewConfigRef.current ?? savedConfigRef.current;
    const nextPresets = [...userPresetsRef.current];
    nextPresets[slotIndex] = null;
    userPresetsRef.current = nextPresets;
    setUserPresets(nextPresets);
    try {
      if (hadPendingSave) {
        localStorage.setItem(STORAGE_KEY, JSON.stringify(persistBase));
      }
      localStorage.setItem(USER_PRESETS_KEY, JSON.stringify(nextPresets));
    } catch {}
    if (configLoadedRef.current) {
      void api.saveCustomization(persistBase, nextPresets).catch(() => {});
    } else {
      pendingPresetsSaveRef.current = true;
    }
    notifySettingsDirty();
  };

  /** Возвращает ранее удалённую палитру в слот как есть (для «Отменить» после удаления). */
  const restoreUserSlot = (slotIndex: number, preset: ThemePreset) => {
    if (slotIndex < 0 || slotIndex >= 3) return;
    const safePreset = sanitizeThemePreset(preset);
    if (!safePreset) return;
    const hadPendingSave = cancelPendingSave();
    presetsLoadGenRef.current += 1;
    const persistBase = prePreviewConfigRef.current ?? savedConfigRef.current;
    // Рабочая копия — ref: по ней применяется палитра и строится следующее сохранение.
    const nextPresets = [...userPresetsRef.current];
    nextPresets[slotIndex] = safePreset;
    userPresetsRef.current = nextPresets;
    setUserPresets(nextPresets);
    try {
      if (hadPendingSave) {
        localStorage.setItem(STORAGE_KEY, JSON.stringify(persistBase));
      }
      localStorage.setItem(USER_PRESETS_KEY, JSON.stringify(nextPresets));
    } catch {}
    if (configLoadedRef.current) {
      void api.saveCustomization(persistBase, nextPresets).catch(() => {});
    } else {
      pendingPresetsSaveRef.current = true;
    }
    notifySettingsDirty();
  };

  const loadFromUserSlot = (slotIndex: number) => {
    if (!Number.isInteger(slotIndex) || slotIndex < 0 || slotIndex >= 3) return;
    const p = sanitizeThemePreset(userPresetsRef.current[slotIndex]);
    if (!p) return;
    // Своя палитра меняет только цвета: обои, обложка и стекло остаются как есть.
    updateThemeDirectly({
      skin: null,
      themeMode: p.themeMode ?? "custom",
      accentColor: p.accentColor,
      ...(p.secondaryColor !== undefined ? { secondaryColor: p.secondaryColor } : {}),
      appBgColor: p.appBgColor,
      sidebarBgColor: p.sidebarBgColor,
      playerBgColor: p.playerBgColor,
      cardBgColor: p.cardBgColor,
      textColor: p.textColor,
    });
  };

  const startPreview = (preset: ThemePreset) => {
    const safePreset = sanitizeThemePreset(preset);
    if (!safePreset) return;
    // Не теряем отложенную (250 мс) правку: иначе после рестарта она пропадёт (в RAM останется лишь как backup превью).
    if (cancelPendingSave() && !prePreviewConfigRef.current) {
      flushDroppedSave(savedConfigRef.current);
    }
    // Сохраняем оригинальный конфиг синхронно в ref только при первом входе в предпросмотр,
    // чтобы быстрые переключения превью до ре-рендера не затирали точку отката и не протекали друг в друга.
    if (!prePreviewConfigRef.current) {
      const backup: CustomizationConfig = JSON.parse(JSON.stringify(savedConfigRef.current));
      prePreviewConfigRef.current = backup;
      setPrePreviewConfig(backup);
    }
    const baseConfig = prePreviewConfigRef.current;
    previewPresetRef.current = safePreset;
    setPreviewPreset(safePreset);
    // Предпросмотр всегда накладывается поверх оригинального `baseConfig` (не поверх предыдущего превью),
    // строго транзиентно — без записи в localStorage, config.toml и облако.
    applyTransientConfig(() => ({
      ...baseConfig,
      ...(safePreset.borderRadius ? { borderRadius: safePreset.borderRadius } : {}),
      theme: {
        ...baseConfig.theme,
        ...buildPresetThemePatch(safePreset),
      },
    }));
  };

  const applyPreview = () => {
    const hadPendingSave = cancelPendingSave();
    configLoadGenRef.current += 1;
    const baseBackup = prePreviewConfigRef.current;
    if (hadPendingSave && !baseBackup) flushDroppedSave(savedConfigRef.current);
    const target = baseBackup ? (previewPresetRef.current ?? stateRef.current.previewPreset) : null;
    previewPresetRef.current = null;
    prePreviewConfigRef.current = null;
    setPreviewPreset(null);
    setPrePreviewConfig(null);
    if (baseBackup) {
      const restored = sanitizeConfig(baseBackup);
      savedConfigRef.current = restored;
      setSavedConfig(restored);
    }
    if (target) {
      applyPreset(target);
    }
  };

  const cancelPreview = () => {
    configLoadGenRef.current += 1;
    const hadPendingSave = cancelPendingSave();
    const backup = prePreviewConfigRef.current;
    if (hadPendingSave && !backup) flushDroppedSave(savedConfigRef.current);
    if (backup) {
      const sanitized = sanitizeConfig(backup);
      savedConfigRef.current = sanitized;
      setSavedConfig(sanitized);
    }
    previewPresetRef.current = null;
    prePreviewConfigRef.current = null;
    setPreviewPreset(null);
    setPrePreviewConfig(null);
  };

  const resetToDefaults = (opts?: { clearUserPresets?: boolean }) => {
    configLoadGenRef.current += 1;
    if (opts?.clearUserPresets) {
      presetsLoadGenRef.current += 1;
    }
    cancelPendingSave();
    previewPresetRef.current = null;
    prePreviewConfigRef.current = null;
    setPreviewPreset(null);
    setPrePreviewConfig(null);
    const def = sanitizeConfig(DEFAULT_CUSTOMIZATION);
    savedConfigRef.current = def;
    setSavedConfig(def);
    let nextPresets = userPresetsRef.current;
    if (opts?.clearUserPresets) {
      nextPresets = [null, null, null];
      userPresetsRef.current = nextPresets;
      stateRef.current.userPresets = nextPresets;
      setUserPresets(nextPresets);
      pendingPresetsSaveRef.current = false;
      configLoadedRef.current = true;
    }
    try {
      localStorage.removeItem(STORAGE_KEY);
      localStorage.removeItem(STORAGE_KEYS.CUSTOMIZATION_LEGACY);
      localStorage.setItem(STORAGE_KEY, JSON.stringify(def));
      if (opts?.clearUserPresets) {
        localStorage.setItem(USER_PRESETS_KEY, JSON.stringify(nextPresets));
      }
    } catch {}
    if (opts?.clearUserPresets) {
      void api.saveCustomization(def, nextPresets).catch(() => {});
    } else {
      void api.saveCustomization(def).catch(() => {});
    }
    notifySettingsDirty();
  };

  const setCustomTrackArt = (url: string | null) => {
    updateThemeDirectly({ customTrackArt: url });
  };

  const setWallpaperData = (url: string | null) => {
    updateThemeDirectly({ wallpaperData: url });
  };

  const addToImageLibrary = (item: { url: string; name: string; kind?: "image" | "gif" }) => {
    const safeUrl = sanitizePersistedAssetUrl(item.url);
    if (!safeUrl) return;
    const hadPendingSave = cancelPendingSave();
    configLoadGenRef.current += 1;
    const inferredKind: "image" | "gif" =
      item.kind ?? (/\.gif($|\?)/i.test(item.name) || /\.gif($|&)/i.test(safeUrl) ? "gif" : "image");
    const newItem: ImageLibraryItem = {
      id: "img_" + Date.now() + "_" + Math.random().toString(36).substring(2, 7),
      url: safeUrl,
      name: item.name || "Изображение",
      kind: inferredKind,
    };
    const prePreview = prePreviewConfigRef.current;
    const persistBase = prePreview ?? savedConfigRef.current;
    const existing = persistBase.imageLibrary ?? [];
    const updated = [newItem, ...existing.filter((x) => x.url !== safeUrl)];
    const nextPersist = { ...persistBase, imageLibrary: updated };
    if (prePreview) {
      prePreviewConfigRef.current = nextPersist;
      setPrePreviewConfig(nextPersist);
      const nextDisplayed = { ...savedConfigRef.current, imageLibrary: updated };
      savedConfigRef.current = nextDisplayed;
      setSavedConfig(nextDisplayed);
    } else {
      savedConfigRef.current = nextPersist;
      setSavedConfig(nextPersist);
    }
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(nextPersist));
    } catch (e) {
      console.error("Failed to save imageLibrary", e);
    }
    void api.saveCustomization(nextPersist).catch(() => {});
    // если вытеснили отложенное сохранение темы — облако должно о нём узнать
    if (hadPendingSave) notifySettingsDirty();
  };

  const removeFromImageLibrary = (id: string) => {
    const hadPendingSave = cancelPendingSave();
    configLoadGenRef.current += 1;
    const prePreview = prePreviewConfigRef.current;
    const persistBase = prePreview ?? savedConfigRef.current;
    const existing = persistBase.imageLibrary ?? [];
    const updated = existing.filter((x) => x.id !== id);
    const nextPersist = { ...persistBase, imageLibrary: updated };
    if (prePreview) {
      prePreviewConfigRef.current = nextPersist;
      setPrePreviewConfig(nextPersist);
      const nextDisplayed = { ...savedConfigRef.current, imageLibrary: updated };
      savedConfigRef.current = nextDisplayed;
      setSavedConfig(nextDisplayed);
    } else {
      savedConfigRef.current = nextPersist;
      setSavedConfig(nextPersist);
    }
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(nextPersist));
    } catch (e) {
      console.error("Failed to save imageLibrary", e);
    }
    void api.saveCustomization(nextPersist).catch(() => {});
    // если вытеснили отложенное сохранение темы — облако должно о нём узнать
    if (hadPendingSave) notifySettingsDirty();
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
    applyTransientConfig,
    cancelPendingSave,
    configLoadGenRef,
    configLoadedRef,
    customTrackArt,
    imageLibrary,
    isPreviewActive,
    pendingPresetsSaveRef,
    persistConfig,
    prePreviewConfigRef,
    presetsLoadGenRef,
    previewPresetRef,
    savedConfigRef,
    setPrePreviewConfig,
    setPreviewPreset,
    setSavedConfig,
    setUserPresets,
    updateThemeDirectly,
    userPresetsRef,
  ]);
}
