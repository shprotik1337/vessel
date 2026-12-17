import { filterValidArtists } from "../../lib/utils";
import { type Lang } from "../../i18n";
import type { ArtistProfile, CollectionItem, GeniusArtistInfo, TrackRef } from "../../api/types";
import * as api from "../../api/commands";

export const INITIAL_RELEASES = 7;
export const INITIAL_TRACKS = 20;
export const MAX_ARTIST_CACHE = 60;

export interface CachedArtistEntry {
  profile: ArtistProfile;
  geniusData: GeniusArtistInfo | null;
  allTracks: TrackRef[] | null;
  activeTarget: { provider: string; id: string } | null;
  timestamp: number;
}

export const artistCache = new Map<string, CachedArtistEntry>();
if (typeof window !== "undefined") {
  window.addEventListener("vessel:account-changed", () => {
    artistCache.clear();
  });
}

function normalizeCacheProvider(provider: string | null): string | null {
  if (!provider) return null;
  const lower = provider.toLowerCase().trim();
  if (lower === "spotify") return "youtube_music";
  return lower;
}

export function getCacheKey(artist: string, provider: string | null, artistId?: string | null): string {
  const isSpotify = provider?.toLowerCase().trim() === "spotify";
  const normProv = normalizeCacheProvider(provider);
  if (artistId && !isSpotify) {
    return `${normProv || "any"}:id:${artistId}`;
  }
  return `${normProv || "any"}:${artist.toLowerCase().trim()}`;
}

function cacheEntryRank(entry: CachedArtistEntry): number {
  const p = entry.activeTarget?.provider;
  if (p === "youtube_music") return 30;
  if (p === "deezer") return 20;
  if (p === "yandex_music") return 15;
  if (p === "vk_music") return 12;
  if (p === "soundcloud") return 5;
  return 10;
}

export function findInCache(
  artist: string,
  provider: string | null,
  artistId?: string | null,
): CachedArtistEntry | undefined {
  const isSpotify = provider?.toLowerCase().trim() === "spotify";
  if (artistId && !isSpotify) {
    const byId = artistCache.get(getCacheKey(artist, provider, artistId));
    if (byId) return byId;
  }
  const byName = artistCache.get(getCacheKey(artist, provider));
  if (byName) return byName;
  if (!provider || isSpotify) {
    const target = artist.toLowerCase().trim();
    let best: CachedArtistEntry | undefined;
    let bestRank = -1;
    for (const [k, v] of artistCache.entries()) {
      if (
        k.endsWith(`:${target}`) ||
        v.profile.name.toLowerCase().trim() === target
      ) {
        const rank = cacheEntryRank(v);
        if (rank > bestRank) {
          best = v;
          bestRank = rank;
        }
      }
    }
    return best;
  }
  return undefined;
}

export function saveArtistCacheEntry(
  cacheKey: string,
  artist: string,
  provider: string | null,
  artistId: string | null,
  entry: CachedArtistEntry,
): void {
  if (artistCache.size >= MAX_ARTIST_CACHE) {
    const oldestKey = artistCache.keys().next().value;
    if (oldestKey) artistCache.delete(oldestKey);
  }
  artistCache.set(cacheKey, entry);
  if (artistId) {
    artistCache.set(getCacheKey(artist, provider), entry);
  }
}

export async function fetchArtistBioFallback(name: string, lang: Lang): Promise<string | null> {
  try {
    const wikiLang: "ru" | "en" = lang === "ru" ? "ru" : "en";
    const primary = await api.fetchWikipediaArtistBio(wikiLang, name);
    if (primary) {
      return primary;
    }
    if (wikiLang !== "en") {
      const fallbackEn = await api.fetchWikipediaArtistBio("en", name);
      if (fallbackEn) {
        return fallbackEn;
      }
    }
  } catch {}
  return null;
}

export function isSingleOrEp(release: CollectionItem): boolean {
  const sub = (release.subtitle || "").toLowerCase();
  return sub.includes("сингл") || sub.includes("single") || /\bep\b/i.test(sub);
}

export function formatReleaseSubtitle(release: CollectionItem, isSingle?: boolean): string {
  const yearMatch = release.subtitle?.match(/\b(19\d\d|20\d\d)\b/);
  const year = yearMatch ? yearMatch[1] : (release.subtitle || "");
  const sub = (release.subtitle || "").toLowerCase();
  const single = isSingle ?? isSingleOrEp(release);
  const typeLabel = single
    ? (/\bep\b/i.test(sub) ? "EP" : "Single")
    : (sub.includes("сборник") || sub.includes("compilation") ? "Compilation" : "Album");
  return year ? `${typeLabel} • ${year}` : typeLabel;
}

export function sanitizeArtistTracks(
  tracks: TrackRef[],
  fallbackArtist?: string | null,
  releasesList: CollectionItem[] = [],
  avatarUrl?: string | null,
): TrackRef[] {
  const fallback = fallbackArtist?.trim() || "";

  const cleanStr = (s?: string | null) =>
    (s || "")
      .toLowerCase()
      .replace(/\s*\([^)]*\)/g, "")
      .replace(/\s*\[[^\]]*\]/g, "")
      .replace(/[-–—_]/g, " ")
      .trim();

  for (const t of tracks) {
    const valid = filterValidArtists(t.artists);
    if (valid.length > 0) {
      t.artists = valid;
    } else if (fallback) {
      t.artists = [fallback];
    }

    const isAvatar = Boolean(avatarUrl && t.artwork_url === avatarUrl);
    if (!t.artwork_url || isAvatar) {
      let matchedCover: string | null = null;

      // 1. Поиск по названию альбома (точное совпадение либо очищенное от фитов/суффиксов)
      if (t.album_title) {
        const albumClean = cleanStr(t.album_title);
        const byAlbum = releasesList.find(
          (r) =>
            r.title &&
            (r.title.toLowerCase().trim() === t.album_title!.toLowerCase().trim() ||
              cleanStr(r.title) === albumClean),
        );
        if (byAlbum?.artwork_url) {
          matchedCover = byAlbum.artwork_url;
        }
      }

      // 2. Поиск по ID альбома из album_url
      if (!matchedCover && t.album_url) {
        const albId = t.album_url.split("/").pop();
        if (albId) {
          const byId = releasesList.find((r) => r.id === albId || (r.web_url && r.web_url.includes(albId)));
          if (byId?.artwork_url) {
            matchedCover = byId.artwork_url;
          }
        }
      }

      // 3. Поиск по названию трека среди синглов и релизов
      if (!matchedCover && t.title) {
        const trackClean = cleanStr(t.title);
        const byTitle = releasesList.find(
          (r) =>
            r.title &&
            (r.title.toLowerCase().trim() === t.title.toLowerCase().trim() ||
              cleanStr(r.title) === trackClean),
        );
        if (byTitle?.artwork_url) {
          matchedCover = byTitle.artwork_url;
        }
      }

      if (matchedCover) {
        t.artwork_url = matchedCover;
      } else if (!isAvatar && avatarUrl) {
        t.artwork_url = avatarUrl;
      }
    }
  }
  return tracks;
}
