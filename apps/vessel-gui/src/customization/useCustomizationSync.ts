import { useCallback, useEffect, useRef, useState, type Dispatch, type MutableRefObject, type SetStateAction } from "react";
import type { CustomizationConfig, ThemePreset } from "./types";
import { DEFAULT_CUSTOMIZATION, STORAGE_KEY, USER_PRESETS_KEY } from "./defaults";
import { DARK_THEME_PRESET, LIGHT_THEME_PRESET } from "./builtinThemes";
import {
  sanitizeConfig,
  sanitizeUserPresets,
  hasLegacyCustomizationFields,
} from "./configSanitizer";
import * as api from "../api/commands";
import { applyUserFont } from "../lib/utils";
import { STORAGE_KEYS } from "../lib/storageKeys";
import { emitAppEvent, onAppEvent } from "../lib/appEvents";
import { isDeviceOnlyAssetUrl } from "../store/useCloudSettingsSync";
import { withSkin } from "../themes/skins";
import { loadSkin } from "../themes/loader";

export function notifySettingsDirty() {
  emitAppEvent("vessel:settings-dirty");
}

export function readInitialCustomization(): CustomizationConfig {
  try {
    const item = localStorage.getItem(STORAGE_KEY) || localStorage.getItem(STORAGE_KEYS.CUSTOMIZATION_LEGACY);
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
  configLoadGenRef: MutableRefObject<number>;
  presetsLoadGenRef: MutableRefObject<number>;
  configLoadedRef: MutableRefObject<boolean>;
  pendingPresetsSaveRef: MutableRefObject<boolean>;
  savedConfigRef: MutableRefObject<CustomizationConfig>;
  userPresetsRef: MutableRefObject<(ThemePreset | null)[]>;
  previewPresetRef: MutableRefObject<ThemePreset | null>;
  prePreviewConfigRef: MutableRefObject<CustomizationConfig | null>;
  cancelPendingSave: () => boolean;
  setSavedConfig: Dispatch<SetStateAction<CustomizationConfig>>;
  setUserPresets: Dispatch<SetStateAction<(ThemePreset | null)[]>>;
  setPreviewPreset: Dispatch<SetStateAction<ThemePreset | null>>;
  setPrePreviewConfig: Dispatch<SetStateAction<CustomizationConfig | null>>;
}

export function useCustomizationSync({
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
}: UseCustomizationSyncProps) {
  const accountGenRef = useRef(0);
  const cloudCommitGenRef = useRef(0);
  const retryTimerRef = useRef<number | null>(null);
  const clearRetryTimer = useCallback(() => {
    if (retryTimerRef.current !== null) {
      window.clearTimeout(retryTimerRef.current);
      retryTimerRef.current = null;
    }
  }, []);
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

  useEffect(() => {
    return () => {
      clearRetryTimer();
    };
  }, [clearRetryTimer]);

  const loadCustomizationFromRust = useCallback(
    (acctGen: number, migrateLegacy: boolean, isRetry: boolean) => {
      clearRetryTimer();
      const cfgGen = ++configLoadGenRef.current;
      let hadLocalConfigAtLoad = false;
      try {
        hadLocalConfigAtLoad = localStorage.getItem(STORAGE_KEY) !== null;
      } catch {}

      const flushPendingPresetsIfNeeded = (effectiveConfig: CustomizationConfig) => {
        if (pendingPresetsSaveRef.current) {
          pendingPresetsSaveRef.current = false;
          void api.saveCustomization(effectiveConfig, userPresetsRef.current).catch(() => {});
        }
      };

      void api.getCustomization().then((rustConfig) => {
        if (accountGenRef.current !== acctGen) return;
        if (rustConfig) {
          if (configLoadGenRef.current !== cfgGen) {
            configLoadedRef.current = true;
            flushPendingPresetsIfNeeded(prePreviewConfigRef.current ?? savedConfigRef.current);
            return;
          }
          const hadLegacy = migrateLegacy && hasLegacyCustomizationFields(rustConfig);
          const sanitized = sanitizeConfig(rustConfig);
          void loadSkin(sanitized.theme.skin).catch(() => {}).finally(() => {
            if (accountGenRef.current !== acctGen) return;
            configLoadedRef.current = true;
            if (configLoadGenRef.current !== cfgGen) {
              flushPendingPresetsIfNeeded(prePreviewConfigRef.current ?? savedConfigRef.current);
              return;
            }
            savedConfigRef.current = sanitized;
            setSavedConfig(sanitized);
            try {
              localStorage.setItem(STORAGE_KEY, JSON.stringify(sanitized));
            } catch {}
            if (pendingPresetsSaveRef.current) {
              pendingPresetsSaveRef.current = false;
              void api.saveCustomization(sanitized, userPresetsRef.current).catch(() => {});
              if (hadLegacy) notifySettingsDirty();
            } else if (hadLegacy) {
              void api.saveCustomization(sanitized).catch(() => {});
              notifySettingsDirty();
            }
          });
        } else {
          configLoadedRef.current = true;
          flushPendingPresetsIfNeeded(prePreviewConfigRef.current ?? savedConfigRef.current);
        }
      }).catch(() => {
        if (accountGenRef.current !== acctGen) return;
        if (hadLocalConfigAtLoad) {
          // В localStorage уже был валидный конфиг — безопасно разблокировать запись слотов.
          configLoadedRef.current = true;
          flushPendingPresetsIfNeeded(prePreviewConfigRef.current ?? savedConfigRef.current);
          return;
        }
        // После очистки localStorage (например, смены аккаунта) не затираем config.toml дефолтным конфигом:
        // делаем максимум 1 повторную попытку чтения; если и она упадёт — оставляем configLoadedRef=false
        // и ожидающие пресеты в localStorage до следующей успешной загрузки или cloud sync.
        if (!isRetry && configLoadGenRef.current === cfgGen) {
          retryTimerRef.current = window.setTimeout(() => {
            retryTimerRef.current = null;
            if (accountGenRef.current !== acctGen || configLoadGenRef.current !== cfgGen) return;
            loadCustomizationFromRust(acctGen, migrateLegacy, true);
          }, 1500);
        }
      });
    },
    [
      clearRetryTimer,
      configLoadGenRef,
      configLoadedRef,
      pendingPresetsSaveRef,
      prePreviewConfigRef,
      savedConfigRef,
      setSavedConfig,
      userPresetsRef,
    ],
  );

  const loadFromRust = useCallback(
    (acctGen: number, migrateLegacy: boolean) => {
      loadCustomizationFromRust(acctGen, migrateLegacy, false);

      const presetsGen = ++presetsLoadGenRef.current;
      void api.getUserPresets().then((presets) => {
        if (accountGenRef.current !== acctGen || presetsLoadGenRef.current !== presetsGen) return;
        if (Array.isArray(presets)) {
          const sanitizedPresets = sanitizeUserPresets(presets);
          userPresetsRef.current = sanitizedPresets;
          setUserPresets(sanitizedPresets);
          try {
            localStorage.setItem(USER_PRESETS_KEY, JSON.stringify(sanitizedPresets));
          } catch {}
        }
      }).catch(() => {});
    },
    [
      loadCustomizationFromRust,
      presetsLoadGenRef,
      setUserPresets,
      userPresetsRef,
    ],
  );

  // Загружаем сохраненную кастомизацию из Rust config.toml как надежный первоисточник
  useEffect(() => {
    loadFromRust(accountGenRef.current, true);
  }, [loadFromRust]);

  // Synchronize remote customization when received from cloud
  useEffect(() => {
    return onAppEvent("vessel:cloud-settings-synced", (remote) => {
      if (!remote) return;
      const hasRemoteCustomization = Boolean(
        remote.customization &&
          typeof remote.customization === "object" &&
          !Array.isArray(remote.customization),
      );
      const hasRemotePresets = Array.isArray(remote.user_presets);
      const acctGen = accountGenRef.current;
      const cloudGen = ++cloudCommitGenRef.current;
      const cfgGen = hasRemoteCustomization ? ++configLoadGenRef.current : configLoadGenRef.current;
      const presetsGen = hasRemotePresets ? ++presetsLoadGenRef.current : presetsLoadGenRef.current;
      const hadPendingSave = cancelPendingSave();
      // Захватываем локальную базу ДО сброса prePreviewConfigRef, чтобы не прочитать транзиентный конфиг примерки.
      const prevBackup = prePreviewConfigRef.current;
      const localBase = prevBackup ?? savedConfigRef.current;
      // Сбрасываем активную примерку темы, чтобы «Отменить примерку» не откатила свежий облачный снапшот.
      previewPresetRef.current = null;
      prePreviewConfigRef.current = null;
      setPreviewPreset(null);
      setPrePreviewConfig(null);
      // Откатываем транзиентную примерку сразу: пока асинхронно грузится скин, правки пользователя
      // не должны ребейзиться на цвета примерки и закреплять их как сохранённые.
      if (prevBackup) {
        const restoredBase = sanitizeConfig(prevBackup);
        savedConfigRef.current = restoredBase;
        setSavedConfig(restoredBase);
      }
      let migratedRemote = false;
      const localPresetsSnapshot = userPresetsRef.current;
      const sanitizedPresets = hasRemotePresets
        ? sanitizeUserPresets(remote.user_presets).map((slot, idx) => {
            if (!slot) return null;
            const localSlot = localPresetsSnapshot[idx];
            const merged = { ...slot };
            for (const field of ["wallpaperData", "customTrackArt"] as const) {
              const remoteVal = merged[field];
              if (typeof remoteVal === "string" && isDeviceOnlyAssetUrl(remoteVal)) {
                merged[field] = null;
              }
              if (
                !merged[field] &&
                localSlot &&
                typeof localSlot[field] === "string" &&
                isDeviceOnlyAssetUrl(localSlot[field] as string)
              ) {
                merged[field] = localSlot[field];
              }
            }
            return merged;
          })
        : undefined;

      const applyFontAndMigration = () => {
        if (remote.font) {
          try {
            localStorage.setItem(STORAGE_KEYS.FONT, remote.font);
          } catch {}
          applyUserFont(remote.font);
        }
        if (migratedRemote) {
          // Сразу перезаписываем очищенную кастомизацию в облако, чтобы старые поля
          // (например, miniPlayerShape: "capsule") больше не возвращались после рестарта.
          notifySettingsDirty();
        }
      };

      if (hasRemoteCustomization) {
        migratedRemote = hasLegacyCustomizationFields(remote.customization);
        const sanitized = sanitizeConfig(remote.customization);
        // imageLibrary намеренно не синхронизируется в облако — сохраняем локальную галерею устройства.
        const remoteObj = remote.customization as Record<string, unknown>;
        if (!Array.isArray(remoteObj.imageLibrary)) {
          sanitized.imageLibrary = localBase.imageLibrary;
        }
        // Device-only локальные обои/ассеты вырезаются при отправке в облако:
        // сохраняем локальные значения этого устройства, если с сервера пришло null,
        // и никогда не применяем чужие device-only URL с другого устройства.
        const localTheme = localBase.theme;
        const themeFields = [
          "wallpaperData",
          "customTrackArt",
          "customCursor",
          "customCursorSourceUrl",
          "customThumb",
        ] as const;
        for (const field of themeFields) {
          const remoteVal = sanitized.theme[field];
          if (typeof remoteVal === "string" && isDeviceOnlyAssetUrl(remoteVal)) {
            sanitized.theme[field] = null;
          }
          const localVal = localTheme[field];
          if (!sanitized.theme[field] && typeof localVal === "string" && isDeviceOnlyAssetUrl(localVal)) {
            sanitized.theme[field] = localVal;
          }
        }
        const commitCloud = () => {
          if (accountGenRef.current !== acctGen || cloudCommitGenRef.current !== cloudGen) return;
          const canCommitConfig = configLoadGenRef.current === cfgGen;
          const canCommitPresets =
            Boolean(sanitizedPresets) && presetsLoadGenRef.current === presetsGen;

          if (canCommitConfig) {
            clearRetryTimer();
            savedConfigRef.current = sanitized;
            setSavedConfig(sanitized);
            try {
              localStorage.setItem(STORAGE_KEY, JSON.stringify(sanitized));
            } catch {}
            configLoadedRef.current = true;
          }

          if (canCommitPresets && sanitizedPresets) {
            userPresetsRef.current = sanitizedPresets;
            setUserPresets(sanitizedPresets);
            try {
              localStorage.setItem(USER_PRESETS_KEY, JSON.stringify(sanitizedPresets));
            } catch {}
          }

          if (canCommitConfig && canCommitPresets && sanitizedPresets) {
            pendingPresetsSaveRef.current = false;
            void api.saveCustomization(sanitized, sanitizedPresets).catch(() => {});
          } else if (canCommitConfig) {
            const shouldFlushPresets = pendingPresetsSaveRef.current;
            pendingPresetsSaveRef.current = false;
            void api
              .saveCustomization(sanitized, shouldFlushPresets ? userPresetsRef.current : undefined)
              .catch(() => {});
          } else if (canCommitPresets && sanitizedPresets) {
            if (configLoadedRef.current) {
              pendingPresetsSaveRef.current = false;
              void api
                .saveCustomization(
                  prePreviewConfigRef.current ?? savedConfigRef.current,
                  sanitizedPresets,
                )
                .catch(() => {});
            } else {
              pendingPresetsSaveRef.current = true;
            }
          }

          if (!canCommitConfig) {
            migratedRemote = false;
          }
          applyFontAndMigration();
        };
        if (sanitized.theme.skin) {
          void loadSkin(sanitized.theme.skin).catch(() => {}).finally(commitCloud);
        } else {
          commitCloud();
        }
        return;
      }

      // Облако не принесло кастомизацию: отложенная (250 мс) локальная правка не должна потеряться.
      if (hadPendingSave && !prevBackup) {
        try {
          localStorage.setItem(STORAGE_KEY, JSON.stringify(savedConfigRef.current));
        } catch {}
        if (configLoadedRef.current) {
          void api.saveCustomization(savedConfigRef.current).catch(() => {});
        }
        notifySettingsDirty();
      }
      if (sanitizedPresets) {
        userPresetsRef.current = sanitizedPresets;
        setUserPresets(sanitizedPresets);
        try {
          localStorage.setItem(USER_PRESETS_KEY, JSON.stringify(sanitizedPresets));
        } catch {}
        if (configLoadedRef.current) {
          void api
            .saveCustomization(prePreviewConfigRef.current ?? savedConfigRef.current, sanitizedPresets)
            .catch(() => {});
        } else {
          pendingPresetsSaveRef.current = true;
        }
      }
      applyFontAndMigration();
    });
  }, [
    cancelPendingSave,
    clearRetryTimer,
    configLoadGenRef,
    configLoadedRef,
    pendingPresetsSaveRef,
    prePreviewConfigRef,
    presetsLoadGenRef,
    previewPresetRef,
    savedConfigRef,
    setPrePreviewConfig,
    setPreviewPreset,
    setSavedConfig,
    setUserPresets,
    userPresetsRef,
  ]);

  // Сбрасываем/перезагружаем in-memory кастомизацию и пресеты при смене аккаунта (logout/login/guest)
  useEffect(() => {
    return onAppEvent("vessel:account-changed", (detail) => {
      const reason = detail?.reason;
      const acctGen = ++accountGenRef.current;
      cloudCommitGenRef.current += 1;
      configLoadGenRef.current += 1;
      presetsLoadGenRef.current += 1;
      configLoadedRef.current = false;
      pendingPresetsSaveRef.current = false;
      clearRetryTimer();
      // Отменяем любой отложенный debounce-таймер до смены аккаунта, чтобы старый конфиг не перетёр новый.
      cancelPendingSave();
      const def = sanitizeConfig(DEFAULT_CUSTOMIZATION);
      savedConfigRef.current = def;
      userPresetsRef.current = [null, null, null];
      try {
        localStorage.removeItem(STORAGE_KEY);
        localStorage.removeItem(STORAGE_KEYS.CUSTOMIZATION_LEGACY);
        localStorage.removeItem(USER_PRESETS_KEY);
        localStorage.removeItem(STORAGE_KEYS.LAST_CUSTOM_PALETTE);
      } catch {}

      previewPresetRef.current = null;
      prePreviewConfigRef.current = null;
      setPreviewPreset(null);
      setPrePreviewConfig(null);
      setSavedConfig(def);
      setUserPresets([null, null, null]);
      if (typeof document !== "undefined") {
        applyUserFont("Inter");
      }

      if (reason === "logout") {
        return;
      }

      // При входе или переключении на гостя сбрасываем прежнее состояние в памяти и перечитываем из Rust
      loadFromRust(acctGen, true);
    });
  }, [
    cancelPendingSave,
    clearRetryTimer,
    configLoadGenRef,
    configLoadedRef,
    loadFromRust,
    pendingPresetsSaveRef,
    prePreviewConfigRef,
    presetsLoadGenRef,
    previewPresetRef,
    savedConfigRef,
    setPrePreviewConfig,
    setPreviewPreset,
    setSavedConfig,
    setUserPresets,
    userPresetsRef,
  ]);

  return { systemPrefersDark };
}
