import type {
  PlaybackCapability,
  PlaybackCollectionContext,
  TrackRef,
} from "../api/types";
import {
  isPrivateExternalPlaylistUrl,
  isShareableExternalPlaylistUrl,
} from "./playlistUrl.ts";

export function isPlayCountString(text: string | null | undefined): boolean {
  if (!text) return false;
  const t = text.trim();
  if (!t) return false;

  if (!/\d/.test(t)) {
    return false;
  }

  // Явные слова-маркеры просмотров/прослушиваний
  if (
    /\b(plays?|views?|streams?|played|listens?|thousand|million|billion)\b/i.test(t) ||
    /прослушиван|просмотр|воспроизведен|reproducci|reproduç|écoute|ecoute|lecture|wiedergabe|aufruf|odtworze/i.test(
      t,
    ) ||
    /(?:^|[\s\d])(?:тыс\.?|млн\.?|млрд\.?)(?:$|\s)/i.test(t)
  ) {
    return true;
  }

  // Числовые сокращения счётчиков (1.2M, 500K, 10 M), но НЕ чистые целые числа ("1984", "777", "1975", "21")
  // и НЕ короткие имена вроде "24K"
  if (/^\d+[.,]\d+\s*[KMB]$/i.test(t)) {
    return true;
  }
  if (/^\d+\s+[KMB]$/i.test(t)) {
    return true;
  }
  if (/^\d{3,}[KMB]$/i.test(t)) {
    return true;
  }
  return false;
}

export function isJunkArtistString(s: string): boolean {
  if (!s) return true;
  const t = s.trim().toLowerCase();
  if (t.length === 0) return true;
  // Односимвольные реальные артисты ("V", "X", "M") допустимы, отсекаем только голую пунктуацию
  if (!/[\p{L}\p{N}]/u.test(t)) return true;

  if (
    t === "undefined" ||
    t === "null" ||
    t === "unknown" ||
    t === "unknown artist" ||
    t === "неизвестный исполнитель" ||
    t === "various artists"
  ) {
    return true;
  }

  return isPlayCountString(s) || /^https?:\/\//i.test(t) || /^www\./i.test(t);
}

export function isRealArtistName(name: string): boolean {
  if (!name) return false;
  const trimmed = name.trim();
  if (trimmed.length < 1 || trimmed.length > 60) return false;
  if (!/[\p{L}\p{N}]/u.test(trimmed)) return false;
  return !isJunkArtistString(trimmed);
}

export function isJunkCollection(
  item: { title?: string; subtitle?: string } | null | undefined,
): boolean {
  if (!item || !item.title) return true;
  const t = item.title.toLowerCase();
  const sub = (item.subtitle || "").toLowerCase();
  const junkRegex =
    /\b(trustee(s)?|board\s*of|qualification|lecture|syllabus|audiobook|community\s*college|meeting\s*minutes|school\s*board|exam\s*prep|parliament|court\s*hearing)\b/i;
  return junkRegex.test(t) || junkRegex.test(sub);
}

export function normalizeAlbumTitle(title: string, author?: string): string {
  let t = (title || "").trim();
  if (author) {
    const artEscaped = author.trim().replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    t = t.replace(new RegExp(`^${artEscaped}\\s*[-–—:]\\s*`, "i"), "");
    t = t.replace(new RegExp(`\\s*[-–—:]\\s*${artEscaped}$`, "i"), "");
  }
  t = t.replace(/^([^–—:-]{2,30})\s*[-–—:]\s*/, (match, prefix: string) => {
    // Не срезаем чисто числовые названия альбомов вроде "1984 - Remaster" или "2000: Odyssey"
    if (/^\d+$/.test(prefix.trim())) return match;
    const rem = t.slice(match.length).trim();
    return rem.length >= 2 ? "" : match;
  });
  return t.toLowerCase().replace(/[\s\-_.,/\\()[\]!]+/g, " ").trim();
}

