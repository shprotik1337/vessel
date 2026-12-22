import type { CustomizationConfig } from "./types";
import { sanitizeConfig } from "./configSanitizer";
import { STORAGE_KEYS } from "../lib/storageKeys";

const SAVED_CUSTOM_PRESETS_KEY = STORAGE_KEYS.SAVED_CUSTOM_PRESETS;
export const SAVED_PRESETS_EVENT = "vessel:saved-presets-changed";

export interface SavedCustomPreset {
  id: string;
  name: string;
  createdAt: number;
  updatedAt: number;
  source: "local" | "workshop";
  workshopItemId?: string;
  authorUsername?: string;
  previewUrl?: string | null;
  config: CustomizationConfig;
  scale: number;
  font: string;
}

/** Определяет итоговую обложку трека с учётом режима customTrackArtMode ("always" | "missing_only"). */
export function resolveEffectiveTrackArt(
  trackArt: string | null | undefined,
  customTrackArt: string | null | undefined,
  mode?: "always" | "missing_only",
): string | null | undefined {
  if (!customTrackArt) return trackArt;
  if (mode === "missing_only") {
    return trackArt && trackArt.trim().length > 0 ? trackArt : customTrackArt;
  }
  return customTrackArt;
}

/** Ресайзит любую картинку в 32x32 PNG data URL (WebView2/Chromium не применяет cursor: url() > 128px). */
export async function buildCursorDataUrl(sourceUrl: string): Promise<string> {
  const img = await new Promise<HTMLImageElement>((resolve, reject) => {
    const el = new Image();
    el.crossOrigin = "anonymous";
    el.onload = () => resolve(el);
    el.onerror = () => reject(new Error("Не удалось загрузить изображение для курсора"));
    el.src = sourceUrl;
  });
  const size = 32;
  const canvas = document.createElement("canvas");
  canvas.width = size;
  canvas.height = size;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("Canvas 2D недоступен");
  const ratio = Math.min(size / Math.max(1, img.naturalWidth), size / Math.max(1, img.naturalHeight));
  const w = Math.max(1, Math.round(img.naturalWidth * ratio));
  const h = Math.max(1, Math.round(img.naturalHeight * ratio));
  ctx.clearRect(0, 0, size, size);
  ctx.drawImage(img, Math.floor((size - w) / 2), Math.floor((size - h) / 2), w, h);
  return canvas.toDataURL("image/png");
}

export function describePresetContents(preset: SavedCustomPreset, lang: "ru" | "en"): string {
  const parts: string[] = [];
  const t = preset.config.theme;
  if (t.wallpaperData) parts.push(lang === "ru" ? "Фон" : "Wallpaper");
  if (t.customTrackArt) parts.push(lang === "ru" ? "Обложка" : "Artwork");
  if (t.customCursor) parts.push(lang === "ru" ? "Курсор" : "Cursor");
  if (t.customThumb) parts.push(lang === "ru" ? "Ползунок" : "Slider");
  if (parts.length === 0) {
    parts.push(lang === "ru" ? "Цвета, Сайдбар, Плеер" : "Colors, Sidebar, Player");
  } else {
    parts.push(lang === "ru" ? "Интерфейс" : "Layout");
  }
  if (preset.source === "workshop" && preset.authorUsername) {
    return `@${preset.authorUsername} · ${parts.join(", ")}`;
  }
  return parts.join(", ");
}

export function loadSavedCustomPresets(): SavedCustomPreset[] {
  try {
    const raw = localStorage.getItem(SAVED_CUSTOM_PRESETS_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter((item) => item && typeof item.id === "string" && typeof item.name === "string" && item.config)
      .map((item) => ({
        ...item,
        source: item.source === "workshop" ? "workshop" : "local",
        config: sanitizeConfig(item.config),
        scale: typeof item.scale === "number" && Number.isFinite(item.scale) ? item.scale : 100,
        font: typeof item.font === "string" && item.font.trim() ? item.font.trim() : "Inter",
      }));
  } catch {
    return [];
  }
}

export function persistSavedCustomPresets(list: SavedCustomPreset[]): void {
  try {
    localStorage.setItem(SAVED_CUSTOM_PRESETS_KEY, JSON.stringify(list.slice(0, 60)));
    window.dispatchEvent(new CustomEvent(SAVED_PRESETS_EVENT));
  } catch {}
}

export function upsertSavedCustomPreset(preset: SavedCustomPreset): SavedCustomPreset[] {
  const existing = loadSavedCustomPresets();
  const next = [
    preset,
    ...existing.filter((p) => {
      if (p.id === preset.id) return false;
      if (preset.workshopItemId && p.workshopItemId === preset.workshopItemId) return false;
      return true;
    }),
  ];
  persistSavedCustomPresets(next);
  return next;
}

export function deleteSavedCustomPreset(id: string): SavedCustomPreset[] {
  const existing = loadSavedCustomPresets();
  const next = existing.filter((p) => p.id !== id);
  persistSavedCustomPresets(next);
  return next;
}

export function removeSavedPresetByWorkshopId(workshopItemId: string): SavedCustomPreset[] {
  const existing = loadSavedCustomPresets();
  const next = existing.filter((p) => p.workshopItemId !== workshopItemId);
  if (next.length !== existing.length) {
    persistSavedCustomPresets(next);
  }
  return next;
}

export function renameSavedCustomPreset(id: string, newName: string): SavedCustomPreset[] {
  const clean = newName.trim().slice(0, 64);
  if (!clean) return loadSavedCustomPresets();
  const existing = loadSavedCustomPresets();
  const next = existing.map((p) => (p.id === id ? { ...p, name: clean, updatedAt: Date.now() } : p));
  persistSavedCustomPresets(next);
  return next;
}
