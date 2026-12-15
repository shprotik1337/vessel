import { useEffect, useState, type Dispatch, type MutableRefObject, type SetStateAction } from "react";
import type { CustomizationConfig, ThemePreset } from "./types";
import { DEFAULT_CUSTOMIZATION, STORAGE_KEY, USER_PRESETS_KEY } from "./defaults";
import { DARK_THEME_PRESET, LIGHT_THEME_PRESET } from "./builtinThemes";
import {
  sanitizeConfig,
  sanitizeUserPresets,
  hasLegacyCustomizationFields,
} from "./configSanitizer";
import * as api from "../api/commands";
import { resolveFontFamily } from "../lib/utils";
import { withSkin } from "../themes/skins";

export function notifySettingsDirty() {
  if (typeof window !== "undefined") {
    window.dispatchEvent(new CustomEvent("vessel:settings-dirty"));
  }
}

export function readInitialCustomization(): CustomizationConfig {
  try {
    const item = localStorage.getItem(STORAGE_KEY) || localStorage.getItem("vessel_customization_v1");
    if (item) {
      return sanitizeConfig(JSON.parse(item));
    }
  } catch (e) {
    console.error("Failed to read customization config from localStorage", e);
  }
  return JSON.parse(JSON.stringify(DEFAULT_CUSTOMIZATION));
}

export function readInitialUserPresets(): (ThemePreset | null)[] {
  try {
    const item = localStorage.getItem(USER_PRESETS_KEY);
    if (item) {
      return sanitizeUserPresets(JSON.parse(item));
    }
  } catch {}
  return [null, null, null];
}

export function resolveActiveConfig(
  rawActiveConfig: CustomizationConfig,
  systemPrefersDark: boolean,
): CustomizationConfig {
  if (rawActiveConfig.theme.skin) {
    return { ...rawActiveConfig, theme: withSkin(rawActiveConfig.theme) };
  }
  if (rawActiveConfig.theme.themeMode === "system") {
    const targetPreset = systemPrefersDark ? DARK_THEME_PRESET : LIGHT_THEME_PRESET;
    return {
      ...rawActiveConfig,
      theme: {
        ...rawActiveConfig.theme,
        themeMode: "system",
        accentColor: targetPreset.accentColor,
        secondaryColor: targetPreset.secondaryColor,
        appBgColor: targetPreset.appBgColor,
        sidebarBgColor: targetPreset.sidebarBgColor,
        playerBgColor: targetPreset.playerBgColor,
        cardBgColor: targetPreset.cardBgColor,
        textColor: targetPreset.textColor,
      },
    };
  }
  return rawActiveConfig;
}

interface UseCustomizationSyncProps {
  loadGenRef: MutableRefObject<number>;
  setSavedConfig: Dispatch<SetStateAction<CustomizationConfig>>;
  setDraftConfig: Dispatch<SetStateAction<CustomizationConfig>>;
  setUserPresets: Dispatch<SetStateAction<(ThemePreset | null)[]>>;
  setIsEditMode: Dispatch<SetStateAction<boolean>>;
  setPreviewPreset: Dispatch<SetStateAction<ThemePreset | null>>;
  setPrePreviewConfig: Dispatch<SetStateAction<CustomizationConfig | null>>;
}