export function cleanAlbumTitle(title: string, author?: string): string {
  let t = (title || "").trim();
  if (author) {
    const artEscaped = author.trim().replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    t = t.replace(new RegExp(`^${artEscaped}\\s*[-–—:]\\s*`, "i"), "").trim();
  }
  return t || title;
}

export function normalizeProvider(provider: string | null | undefined): string {
  if (!provider) return "";
  const p = provider.trim().toLowerCase();
  if (p === "you_tube_music" || p === "youtube") return "youtube_music";
  if (p === "yandex_music") return "yandex";
  if (p === "sound_cloud") return "soundcloud";
  if (p === "vk") return "vk_music";
  return p;
}

export function parseActiveProviders(
  pref: string | null | undefined,
  defaultProviders: string[] = ["yandex", "soundcloud", "deezer", "youtube_music", "vk_music", "spotify"],
): string[] {
  if (!pref || pref.trim() === "" || pref === "all") {
    return defaultProviders.map(normalizeProvider);
  }
  const parts = pref
    .split(",")
    .map(normalizeProvider)
    .filter((p) => Boolean(p));
  return parts.length > 0 ? parts : defaultProviders.map(normalizeProvider);
}

export interface ArtistEntry {
  name: string;
  id: string | null;
}

export function filterValidArtistsWithIds(
  track: Pick<TrackRef, "artists" | "artist_ids"> | null | undefined,
): ArtistEntry[] {
  if (!track || !Array.isArray(track.artists)) return [];
  const seen = new Map<string, number>();
  const out: ArtistEntry[] = [];
  const ids = Array.isArray(track.artist_ids) ? track.artist_ids : [];
  for (let i = 0; i < track.artists.length; i++) {
    const raw = track.artists[i];
    if (typeof raw !== "string") continue;
    const trimmed = raw.trim();
    if (!trimmed || isJunkArtistString(trimmed)) continue;
    const rawId = ids[i];
    const cleanId =
      typeof rawId === "string" && rawId.trim().length > 0 ? rawId.trim() : null;
    const key = trimmed.toLowerCase();
    const existingIdx = seen.get(key);
    if (existingIdx !== undefined) {
      if (!out[existingIdx].id && cleanId) {
        out[existingIdx] = { name: out[existingIdx].name, id: cleanId };
      }
    } else {
      seen.set(key, out.length);
      out.push({ name: trimmed, id: cleanId });
    }
  }
  return out;
}

export function filterValidArtists(artists: string[] | null | undefined): string[] {
  if (!artists || !Array.isArray(artists)) return [];
  const seen = new Set<string>();
  const out: string[] = [];
  for (const raw of artists) {
    if (typeof raw !== "string") continue;
    const trimmed = raw.trim();
    if (!trimmed || isJunkArtistString(trimmed)) continue;
    const key = trimmed.toLowerCase();
    if (!seen.has(key)) {
      seen.add(key);
      out.push(trimmed);
    }
  }
  return out;
}

export function artistLabel(artists: string[]): string {
  const valid = filterValidArtists(artists);
  if (valid.length === 0) return "Unknown artist";
  return valid.join(", ");
}

export function canPlay(capability: PlaybackCapability | undefined): boolean {
  if (!capability) return true;
  return capability.kind !== "unavailable";
}

export function isFavorite(library: TrackRef[] | Set<string>, track: TrackRef): boolean {
  if (library instanceof Set) {
    return library.has(`${track.provider}:${track.id}`);
  }
  return library.some((t) => t.provider === track.provider && t.id === track.id);
}

export function trackKey(track: TrackRef): string {
  return `${track.provider}:${track.id}`;
}

export function providerKey(track: TrackRef): string {
  return `${track.provider}:${track.id}`;
}

