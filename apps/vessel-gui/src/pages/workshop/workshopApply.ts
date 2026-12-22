import * as api from "../../api/commands";
import type { WorkshopItem } from "../../api/commands/workshop";
import { workshopMediaUrl } from "../../api/commands/workshop";
import {
  buildCursorDataUrl,
  sanitizeConfig,
  STORAGE_KEY,
  type CustomizationConfig,
} from "../../customization";
import { applyUserFont } from "../../lib/utils";
import { STORAGE_KEYS } from "../../lib/storageKeys";
import {
  defaultEqBand,
  loadStoredEqualizer,
  saveStoredEqualizer,
  clampPreampDb,
  clampSpeedRate,
  EQ_MAX_CUSTOM_PRESETS,
  SPEED_PRESETS,
  type EqCustomPreset,
  type EqualizerStoredState,
  type SpeedMode,
} from "../../components/player/equalizerData";
import { syncEqualizer } from "../../components/player/equalizerSync";
import type { EqBand } from "../../components/player/equalizerResponse";

const WORKSHOP_BACKUP_KEY = STORAGE_KEYS.WORKSHOP_BACKUP;
const WORKSHOP_LOCAL_INSTALLED_KEY = STORAGE_KEYS.WORKSHOP_INSTALLED;

export interface WorkshopLocalSnapshot {
  config: CustomizationConfig;
  scale: number;
  font: string;
  equalizer: EqualizerStoredState;
}

export interface WorkshopLocalMeta {
  kind: WorkshopItem["kind"];
  wallpaperMediaId?: string | null;
  extraMediaIds?: string[];
  eqPresetId?: string;
  appliedConfig?: CustomizationConfig;
  appliedScale?: number;
  appliedFont?: string;
  /** Персональный снапшот ДО установки именно этой работы (чтобы удаление не ломало чужие правки). */
  previousSnapshot?: WorkshopLocalSnapshot;
}

export function loadLocalInstalledMeta(): Record<string, WorkshopLocalMeta> {
  try {
    const raw = localStorage.getItem(WORKSHOP_LOCAL_INSTALLED_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw);
    if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) {
      return parsed as Record<string, WorkshopLocalMeta>;
    }
  } catch {}
  return {};
}

export function saveLocalInstalledMeta(map: Record<string, WorkshopLocalMeta>): void {
  try {
    localStorage.setItem(WORKSHOP_LOCAL_INSTALLED_KEY, JSON.stringify(map));
  } catch {}
}

export function captureLocalSnapshot(config: CustomizationConfig): WorkshopLocalSnapshot {
  const savedScale = Number(
    localStorage.getItem(STORAGE_KEYS.SCALE) ||
      localStorage.getItem(STORAGE_KEYS.SCALE_WINDOWED) ||
      "100",
  );
  const scale = Number.isFinite(savedScale) && savedScale >= 75 && savedScale <= 150 ? savedScale : 100;
  const font = localStorage.getItem(STORAGE_KEYS.FONT) || "Inter";
  return {
    config: JSON.parse(JSON.stringify(config)) as CustomizationConfig,
    scale,
    font,
    equalizer: loadStoredEqualizer(),
  };
}

export function saveBackupIfMissing(config: CustomizationConfig): void {
  try {
    if (!localStorage.getItem(WORKSHOP_BACKUP_KEY)) {
      localStorage.setItem(WORKSHOP_BACKUP_KEY, JSON.stringify(captureLocalSnapshot(config)));
    }
  } catch {}
}

function isValidEqBand(raw: unknown): raw is EqBand {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return false;
  const band = raw as Record<string, unknown>;
  return (
    typeof band.frequency === "number" &&
    Number.isFinite(band.frequency) &&
    typeof band.gainDb === "number" &&
    Number.isFinite(band.gainDb) &&
    typeof band.q === "number" &&
    Number.isFinite(band.q)
  );
}

const VALID_SPEED_MODES = new Set<SpeedMode>(["slowed", "default", "speed", "custom"]);