export function useCustomizationSync({
  loadGenRef,
  setSavedConfig,
  setDraftConfig,
  setUserPresets,
  setIsEditMode,
  setPreviewPreset,
  setPrePreviewConfig,
}: UseCustomizationSyncProps) {
  const [systemPrefersDark, setSystemPrefersDark] = useState<boolean>(() => {
    if (typeof window === "undefined" || typeof window.matchMedia !== "function") return true;
    return window.matchMedia("(prefers-color-scheme: dark)").matches;
  });

  useEffect(() => {
    if (typeof window === "undefined" || typeof window.matchMedia !== "function") return;
    const mql = window.matchMedia("(prefers-color-scheme: dark)");
    const onChange = (e: MediaQueryListEvent) => setSystemPrefersDark(e.matches);
    setSystemPrefersDark(mql.matches);
    mql.addEventListener("change", onChange);
    return () => mql.removeEventListener("change", onChange);
  }, []);

  // Загружаем сохраненную кастомизацию из Rust config.toml как надежный первоисточник
  useEffect(() => {
    const gen = ++loadGenRef.current;
    api.getCustomization().then((rustConfig) => {
      if (loadGenRef.current !== gen) return;
      if (rustConfig) {
        const hadLegacy = hasLegacyCustomizationFields(rustConfig);
        const sanitized = sanitizeConfig(rustConfig);
        setSavedConfig(sanitized);
        setDraftConfig(sanitized);
        try {
          localStorage.setItem(STORAGE_KEY, JSON.stringify(sanitized));
        } catch {}
        if (hadLegacy) {
          void api.saveCustomization(sanitized).catch(() => {});
          notifySettingsDirty();
        }
      }
    }).catch(() => {});

    api.getUserPresets().then((presets) => {
      if (loadGenRef.current !== gen) return;
      if (Array.isArray(presets) && presets.length > 0) {
        const sanitizedPresets = sanitizeUserPresets(presets);
        setUserPresets(sanitizedPresets);
        try {
          localStorage.setItem(USER_PRESETS_KEY, JSON.stringify(sanitizedPresets));
        } catch {}
      }
    }).catch(() => {});
  }, []);

  // Synchronize remote customization when received from cloud
  useEffect(() => {
    const handleRemoteSettings = (event: Event) => {
      const customEvent = event as CustomEvent<any>;
      const remote = customEvent.detail;
      if (!remote) return;
      loadGenRef.current += 1;
      let migratedRemote = false;
      const sanitizedPresets = Array.isArray(remote.user_presets)
        ? sanitizeUserPresets(remote.user_presets)
        : undefined;
      if (remote.customization) {
        migratedRemote = hasLegacyCustomizationFields(remote.customization);
        const sanitized = sanitizeConfig(remote.customization);
        setSavedConfig(sanitized);
        setDraftConfig(sanitized);
        try {
          localStorage.setItem(STORAGE_KEY, JSON.stringify(sanitized));
        } catch {}
        void api.saveCustomization(sanitized, sanitizedPresets).catch(() => {});
      }
      if (sanitizedPresets) {
        setUserPresets(sanitizedPresets);
        try {
          localStorage.setItem(USER_PRESETS_KEY, JSON.stringify(sanitizedPresets));
        } catch {}
      }
      if (remote.font) {
        localStorage.setItem("vessel_font", remote.font);
        document.body.style.fontFamily = resolveFontFamily(remote.font);
      }
      if (migratedRemote) {
        // Сразу перезаписываем очищенную кастомизацию в облако, чтобы старые поля
        // (например, miniPlayerShape: "capsule") больше не возвращались после рестарта.
        notifySettingsDirty();
      }
    };
    window.addEventListener("vessel:cloud-settings-synced", handleRemoteSettings);
    return () => window.removeEventListener("vessel:cloud-settings-synced", handleRemoteSettings);
  }, []);

  // Сбрасываем/перезагружаем in-memory кастомизацию и пресеты при смене аккаунта (logout/login/guest)
  useEffect(() => {
    const handleAccountChanged = (event: Event) => {
      const customEvent = event as CustomEvent<{ reason?: string }>;
      const reason = customEvent.detail?.reason;
      const gen = ++loadGenRef.current;
      const def = sanitizeConfig(DEFAULT_CUSTOMIZATION);

      setIsEditMode(false);
      setPreviewPreset(null);
      setPrePreviewConfig(null);

      if (reason === "logout") {
        setSavedConfig(def);
        setDraftConfig(def);
        setUserPresets([null, null, null]);
        if (typeof document !== "undefined") {
          document.body.style.fontFamily = resolveFontFamily("Inter");
          document.documentElement.style.setProperty("--custom-font", "Inter");
        }
        return;
      }

      // При входе или переключении на гостя сбрасываем прежнее состояние в памяти и перечитываем из Rust
      setSavedConfig(def);
      setDraftConfig(def);
      setUserPresets([null, null, null]);

      void api.getCustomization().then((rustConfig) => {
        if (loadGenRef.current !== gen) return;
        if (rustConfig) {
          const sanitized = sanitizeConfig(rustConfig);
          setSavedConfig(sanitized);
          setDraftConfig(sanitized);
          try {
            localStorage.setItem(STORAGE_KEY, JSON.stringify(sanitized));
          } catch {}
        }
      }).catch(() => {});

      void api.getUserPresets().then((presets) => {
        if (loadGenRef.current !== gen) return;
        if (Array.isArray(presets) && presets.length > 0) {
          const sanitizedPresets = sanitizeUserPresets(presets);
          setUserPresets(sanitizedPresets);
          try {
            localStorage.setItem(USER_PRESETS_KEY, JSON.stringify(sanitizedPresets));
          } catch {}
        }
      }).catch(() => {});
    };

    window.addEventListener("vessel:account-changed", handleAccountChanged);
    return () => window.removeEventListener("vessel:account-changed", handleAccountChanged);
  }, []);

  return { systemPrefersDark };
}
