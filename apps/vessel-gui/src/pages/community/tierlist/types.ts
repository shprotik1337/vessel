import type { CollectionItem, TrackRef } from "../../../api/types";
import { sizedArtworkUrl } from "../../../lib/artworkSize";
import { resolveArtworkUrl, trackKey } from "../../../lib/utils";

export const MAX_CARDS_PER_BOARD = 200;
export const SAFE_RASTER_DATA_RE =
  /^data:image\/(?:png|jpeg|webp|gif);base64,[A-Za-z0-9+/=]+$/i;

export type TierCardKind = "track" | "album" | "artist" | "image";

export interface TierCardItem {
  id: string;
  kind: TierCardKind;
  title: string;
  subtitle: string;
  artworkUrl: string | null;
  provider?: string;
  /** Компактный TrackRef для прослушивания прямо из тир-листа */
  track?: TrackRef;
}

export interface TierRowData {
  id: string;
  label: string;
  color: string;
  itemIds: string[];
}

export interface TierBoard {
  id: string;
  title: string;
  tiers: TierRowData[];
  poolIds: string[];
  items: Record<string, TierCardItem>;
  showLabels: boolean;
  updatedAt: number;
}

export const TIER_COLOR_PALETTE: string[] = [
  "#ff7f7f", // S — коралловый
  "#ffbf7f", // A — персиковый
  "#ffdf7f", // B — золотой
  "#ffff7f", // C — лимонный
  "#bfff7f", // D — салатовый
  "#7fffbf", // E — мятный
  "#7fdfff", // F — небесный
  "#9b8cff", // G — лавандовый
  "#ff8ce6", // H — розовый
  "#9aa0ab", // Нейтральный серый
];

export const DEFAULT_TIERS: Array<{ label: string; color: string }> = [
  { label: "S", color: "#ff7f7f" },
  { label: "A", color: "#ffbf7f" },
  { label: "B", color: "#ffdf7f" },
  { label: "C", color: "#ffff7f" },
  { label: "D", color: "#bfff7f" },
];

export function makeId(prefix: string): string {
  const rand = Math.random().toString(36).slice(2, 8);
  return `${prefix}_${Date.now().toString(36)}_${rand}`;
}

export function createEmptyBoard(title: string): TierBoard {
  return {
    id: makeId("board"),
    title,
    tiers: DEFAULT_TIERS.map((t, idx) => ({
      id: `tier_${idx}_${Math.random().toString(36).slice(2, 6)}`,
      label: t.label,
      color: t.color,
      itemIds: [],
    })),
    poolIds: [],
    items: {},
    showLabels: true,
    updatedAt: Date.now(),
  };
}

/** Оставляет только минимальные поля TrackRef, чтобы экономить квоту localStorage */
export function compactTrackRef(track: TrackRef): TrackRef {
  return {
    provider: track.provider,
    id: track.id,
    title: track.title,
    artists: Array.isArray(track.artists) ? track.artists.slice(0, 6) : [],
    duration_ms: track.duration_ms ?? null,
    artwork_url: track.artwork_url ?? null,
    web_url: track.web_url || "",
    capability: track.capability,
    genres: [],
    explicit: Boolean(track.explicit),
    drm: Boolean(track.drm),
    isrc: track.isrc ?? undefined,
    origin: track.origin,
    artist_ids: undefined,
  };
}

export function cardFromTrack(track: TrackRef): TierCardItem {
  const key = trackKey(track);
  return {
    id: `trk:${key}`,
    kind: "track",
    title: track.title || "Без названия",
    subtitle: Array.isArray(track.artists) ? track.artists.join(", ") : "",
    artworkUrl: track.artwork_url || null,
    provider: track.provider,
    track: compactTrackRef(track),
  };
}

export function cardFromCollection(col: CollectionItem): TierCardItem {
  const kind: TierCardKind = col.kind === "artist" ? "artist" : "album";
  return {
    id: `${kind}:${col.provider}:${col.id}`,
    kind,
    title: col.title || "Без названия",
    subtitle: col.subtitle || "",
    artworkUrl: col.artwork_url || null,
    provider: col.provider,
  };
}

export function cardFromCustomImage(name: string, dataUrl: string): TierCardItem {
  const cleanTitle = name.replace(/\.[^/.]+$/, "").trim().slice(0, 48) || "Картинка";
  return {
    id: makeId("img"),
    kind: "image",
    title: cleanTitle,
    subtitle: "",
    artworkUrl: SAFE_RASTER_DATA_RE.test(dataUrl) ? dataUrl : null,
  };
}

/** Возвращает цвет текста (#111 или #fff) с лучшим контрастом поверх цвета плашки тира */
export function contrastColorForHex(hex: string): string {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  if (!m) return "#111111";
  const num = parseInt(m[1], 16);
  const r = (num >> 16) & 255;
  const g = (num >> 8) & 255;
  const b = num & 255;
  const luma = (0.299 * r + 0.587 * g + 0.114 * b) / 255;
  return luma > 0.58 ? "#111111" : "#ffffff";
}

export function isSafeTierArtworkUrl(rawUrl: string | null | undefined): rawUrl is string {
  if (!rawUrl || typeof rawUrl !== "string") return false;
  const trimmed = rawUrl.trim();
  if (!trimmed || trimmed.length > 262_144) return false;
  if (trimmed.startsWith("data:")) {
    return SAFE_RASTER_DATA_RE.test(trimmed);
  }
  return /^https:\/\//i.test(trimmed);
}

/**
 * Единый размерный URL обложки для списка выбора, карточек тир-листа и PNG-экспорта,
 * чтобы при добавлении трека браузер брал уже загруженную обложку из кэша без повторного запроса.
 */
export function tierArtworkUrl(rawUrl: string | null | undefined): string | null {
  if (!isSafeTierArtworkUrl(rawUrl)) return null;
  const trimmed = rawUrl.trim();
  if (trimmed.startsWith("data:")) return trimmed;
  const dpr = typeof window !== "undefined" ? Math.min(2, window.devicePixelRatio || 1) : 1;
  return sizedArtworkUrl(trimmed, 90, dpr);
}

export function tierArtworkSrc(rawUrl: string | null | undefined): string | null {
  const sized = tierArtworkUrl(rawUrl);
  if (!sized) return null;
  if (sized.startsWith("data:")) return sized;
  return resolveArtworkUrl(sized) ?? null;
}