export function loadBackupSnapshot(): WorkshopLocalSnapshot | null {
  try {
    const raw = localStorage.getItem(WORKSHOP_BACKUP_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as Record<string, unknown> | null;
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
      return null;
    }
    const cfg = parsed.config as Record<string, unknown> | null | undefined;
    if (
      !cfg ||
      typeof cfg !== "object" ||
      Array.isArray(cfg) ||
      !cfg.theme ||
      typeof cfg.theme !== "object" ||
      Array.isArray(cfg.theme)
    ) {
      return null;
    }
    const eq = parsed.equalizer as Record<string, unknown> | null | undefined;
    if (
      !eq ||
      typeof eq !== "object" ||
      Array.isArray(eq) ||
      typeof eq.enabled !== "boolean" ||
      !Array.isArray(eq.bands) ||
      eq.bands.length !== 11 ||
      !eq.bands.every(isValidEqBand)
    ) {
      return null;
    }
    if (
      eq.preampDb !== undefined &&
      (typeof eq.preampDb !== "number" || !Number.isFinite(eq.preampDb))
    ) {
      return null;
    }
    const preampDb = eq.preampDb === undefined ? 0 : clampPreampDb(eq.preampDb);

    let speedMode: SpeedMode = "default";
    if (eq.speedMode !== undefined) {
      if (typeof eq.speedMode !== "string" || !VALID_SPEED_MODES.has(eq.speedMode as SpeedMode)) {
        return null;
      }
      speedMode = eq.speedMode as SpeedMode;
    }

    let playbackRate: number;
    if (eq.playbackRate === undefined) {
      playbackRate = speedMode === "custom" ? 1.0 : SPEED_PRESETS[speedMode];
    } else if (typeof eq.playbackRate === "number" && Number.isFinite(eq.playbackRate)) {
      playbackRate = clampSpeedRate(eq.playbackRate);
    } else {
      return null;
    }

    let customPresets: EqCustomPreset[] = [];
    if (eq.customPresets !== undefined) {
      if (!Array.isArray(eq.customPresets)) {
        return null;
      }
      customPresets = eq.customPresets
        .slice(0, EQ_MAX_CUSTOM_PRESETS)
        .flatMap((entry): EqCustomPreset[] => {
          if (!entry || typeof entry !== "object" || Array.isArray(entry)) return [];
          const rec = entry as Record<string, unknown>;
          if (
            typeof rec.id !== "string" ||
            typeof rec.name !== "string" ||
            !Array.isArray(rec.bands) ||
            rec.bands.length !== 11 ||
            !rec.bands.every(isValidEqBand)
          ) {
            return [];
          }
          return [
            {
              id: rec.id,
              name: rec.name,
              bands: rec.bands.map((b) => ({
                frequency: b.frequency,
                gainDb: b.gainDb,
                q: b.q,
              })),
            },
          ];
        });
    }

    const scale =
      typeof parsed.scale === "number" &&
      Number.isFinite(parsed.scale) &&
      parsed.scale >= 75 &&
      parsed.scale <= 150
        ? parsed.scale
        : 100;
    const font =
      typeof parsed.font === "string" &&
      parsed.font.trim().length > 0 &&
      parsed.font.trim().length <= 64
        ? parsed.font.trim()
        : "Inter";

    return {
      config: cfg as unknown as CustomizationConfig,
      scale,
      font,
      equalizer: {
        enabled: eq.enabled,
        bands: eq.bands.map((b) => ({
          frequency: b.frequency,
          gainDb: b.gainDb,
          q: b.q,
        })),
        preampDb,
        speedMode,
        playbackRate,
        customPresets,
      },
    };
  } catch {
    return null;
  }
}

export function clearBackupSnapshot(): void {
  try {
    localStorage.removeItem(WORKSHOP_BACKUP_KEY);
  } catch {}
}

export function applyScaleAndFont(scale: number | undefined, font: string | undefined, persist: boolean): void {
  if (typeof scale === "number" && Number.isFinite(scale) && scale >= 75 && scale <= 150) {
    const rounded = Math.round(scale);
    if (persist) {
      try {
        localStorage.setItem(STORAGE_KEYS.SCALE, String(rounded));
        localStorage.removeItem(STORAGE_KEYS.SCALE_FULLSCREEN);
        localStorage.removeItem(STORAGE_KEYS.SCALE_WINDOWED);
      } catch {}
    }
    void api.windowSetZoom(rounded / 100).catch(() => {});
  }
  if (typeof font === "string" && font.trim().length > 0 && font.trim().length <= 64) {
    const clean = font.trim();
    if (persist) {
      try {
        localStorage.setItem(STORAGE_KEYS.FONT, clean);
      } catch {}
    }
    applyUserFont(clean);
  }
}

