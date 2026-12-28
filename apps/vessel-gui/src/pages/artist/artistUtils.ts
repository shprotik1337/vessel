import { filterValidArtistsWithIds } from "../../lib/utils";
import { type Lang } from "../../i18n";
import type { CollectionItem, TrackRef } from "../../api/types";
import * as api from "../../api/commands";

export const INITIAL_RELEASES = 7;
export const INITIAL_TRACKS = 20;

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
    const valid = filterValidArtistsWithIds(t);
    if (valid.length > 0) {
      t.artists = valid.map((entry) => entry.name);
      t.artist_ids = valid.some((entry) => entry.id !== null)
        ? valid.map((entry) => entry.id)
        : undefined;
    } else if (fallback) {
      t.artists = [fallback];
      t.artist_ids = undefined;
    }

    const isAvatar = Boolean(avatarUrl && t.artwork_url === avatarUrl);
    if (!t.artwork_url || isAvatar) {
      let matchedCover: string | null = null;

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

      if (!matchedCover && t.album_url) {
        const albId = t.album_url.split("/").pop();
        if (albId) {
          const byId = releasesList.find((r) => r.id === albId || (r.web_url && r.web_url.includes(albId)));
          if (byId?.artwork_url) {
            matchedCover = byId.artwork_url;
          }
        }
      }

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
