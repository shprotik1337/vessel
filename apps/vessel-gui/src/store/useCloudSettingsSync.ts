import { useCallback, useEffect, useRef } from "react";
import * as api from "../api/commands";
import { emitAppEvent, onAppEvent } from "../lib/appEvents";
import { notifyPlaybackSettingsChanged, STORAGE_KEYS } from "../lib/storageKeys";

import { canonicalJsonEqual, mergeCloudSettingsOnConflict } from "./cloudSettingsMerge";

export { mergeCloudSettingsOnConflict };

function safeStorageGet(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function safeStorageSet(key: string, value: string): void {
  try {
    localStorage.setItem(key, value);
  } catch {}
}

function parseCrossfadeSec(raw: string | null): number {
  const parsed = raw !== null && raw.trim() !== "" ? Number(raw) : NaN;
  return Number.isFinite(parsed)
    ? Math.min(30, Math.max(0, Math.round(parsed)))
    : 5;
}

export function isDeviceOnlyAssetUrl(url: string): boolean {
  const trimmed = url.trim();
  const lower = trimmed.toLowerCase();
  if (
    lower.startsWith("asset:") ||
    /^https?:\/\/asset\.localhost(?:[/:?#]|$)/.test(lower) ||
    lower.startsWith("blob:") ||
    lower.startsWith("file:") ||
    /^vessel-img:\/\/local-wallpaper(?:[/?#]|$)/.test(lower) ||
    /^https?:\/\/vessel-img\.localhost\/local-wallpaper(?:[/?#]|$)/.test(lower)
  ) {
    return true;
  }
  try {
    const parsed = new URL(trimmed);
    const protocol = parsed.protocol.toLowerCase();
    const host = parsed.hostname.toLowerCase();
    if (
      protocol === "file:" ||
      protocol === "blob:" ||
      protocol === "asset:" ||
      ((protocol === "http:" || protocol === "https:") && host === "asset.localhost")
    ) {
      return true;
    }
    const isVesselImg =
      protocol === "vessel-img:" ||
      ((protocol === "http:" || protocol === "https:") && host === "vessel-img.localhost");
    if (!isVesselImg) return false;
    if (
      (protocol === "vessel-img:" && host === "local-wallpaper") ||
      parsed.pathname === "/local-wallpaper" ||
      parsed.pathname.startsWith("/local-wallpaper/")
    ) {
      return true;
    }
    for (const [key, value] of parsed.searchParams.entries()) {
      const lowerKey = key.toLowerCase();
      if (lowerKey === "file") return true;
      if (lowerKey === "url" && value.trim().toLowerCase().startsWith("file:")) {
        return true;
      }
    }
    return false;
  } catch {
    const isVesselImg =
      /^https?:\/\/vessel-img\.localhost(?:[/:?#]|$)/.test(lower) ||
      lower.startsWith("vessel-img://");
    if (!isVesselImg) return false;
    return (
      /[?&]file(?:=|&|$)/.test(lower) ||
      /[?&]url=(?:%20|\s)*file(?::|%3a)/.test(lower)
    );
  }
}

function sanitizeCustomizationForCloud(raw: unknown): unknown {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return raw;
  const copy: Record<string, unknown> = { ...(raw as Record<string, unknown>) };
  // Не отправляем в облако локальную библиотеку изображений и device-only пути (?file=..., blob:, file://)
  delete copy.imageLibrary;
  if (typeof copy.wallpaperData === "string" && isDeviceOnlyAssetUrl(copy.wallpaperData)) {
    copy.wallpaperData = null;
  }
  if (copy.theme && typeof copy.theme === "object" && !Array.isArray(copy.theme)) {
    const themeCopy: Record<string, unknown> = { ...(copy.theme as Record<string, unknown>) };
    for (const field of [
      "wallpaperData",
      "customTrackArt",
      "customCursor",
      "customCursorSourceUrl",
      "customThumb",
    ]) {
      if (typeof themeCopy[field] === "string" && isDeviceOnlyAssetUrl(themeCopy[field] as string)) {
        themeCopy[field] = null;
      }
    }
    copy.theme = themeCopy;
  }
  return copy;
}

function sanitizeUserPresetsForCloud(raw: unknown): unknown {
  if (!Array.isArray(raw)) return raw;
  return raw.map((slot) => {
    if (!slot || typeof slot !== "object" || Array.isArray(slot)) return slot;
    const copy: Record<string, unknown> = { ...(slot as Record<string, unknown>) };
    for (const field of [
      "wallpaperData",
      "customTrackArt",
      "customCursor",
      "customCursorSourceUrl",
      "customThumb",
    ]) {
      if (typeof copy[field] === "string" && isDeviceOnlyAssetUrl(copy[field] as string)) {
        copy[field] = null;
      }
    }
    return copy;
  });
}

function isVersionConflictError(err: unknown): boolean {
  const msg = (err instanceof Error ? err.message : String(err ?? "")).toLowerCase();
  return msg.includes("409") || msg.includes("conflict") || msg.includes("конфликт") || msg.includes("version");
}

/**
 * Синхронизация пользовательских настроек (кастомизация, пресеты, кроссфейд, AGC)
 * с облачным профилем Vessel: сериализованный push, дебаунс и conflict-safe merge.
 */
export function useCloudSettingsSync(isAuthenticated: boolean) {
  const versionRef = useRef<number>(0);
  const lastSyncedRef = useRef<api.SyncedUserSettings | null>(null);
  const hydratedRef = useRef<boolean>(false);
  const saveTimerRef = useRef<number | null>(null);
  const inFlightPushRef = useRef<Promise<void> | null>(null);
  const pendingResyncRef = useRef<boolean>(false);
  const syncGenRef = useRef<number>(0);
  const isAuthenticatedRef = useRef<boolean>(isAuthenticated);
  isAuthenticatedRef.current = isAuthenticated;

  const buildLocalSettingsSnapshot = useCallback((): api.SyncedUserSettings => {
    const customRaw = safeStorageGet(STORAGE_KEYS.CUSTOMIZATION);
    let customParsed: unknown = null;
    if (customRaw) {
      try {
        customParsed = sanitizeCustomizationForCloud(JSON.parse(customRaw));
      } catch {}
    }
    const presetsRaw = safeStorageGet(STORAGE_KEYS.USER_PRESETS);
    let presetsParsed: unknown = null;
    if (presetsRaw) {
      try {
        presetsParsed = sanitizeUserPresetsForCloud(JSON.parse(presetsRaw));
      } catch {}
    }
    const crossfadeSec = parseCrossfadeSec(safeStorageGet(STORAGE_KEYS.CROSSFADE_SEC));
    return {
      schema_version: 2,
      customization: customParsed,
      user_presets: presetsParsed,
      font: safeStorageGet(STORAGE_KEYS.FONT) || undefined,
      auto_similar: safeStorageGet(STORAGE_KEYS.AUTO_SIMILAR) !== "false",
      audio_agc: safeStorageGet(STORAGE_KEYS.AUDIO_AGC) === "true",
      autoplay_last: safeStorageGet(STORAGE_KEYS.AUTOPLAY_LAST) === "true",
      crossfade_enabled: safeStorageGet(STORAGE_KEYS.CROSSFADE_ENABLED) === "true",
      crossfade_sec: crossfadeSec,
    };
  }, []);

  const applySyncedSettingsToLocal = useCallback(
    (synced: api.SyncedUserSettings) => {
      emitAppEvent("vessel:cloud-settings-synced", synced);
      let playbackChanged = false;
      if (typeof synced.auto_similar === "boolean") {
        safeStorageSet(STORAGE_KEYS.AUTO_SIMILAR, String(synced.auto_similar));
        playbackChanged = true;
      }
      if (typeof synced.audio_agc === "boolean") {
        safeStorageSet(STORAGE_KEYS.AUDIO_AGC, String(synced.audio_agc));
        void api.setAudioAgc(synced.audio_agc).catch(() => {});
        playbackChanged = true;
      }
      if (typeof synced.autoplay_last === "boolean") {
        safeStorageSet(STORAGE_KEYS.AUTOPLAY_LAST, String(synced.autoplay_last));
        playbackChanged = true;
      }
      let crossfadeUpdated = false;
      if (typeof synced.crossfade_sec === "number" && Number.isFinite(synced.crossfade_sec)) {
        const clampedSec = Math.min(30, Math.max(0, Math.round(synced.crossfade_sec)));
        safeStorageSet(STORAGE_KEYS.CROSSFADE_SEC, String(clampedSec));
        crossfadeUpdated = true;
        playbackChanged = true;
      }
      if (typeof synced.crossfade_enabled === "boolean") {
        safeStorageSet(STORAGE_KEYS.CROSSFADE_ENABLED, String(synced.crossfade_enabled));
        crossfadeUpdated = true;
        playbackChanged = true;
      }
      if (crossfadeUpdated) {
        const effectiveEnabled =
          typeof synced.crossfade_enabled === "boolean"
            ? synced.crossfade_enabled
            : safeStorageGet(STORAGE_KEYS.CROSSFADE_ENABLED) === "true";
        if (!effectiveEnabled) {
          void api.setCrossfade(0).catch(() => {});
        } else {
          const clampedSec =
            typeof synced.crossfade_sec === "number" && Number.isFinite(synced.crossfade_sec)
              ? Math.min(30, Math.max(0, Math.round(synced.crossfade_sec)))
              : parseCrossfadeSec(safeStorageGet(STORAGE_KEYS.CROSSFADE_SEC));
          void api.setCrossfade(clampedSec * 1000).catch(() => {});
        }
      }
      if (playbackChanged) {
        notifyPlaybackSettingsChanged();
      }
    },
    [],
  );

  const executeSinglePush = useCallback(async (settingsOverride?: ReturnType<typeof buildLocalSettingsSnapshot>) => {
    if (!isAuthenticatedRef.current || !hydratedRef.current) return;
    const gen = syncGenRef.current;
    const settings = settingsOverride ?? buildLocalSettingsSnapshot();
    try {
      const saved = await api.authSaveUserSettings({
        settings,
        expected_version: versionRef.current,
      });
      if (syncGenRef.current !== gen || !isAuthenticatedRef.current) return;
      if (saved && typeof saved.version === "number") {
        versionRef.current = saved.version;
      }
      lastSyncedRef.current = settings;
    } catch (pushErr) {
      if (syncGenRef.current !== gen || !isAuthenticatedRef.current) return;
      if (!isVersionConflictError(pushErr)) {
        console.warn("[vessel] cloud settings push failed (non-conflict):", pushErr);
        return;
      }
      try {
        const latest = await api.authGetUserSettings();
        if (syncGenRef.current !== gen || !isAuthenticatedRef.current) return;
        versionRef.current = latest.version ?? versionRef.current;
        const merged = mergeCloudSettingsOnConflict(
          lastSyncedRef.current,
          settings,
          latest.settings,
        );
        const retried = await api.authSaveUserSettings({
          settings: merged,
          expected_version: versionRef.current,
        });
        if (syncGenRef.current !== gen || !isAuthenticatedRef.current) return;
        if (retried && typeof retried.version === "number") {
          versionRef.current = retried.version;
        }
        lastSyncedRef.current = merged;
        if (!canonicalJsonEqual(merged, settings)) {
          applySyncedSettingsToLocal(merged);
        }
      } catch (retryErr) {
        if (syncGenRef.current === gen) {
          console.warn("[vessel] cloud settings save skipped:", retryErr);
        }
      }
    }
  }, [applySyncedSettingsToLocal, buildLocalSettingsSnapshot]);

  const pushCloudSettings = useCallback(async () => {
    if (inFlightPushRef.current) {
      pendingResyncRef.current = true;
      return;
    }
    const runGen = syncGenRef.current;
    let run: Promise<void> | null = null;
    run = (async () => {
      try {
        await executeSinglePush();
        while (
          pendingResyncRef.current &&
          isAuthenticatedRef.current &&
          syncGenRef.current === runGen
        ) {
          pendingResyncRef.current = false;
          await executeSinglePush();
        }
      } finally {
        if (inFlightPushRef.current === run) {
          inFlightPushRef.current = null;
        }
      }
    })();
    inFlightPushRef.current = run;
    await run;
  }, [executeSinglePush]);

  useEffect(() => {
    const onDirty = () => {
      if (!isAuthenticatedRef.current || !hydratedRef.current) return;
      if (saveTimerRef.current !== null) {
        window.clearTimeout(saveTimerRef.current);
      }
      saveTimerRef.current = window.setTimeout(() => {
        saveTimerRef.current = null;
        void pushCloudSettings();
      }, 1200);
    };
    const offDirty = onAppEvent("vessel:settings-dirty", onDirty);
    return () => {
      offDirty();
      if (saveTimerRef.current !== null) {
        window.clearTimeout(saveTimerRef.current);
        saveTimerRef.current = null;
      }
    };
  }, [pushCloudSettings]);

  const syncCloudSettings = useCallback(async (forceAuthenticated = false) => {
    const gen = ++syncGenRef.current;
    pendingResyncRef.current = false;
    if (saveTimerRef.current !== null) {
      window.clearTimeout(saveTimerRef.current);
      saveTimerRef.current = null;
    }
    const activePush = inFlightPushRef.current;
    if (activePush) {
      try {
        await activePush;
      } catch {}
      if (syncGenRef.current !== gen || (!forceAuthenticated && !isAuthenticatedRef.current)) return;
    }
    let run: Promise<void> | null = null;
    // Merge-результат отправляем как есть: локальный localStorage (кастомизация со скином) может
    // ещё не успеть обновиться из-за асинхронного loadSkin и затёр бы более новую удалённую версию.
    let pushOverride: ReturnType<typeof buildLocalSettingsSnapshot> | null = null;
    const doSync = async () => {
      try {
        const local = buildLocalSettingsSnapshot();
        const resp = await api.authSyncSettings(local);
        if (syncGenRef.current !== gen || (!forceAuthenticated && !isAuthenticatedRef.current)) return;
        if (resp && typeof resp.version === "number") {
          if (resp.version < versionRef.current) return;
          versionRef.current = resp.version;
        }
        hydratedRef.current = true;
        if (resp && resp.settings) {
          lastSyncedRef.current = resp.settings;
          const current = buildLocalSettingsSnapshot();
          if (canonicalJsonEqual(current, local)) {
            applySyncedSettingsToLocal(resp.settings);
          } else {
            // Пользователь изменил настройки, пока шёл sync: 3-way merge вместо затирания свежей правки,
            // затем дожимаем результат обычным push.
            const merged = mergeCloudSettingsOnConflict(local, current, resp.settings);
            applySyncedSettingsToLocal(merged);
            pushOverride = merged;
            pendingResyncRef.current = true;
          }
        }
      } catch (e) {
        if (syncGenRef.current !== gen) return;
        console.warn("[vessel] settings sync warning:", e);
      }
    };
    run = (async () => {
      try {
        await doSync();
        // Дренаж отложенных push'ей — после любого исхода sync (в т.ч. ошибки/раннего выхода).
        while (
          pendingResyncRef.current &&
          isAuthenticatedRef.current &&
          syncGenRef.current === gen
        ) {
          pendingResyncRef.current = false;
          const override = pushOverride;
          pushOverride = null;
          await executeSinglePush(override ?? undefined);
        }
      } finally {
        if (inFlightPushRef.current === run) {
          inFlightPushRef.current = null;
        }
      }
    })();
    // Пока идёт sync, любые push'и откладываются (pendingResyncRef) и не гоняются параллельно с ним.
    inFlightPushRef.current = run;
    await run;
  }, [applySyncedSettingsToLocal, buildLocalSettingsSnapshot, executeSinglePush]);

  const resetCloudSettingsSync = useCallback(() => {
    syncGenRef.current += 1;
    versionRef.current = 0;
    lastSyncedRef.current = null;
    hydratedRef.current = false;
    pendingResyncRef.current = false;
    inFlightPushRef.current = null;
    if (saveTimerRef.current !== null) {
      window.clearTimeout(saveTimerRef.current);
      saveTimerRef.current = null;
    }
  }, []);

  return { syncCloudSettings, resetCloudSettingsSync };
}