export function eqBandsSignature(bands: EqBand[]): string {
  return bands
    .map((b) => `${Math.round(b.frequency)}:${Math.round(b.gainDb * 10)}:${Math.round(b.q * 100)}`)
    .join("|");
}

export function dedupeEqCustomPresets(presets: EqCustomPreset[]): EqCustomPreset[] {
  const seen = new Set<string>();
  const out: EqCustomPreset[] = [];
  for (const p of presets) {
    const key = `${p.name.trim().toLowerCase()}::${eqBandsSignature(p.bands)}`;
    if (seen.has(key)) continue;
    seen.add(key);
    out.push(p);
  }
  return out;
}

export function extractEqBandsFromPayload(payload: Record<string, unknown>): {
  bands: EqBand[];
  preampDb: number;
} | null {
  const rawPoints = payload.band_points;
  let bands: EqBand[] | null = null;

  if (Array.isArray(rawPoints) && rawPoints.length === 11) {
    const parsedPoints: EqBand[] = [];
    let valid = true;
    for (let i = 0; i < 11; i++) {
      const pt = rawPoints[i] as Record<string, unknown> | null;
      if (!pt || typeof pt !== "object") {
        valid = false;
        break;
      }
      const freq = typeof pt.frequency === "number" && Number.isFinite(pt.frequency) ? pt.frequency : null;
      const gain = typeof pt.gainDb === "number" && Number.isFinite(pt.gainDb) ? pt.gainDb : null;
      const q = typeof pt.q === "number" && Number.isFinite(pt.q) ? pt.q : 0.7071;
      if (freq === null || gain === null) {
        valid = false;
        break;
      }
      parsedPoints.push({
        frequency: Math.round(Math.max(20, Math.min(20480, freq)) * 10) / 10,
        gainDb: Math.round(Math.max(-12, Math.min(12, gain)) * 10) / 10,
        q: Math.round(Math.max(0.1, Math.min(12, q)) * 1000) / 1000,
      });
    }
    if (valid) bands = parsedPoints;
  }

  if (!bands) {
    const rawBands = payload.bands;
    if (!Array.isArray(rawBands) || rawBands.length !== 11) return null;
    bands = rawBands.map((v, idx) => {
      const base = defaultEqBand(idx);
      const num = typeof v === "number" && Number.isFinite(v) ? Math.max(-12, Math.min(12, v)) : 0;
      return { ...base, gainDb: Math.round(num * 10) / 10 };
    });
  }

  const rawPreamp = typeof payload.preamp === "number" && Number.isFinite(payload.preamp) ? payload.preamp : 0;
  return {
    bands,
    preampDb: clampPreampDb(rawPreamp),
  };
}

export function capturePresetPayloadFromConfig(
  config: CustomizationConfig,
  scale: number,
  font: string,
  includeEqualizer: boolean,
): Record<string, unknown> {
  const cloned = JSON.parse(JSON.stringify(config)) as CustomizationConfig;
  // Не включаем приватные/локальные пути: скин, локальные пути обоев/ассетов, локальную галерею.
  cloned.theme.skin = null;
  cloned.theme.wallpaperData = null;
  cloned.theme.customTrackArt = null;
  cloned.theme.customCursor = null;
  cloned.theme.customCursorSourceUrl = null;
  cloned.theme.customThumb = null;
  delete cloned.imageLibrary;

  const safeScale = Number.isFinite(scale) && scale >= 75 && scale <= 150 ? scale : 100;
  const safeFont = font && font.trim() ? font.trim() : "Inter";

  const payload: Record<string, unknown> = {
    version: 1,
    customization: cloned,
    scale: safeScale,
    font: safeFont,
  };

  if (includeEqualizer) {
    const eq = loadStoredEqualizer();
    payload.equalizer = {
      bands: eq.bands.map((b) => Math.round(b.gainDb * 10) / 10),
      preamp: eq.preampDb,
    };
  }
  return payload;
}

export function captureCurrentPresetPayload(
  config: CustomizationConfig,
  includeEqualizer: boolean,
): Record<string, unknown> {
  const savedScale = Number(
    localStorage.getItem(STORAGE_KEYS.SCALE) ||
      localStorage.getItem(STORAGE_KEYS.SCALE_WINDOWED) ||
      "100",
  );
  const scale = Number.isFinite(savedScale) && savedScale >= 75 && savedScale <= 150 ? savedScale : 100;
  const font = localStorage.getItem(STORAGE_KEYS.FONT) || "Inter";
  return capturePresetPayloadFromConfig(config, scale, font, includeEqualizer);
}