export function dedupe(tracks: TrackRef[]): TrackRef[] {
  const seen = new Set<string>();
  const out: TrackRef[] = [];
  for (const t of tracks) {
    const key = trackKey(t);
    if (!seen.has(key)) {
      seen.add(key);
      out.push(t);
    }
  }
  return out;
}

export function isAlbumCollection(pl: {
  is_album?: boolean;
  source_url?: string | null;
}): boolean {
  if (pl.is_album) return true;
  const raw = pl.source_url?.trim();
  if (!raw || isPrivateExternalPlaylistUrl(raw)) return false;
  if (raw.toLowerCase().startsWith("spotify:album:")) return true;
  try {
    const parsed = new URL(raw);
    const segs = parsed.pathname.split("/").filter(Boolean);
    if (segs.some((s) => s.toLowerCase() === "album")) return true;
    if (
      segs.length >= 2 &&
      segs[0].toLowerCase() === "browse" &&
      segs[1].toUpperCase().startsWith("MPRE")
    ) {
      return true;
    }
    return false;
  } catch {
    return false;
  }
}

/**
 * Формирует telemetry-контекст и безопасный `PlaybackCollectionContext` для коллекции.
 * Приватные кастомные плейлисты Vessel (`!source_url && !is_public`) и приватные внешние ссылки
 * возвращают `collection: undefined`, сохраняя инварианты приватности.
 */
export function buildCollectionPlaybackOptions(
  pl: {
    id?: string | null;
    title: string;
    source_url?: string | null;
    cover_url?: string | null;
    artist_name?: string | null;
    is_album?: boolean;
    is_public?: boolean;
    tracks?: TrackRef[];
  },
  opts?: { forceIsAlbum?: boolean; isOwnedVesselPlaylist?: boolean },
): { context: "album" | "playlist"; collection?: PlaybackCollectionContext } {
  const isOwnedVessel = Boolean(opts?.isOwnedVesselPlaylist && pl.id && pl.id !== "external");
  if (pl.source_url && isPrivateExternalPlaylistUrl(pl.source_url)) {
    return { context: "playlist", collection: undefined };
  }
  const isAlbum = Boolean(opts?.forceIsAlbum) || isAlbumCollection(pl);
  const httpCover =
    pl.cover_url &&
    (pl.cover_url.startsWith("https://") || pl.cover_url.startsWith("http://"))
      ? pl.cover_url
      : null;

  if (isAlbum) {
    return {
      context: "album",
      collection: {
        playlist_id: null,
        playlist_url: pl.source_url ?? null,
        title: pl.title,
        author: pl.artist_name ?? pl.tracks?.[0]?.artists?.[0] ?? null,
        cover_url: httpCover,
        is_album: true,
      },
    };
  }

  if (!pl.is_public) {
    return { context: "playlist", collection: undefined };
  }

  // Fail-closed C-PRIV-01: если у плейлиста есть внешний source_url, он обязан быть shareable
  if (pl.source_url && !isShareableExternalPlaylistUrl(pl.source_url)) {
    return { context: "playlist", collection: undefined };
  }

  // Личный плейлист в библиотеке пользователя (включая импортированный публичный с внешней платформы):
  // в Чартах идёт как `kind = 'vessel'` с ником пользователя Vessel и живыми обновлениями.
  if (isOwnedVessel || !pl.source_url) {
    return {
      context: "playlist",
      collection: {
        playlist_id: pl.id ?? null,
        playlist_url: null,
        title: pl.title,
        author: pl.artist_name ?? null,
        cover_url: httpCover,
        is_album: false,
      },
    };
  }

  // Эфемерный внешний плейлист, просто прослушанный без импорта:
  // идёт как `kind = 'external'` с оригинальным автором платформы.
  return {
    context: "playlist",
    collection: {
      playlist_id: null,
      playlist_url: pl.source_url,
      title: pl.title,
      author: pl.artist_name ?? null,
      cover_url: httpCover,
      is_album: false,
    },
  };
}