export function captureCurrentEqualizerPayload(): Record<string, unknown> {
  const eq = loadStoredEqualizer();
  return {
    bands: eq.bands.map((b) => Math.round(b.gainDb * 10) / 10),
    preamp: eq.preampDb,
  };
}

export async function applyWorkshopItem(
  item: WorkshopItem,
  currentConfig: CustomizationConfig,
  replaceConfig: (next: CustomizationConfig, persist?: boolean) => void,
  options: { preview: boolean; isCancelled?: () => boolean; onBeforeMutate?: () => void },
): Promise<WorkshopLocalMeta> {
  const persist = !options.preview;
  const checkCancelled = () => Boolean(options.isCancelled?.());

  if (checkCancelled()) {
    return { kind: item.kind };
  }

  if (item.kind === "wallpaper") {
    const mediaId = item.wallpaper_media_id || item.preview_media_ids[0] || null;
    if (!mediaId) {
      throw new Error("У этой работы отсутствует изображение фона");
    }
    const wallpaperUrl = persist
      ? await api.workshopDownloadWallpaper(mediaId)
      : workshopMediaUrl(mediaId);
    if (checkCancelled()) {
      return { kind: "wallpaper", wallpaperMediaId: mediaId };
    }
    const blur = typeof item.payload?.wallpaperBlur === "number" ? item.payload.wallpaperBlur : currentConfig.theme.wallpaperBlur;
    const dim = typeof item.payload?.wallpaperDim === "number" ? item.payload.wallpaperDim : currentConfig.theme.wallpaperDim;

    const next = sanitizeConfig({
      ...currentConfig,
      theme: {
        ...currentConfig.theme,
        skin: null,
        wallpaperData: wallpaperUrl,
        wallpaperBlur: blur,
        wallpaperDim: dim,
      },
    });
    options.onBeforeMutate?.();
    replaceConfig(next, persist);
    return { kind: "wallpaper", wallpaperMediaId: mediaId, appliedConfig: next };
  }

  if (item.kind === "equalizer") {
    const parsed = extractEqBandsFromPayload(item.payload || {});
    if (!parsed) {
      throw new Error("Некорректные данные эквалайзера");
    }
    if (checkCancelled()) {
      return { kind: "equalizer" };
    }
    const eqState = loadStoredEqualizer();
    const presetId = `ws_${item.id.slice(0, 12)}`;
    const cleanTitle = item.title.trim().slice(0, 24);
    const incomingSig = eqBandsSignature(parsed.bands);

    // Не создаём дубль, если у пользователя уже сохранён точно такой же локальный пресет
    const existingDuplicate = eqState.customPresets.find(
      (p) =>
        p.id === presetId ||
        (p.name.trim().toLowerCase() === cleanTitle.toLowerCase() &&
          eqBandsSignature(p.bands) === incomingSig),
    );

    const nextCustomPresets = persist
      ? dedupeEqCustomPresets(
          existingDuplicate
            ? eqState.customPresets.map((p) =>
                p.id === existingDuplicate.id
                  ? { ...p, bands: parsed.bands }
                  : p,
              )
            : [
                ...eqState.customPresets.filter((p) => p.id !== presetId),
                {
                  id: presetId,
                  name: cleanTitle,
                  bands: parsed.bands,
                },
              ],
        ).slice(-12)
      : eqState.customPresets;

    const nextState: EqualizerStoredState = {
      ...eqState,
      enabled: true,
      bands: parsed.bands,
      preampDb: parsed.preampDb,
      customPresets: nextCustomPresets,
    };
    options.onBeforeMutate?.();
    if (persist) {
      saveStoredEqualizer(nextState);
    }
    syncEqualizer(true, parsed.bands);
    void api.setAudioPreamp(parsed.preampDb).catch(() => {});
    return { kind: "equalizer", eqPresetId: existingDuplicate?.id === presetId ? presetId : (existingDuplicate ? undefined : presetId) };
  }

  // Preset: полный визуальный снапшот настроек + опциональные ассеты (обои, обложка, курсор, ползунок)
  const rawCust = (item.payload?.customization && typeof item.payload.customization === "object"
    ? item.payload.customization
    : item.payload) as Partial<CustomizationConfig>;

  const resolveMedia = async (mediaId: string | null | undefined): Promise<string | null> => {
    if (!mediaId) return null;
    return persist ? await api.workshopDownloadWallpaper(mediaId) : workshopMediaUrl(mediaId);
  };

  const extraMedia =
    item.payload?.extra_media && typeof item.payload.extra_media === "object"
      ? (item.payload.extra_media as Record<string, string>)
      : {};

  const extraMediaIds = [extraMedia.custom_art, extraMedia.cursor, extraMedia.thumb].filter(
    (id): id is string => typeof id === "string" && id.trim().length > 0,
  );
  const cancelledPreset = (): WorkshopLocalMeta => ({
    kind: "preset",
    wallpaperMediaId: item.wallpaper_media_id,
    extraMediaIds,
  });

  const wallpaperUrl = await resolveMedia(item.wallpaper_media_id);
  if (checkCancelled()) return cancelledPreset();
  const customArtUrl = await resolveMedia(extraMedia.custom_art);
  if (checkCancelled()) return cancelledPreset();
  const cursorSourceUrl = await resolveMedia(extraMedia.cursor);
  if (checkCancelled()) return cancelledPreset();
  const customCursor = cursorSourceUrl ? await buildCursorDataUrl(cursorSourceUrl).catch(() => null) : null;
  if (checkCancelled()) return cancelledPreset();
  const customThumb = await resolveMedia(extraMedia.thumb);
  if (checkCancelled()) return cancelledPreset();

  const merged = sanitizeConfig({
    ...currentConfig,
    ...rawCust,
    theme: {
      ...currentConfig.theme,
      ...(rawCust.theme ?? {}),
      skin: null,
      wallpaperData: wallpaperUrl,
      customTrackArt: customArtUrl,
      customCursor,
      customCursorSourceUrl: cursorSourceUrl,
      customThumb,
    },
    sidebar: {
      ...currentConfig.sidebar,
      ...(rawCust.sidebar ?? {}),
    },
    player: {
      ...currentConfig.player,
      ...(rawCust.player ?? {}),
    },
    home: {
      ...currentConfig.home,
      ...(rawCust.home ?? {}),
    },
    imageLibrary: currentConfig.imageLibrary,
  });

  options.onBeforeMutate?.();
  replaceConfig(merged, persist);

  const scale = typeof item.payload?.scale === "number" ? item.payload.scale : undefined;
  const font = typeof item.payload?.font === "string" ? item.payload.font : undefined;
  applyScaleAndFont(scale, font, persist);

  if (item.payload?.equalizer && typeof item.payload.equalizer === "object") {
    const eqParsed = extractEqBandsFromPayload(item.payload.equalizer as Record<string, unknown>);
    if (eqParsed) {
      if (persist) {
        const cur = loadStoredEqualizer();
        saveStoredEqualizer({ ...cur, enabled: true, bands: eqParsed.bands, preampDb: eqParsed.preampDb });
      }
      syncEqualizer(true, eqParsed.bands);
      void api.setAudioPreamp(eqParsed.preampDb).catch(() => {});
    }
  }

  return {
    kind: "preset",
    wallpaperMediaId: item.wallpaper_media_id,
    extraMediaIds,
    appliedConfig: merged,
    appliedScale: scale,
    appliedFont: font,
  };
}

export function restoreLocalSnapshot(
  snapshot: WorkshopLocalSnapshot,
  replaceConfig: (next: CustomizationConfig, persist?: boolean) => void,
  persist: boolean,
  opts?: { skipSaveCustomizationIpc?: boolean },
): CustomizationConfig {
  const sanitized = sanitizeConfig(snapshot.config);
  const deferIpc = persist && Boolean(opts?.skipSaveCustomizationIpc);
  replaceConfig(sanitized, persist && !deferIpc);
  if (deferIpc) {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(sanitized));
    } catch {}
  }
  applyScaleAndFont(snapshot.scale, snapshot.font, persist);
  if (persist) {
    saveStoredEqualizer(snapshot.equalizer);
  }
  syncEqualizer(snapshot.equalizer.enabled, snapshot.equalizer.bands);
  void api.setAudioPreamp(snapshot.equalizer.preampDb).catch(() => {});
  return sanitized;
}

export function removeWorkshopEqPreset(presetId: string, previousEq?: EqualizerStoredState): void {
  const cur = loadStoredEqualizer();
  const removed = cur.customPresets.find((p) => p.id === presetId);
  const nextPresets = cur.customPresets.filter((p) => p.id !== presetId);
  const wasActive = removed ? eqBandsSignature(removed.bands) === eqBandsSignature(cur.bands) : false;

  if (wasActive && previousEq) {
    const restored: EqualizerStoredState = {
      ...previousEq,
      customPresets: nextPresets,
    };
    saveStoredEqualizer(restored);
    syncEqualizer(restored.enabled, restored.bands);
    void api.setAudioPreamp(restored.preampDb).catch(() => {});
    return;
  }
  if (wasActive) {
    const resetBands = Array.from({ length: 11 }, (_, idx) => defaultEqBand(idx));
    const resetState: EqualizerStoredState = {
      ...cur,
      enabled: false,
      bands: resetBands,
      preampDb: 0,
      customPresets: nextPresets,
    };
    saveStoredEqualizer(resetState);
    syncEqualizer(false, resetBands);
    void api.setAudioPreamp(0).catch(() => {});
    return;
  }
  if (nextPresets.length !== cur.customPresets.length) {
    saveStoredEqualizer({ ...cur, customPresets: nextPresets });
  }
}

export function formatDownloadsCount(count: number, lang: "ru" | "en"): string {
  if (lang === "en") {
    if (count >= 1_000_000) return `${(count / 1_000_000).toFixed(1).replace(/\.0$/, "")}M downloads`;
    if (count >= 1_000) return `${(count / 1_000).toFixed(1).replace(/\.0$/, "")}K downloads`;
    return `${count} ${count === 1 ? "download" : "downloads"}`;
  }
  if (count >= 1_000_000) {
    return `${(count / 1_000_000).toFixed(1).replace(/\.0$/, "").replace(".", ",")} млн скачиваний`;
  }
  if (count >= 1_000) {
    return `${(count / 1_000).toFixed(1).replace(/\.0$/, "").replace(".", ",")} тыс. скачиваний`;
  }
  const mod100 = count % 100;
  const mod10 = count % 10;
  if (mod100 >= 11 && mod100 <= 19) return `${count} скачиваний`;
  if (mod10 === 1) return `${count} скачивание`;
  if (mod10 >= 2 && mod10 <= 4) return `${count} скачивания`;
  return `${count} скачиваний`;
}

/** Адаптивно сжимает изображение (File или data URL) в WebP/JPEG под заданный лимит байт. */
export async function compressImageToDataUrl(
  source: File | string,
  maxBytes: number,
  maxDimension: number,
): Promise<string> {
  const dataUrl =
    typeof source === "string"
      ? source
      : await new Promise<string>((resolve, reject) => {
          const reader = new FileReader();
          reader.onload = () => resolve(String(reader.result || ""));
          reader.onerror = () => reject(new Error("Не удалось прочитать файл изображения"));
          reader.readAsDataURL(source);
        });

  const img = await new Promise<HTMLImageElement>((resolve, reject) => {
    const el = new Image();
    el.onload = () => resolve(el);
    el.onerror = () => reject(new Error("Файл не является корректным изображением"));
    el.src = dataUrl;
  });

  const ratio = Math.min(1, maxDimension / Math.max(img.naturalWidth || 1, img.naturalHeight || 1));
  let width = Math.max(1, Math.round(img.naturalWidth * ratio));
  let height = Math.max(1, Math.round(img.naturalHeight * ratio));

  const canvas = document.createElement("canvas");
  const ctx = canvas.getContext("2d");
  if (!ctx) {
    throw new Error("Canvas 2D недоступен");
  }

  const maxChars = Math.floor((maxBytes * 4) / 3) + 64;
  for (let pass = 0; pass < 4; pass++) {
    canvas.width = width;
    canvas.height = height;
    ctx.clearRect(0, 0, width, height);
    ctx.drawImage(img, 0, 0, width, height);

    for (const mime of ["image/webp", "image/jpeg"] as const) {
      for (const quality of [0.88, 0.78, 0.68, 0.56, 0.45]) {
        const out = canvas.toDataURL(mime, quality);
        if (out.startsWith(`data:${mime};base64,`) && out.length <= maxChars) {
          return out;
        }
      }
    }
    width = Math.max(320, Math.round(width * 0.75));
    height = Math.max(180, Math.round(height * 0.75));
  }

  throw new Error("Не удалось сжать изображение под допустимый размер");
}
