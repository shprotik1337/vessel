import type {
  ImageProxyConfig,
  PlaybackCapability,
  PlaybackCollectionContext,
  TrackRef,
} from "../api/types";

let activeImageProxy: ImageProxyConfig | null = null;

export function setActiveImageProxy(proxy: ImageProxyConfig | null | undefined) {
  activeImageProxy = proxy ?? null;
}

export function getActiveImageProxy(): ImageProxyConfig | null {
  return activeImageProxy;
}

export function inferProviderFromUrl(url: string): string | null {
  const lower = url.toLowerCase();
  if (lower.includes(".scdn.co") || lower.includes("spotifycdn.com")) {
    return "spotify";
  }
  if (lower.includes(".sndcdn.com")) {
    return "soundcloud";
  }
  if (lower.includes(".dzcdn.net") || lower.includes("deezer.com")) {
    return "deezer";
  }
  if (
    lower.includes(".googleusercontent.com") ||
    lower.includes("ytimg.com") ||
    lower.includes("ggpht.com") ||
    lower.includes("youtube.com")
  ) {
    return "youtube_music";
  }
  if (
    lower.includes("avatars.yandex.net") ||
    lower.includes("yandex.ru") ||
    lower.includes("yandex.net")
  ) {
    return "yandex_music";
  }
  return null;
}

export const SAFE_RASTER_DATA_RE = /^data:image\/(png|jpeg|jpg|webp|gif|bmp|avif);base64,[A-Za-z0-9+/=]+$/i;

export function resolveArtworkUrl(url: string | null | undefined): string | undefined {
  if (!url || typeof url !== "string") return undefined;
  const trimmed = url.trim();
  if (!trimmed) return undefined;

  if (trimmed.startsWith("data:")) {
    return SAFE_RASTER_DATA_RE.test(trimmed) ? trimmed : undefined;
  }

  if (
    trimmed.startsWith("blob:") ||
    (trimmed.startsWith("/") && !trimmed.startsWith("//")) ||
    trimmed.startsWith("asset:") ||
    trimmed.startsWith("https://asset.localhost/") ||
    trimmed.startsWith("http://asset.localhost/") ||
    trimmed.startsWith("http://vessel-img.localhost/") ||
    trimmed.startsWith("http://vessel-img.localhost?") ||
    trimmed.startsWith("vessel-img://")
  ) {
    return trimmed;
  }

  if (/^https?:\/\//i.test(trimmed)) {
    return `http://vessel-img.localhost/?url=${encodeURIComponent(trimmed)}`;
  }

  return undefined;
}

/**
 * Безопасно упаковывает URL для CSS-свойства `background-image: url("...")`,
 * экранируя кавычки, обратные слеши, скобки и переводы строк (защита от CSS-инъекций).
 */
export function safeCssUrl(url: string | null | undefined): string {
  if (!url || typeof url !== "string") return "none";
  const trimmed = url.trim();
  if (!trimmed) return "none";
  const escaped = trimmed
    .replace(/[\r\n\0]/g, "")
    .replace(/\\/g, "\\\\")
    .replace(/"/g, '\\"')
    .replace(/'/g, "\\'")
    .replace(/\(/g, "%28")
    .replace(/\)/g, "%29");
  return `url("${escaped}")`;
}

export function formatTime(ms: number | null | undefined): string {
  if (ms == null || ms <= 0) return "0:00";
  const totalSeconds = Math.round(ms / 1000);
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  return `${minutes}:${String(seconds).padStart(2, "0")}`;
}

export function formatDuration(ms: number | null | undefined): string {
  return formatTime(ms);
}

export function relativeTime(ms: number): string {
  const diff = Date.now() - ms;
  const minutes = Math.floor(diff / 60_000);
  if (minutes < 1) return "just now";
  if (minutes < 60) return `${minutes}m ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours}h ago`;
  const days = Math.floor(hours / 24);
  if (days < 7) return `${days}d ago`;
  const weeks = Math.floor(days / 7);
  if (weeks < 5) return `${weeks}w ago`;
  const months = Math.floor(days / 30);
  if (months < 12) return `${months}mo ago`;
  return `${Math.floor(days / 365)}y ago`;
}

export function providerLabel(provider: string): string {
  switch (provider) {
    case "soundcloud":
    case "sound_cloud":
      return "SoundCloud";
    case "yandex":
    case "yandex_music":
      return "Yandex Music";
    case "deezer":
      return "Deezer";
    case "spotify":
      return "Spotify";
    case "youtube_music":
    case "you_tube_music":
      return "YouTube Music";
    case "local":
      return "На устройстве";
    default:
      return provider;
  }
}

export function isPlayCountString(text: string | null | undefined): boolean {
  if (!text) return false;
  const t = text.trim();
  if (!t) return false;

  // Чистые счётчики вида "1.6M", "295K", "100"
  if (/^[\d.,]+\s*[KMBkmb]?$/i.test(t)) {
    return true;
  }

  // Счётчики обязательно содержат цифры
  if (!/\d/.test(t)) {
    return false;
  }

  // И слово прослушиваний/просмотров как отдельное слово/корень
  return (
    /\b(plays?|views?|streams?|played|listens?)\b/i.test(t) ||
    /прослушиван|просмотр|воспроизведен|reproducci|reproduç|écoute|ecoute|lecture|wiedergabe|aufruf|odtworze/i.test(t) ||
    /\b(thousand|million|billion|тыс|млн|млрд)\b/i.test(t)
  );
}

export function isJunkArtistString(s: string): boolean {
  if (!s) return true;
  const t = s.trim().toLowerCase();
  if (t.length <= 1) return true;

  if (
    t === "undefined" ||
    t === "null" ||
    t === "unknown" ||
    t === "unknown artist" ||
    t === "неизвестный исполнитель"
  ) {
    return true;
  }

  return (
    isPlayCountString(s) ||
    /^https?:\/\//i.test(t) ||
    /^www\./i.test(t)
  );
}

export function isRealArtistName(name: string): boolean {
  if (!name) return false;
  const trimmed = name.trim();
  if (trimmed.length < 2 || trimmed.length > 60) return false;
  if (!/[a-zа-я0-9]/i.test(trimmed)) return false;
  return !isJunkArtistString(trimmed);
}

export function isJunkCollection(item: { title?: string; subtitle?: string } | null | undefined): boolean {
  if (!item || !item.title) return true;
  const t = item.title.toLowerCase();
  const sub = (item.subtitle || "").toLowerCase();
  const junkRegex = /\b(trustee(s)?|board\s*of|qualification|lecture|syllabus|audiobook|community\s*college|meeting\s*minutes|school\s*board|exam\s*prep|parliament|court\s*hearing)\b/i;
  return junkRegex.test(t) || junkRegex.test(sub);
}

export function normalizeAlbumTitle(title: string, author?: string): string {
  let t = (title || "").trim();
  if (author) {
    const artEscaped = author.trim().replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    t = t.replace(new RegExp(`^${artEscaped}\\s*[-–—:]\\s*`, "i"), "");
    t = t.replace(new RegExp(`\\s*[-–—:]\\s*${artEscaped}$`, "i"), "");
  }
  t = t.replace(/^[^-–—:]{2,30}\s*[-–—:]\s*/, (match) => {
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

export function balanceItemsOrganicRandom<T>(
  items: T[],
  targetCount: number,
  activeProviders?: string[],
  getProvider: (item: T) => string = (item: any) => item?.provider || "unknown"
): T[] {
  if (!items || items.length === 0 || targetCount <= 0) return [];

  const buckets = new Map<string, T[]>();
  for (const item of items) {
    if (!item) continue;
    const p = getProvider(item);
    if (activeProviders && activeProviders.length > 0 && !activeProviders.includes(p)) continue;
    if (!buckets.has(p)) buckets.set(p, []);
    buckets.get(p)!.push(item);
  }

  const providers = Array.from(buckets.keys());
  if (providers.length === 0) return [];
  if (providers.length === 1) return buckets.get(providers[0])!.slice(0, targetCount);

  // Lightly shuffle within each bucket for natural freshness
  for (const p of providers) {
    const list = buckets.get(p)!;
    for (let i = list.length - 1; i > 0; i--) {
      const j = Math.floor(Math.random() * (i + 1));
      [list[i], list[j]] = [list[j], list[i]];
    }
  }

  const result: T[] = [];
  const indices = new Map<string, number>();
  for (const p of providers) indices.set(p, 0);

  const minPerProv = Math.max(1, Math.floor(targetCount / providers.length) - 1);
  const maxPerProv = Math.ceil(targetCount / providers.length) + 1;
  let lastProvider: string | null = null;

  while (result.length < targetCount) {
    let available = providers.filter(
      (p) => (indices.get(p) || 0) < (buckets.get(p)?.length || 0) && (indices.get(p) || 0) < maxPerProv
    );
    if (available.length === 0) {
      available = providers.filter((p) => (indices.get(p) || 0) < (buckets.get(p)?.length || 0));
    }
    if (available.length === 0) break;

    // Prioritize providers that have not yet reached minPerProv
    const underRepresented = available.filter((p) => (indices.get(p) || 0) < minPerProv);
    let pool = underRepresented.length > 0 ? underRepresented : available;

    if (pool.length > 1 && lastProvider) {
      const other = pool.filter((p) => p !== lastProvider);
      if (other.length > 0) pool = other;
    }

    const minPicks = Math.min(...pool.map((p) => indices.get(p) || 0));
    const viable = pool.filter((p) => (indices.get(p) || 0) <= minPicks + 1);
    const nextProvider = viable[Math.floor(Math.random() * viable.length)];

    lastProvider = nextProvider;
    const list = buckets.get(nextProvider)!;
    const curIdx = indices.get(nextProvider)!;
    const remainingInBucket = list.length - curIdx;
    const remainingToTarget = targetCount - result.length;

    // Random burst of 1, 2, or 3 items
    const desiredBurst = Math.floor(Math.random() * 3) + 1;
    const maxAllowedForProvider = maxPerProv - curIdx;
    const maxBurst = Math.max(1, Math.min(desiredBurst, remainingInBucket, remainingToTarget, maxAllowedForProvider > 0 ? maxAllowedForProvider : 3));
    const burst = Math.min(desiredBurst, maxBurst);

    for (let i = 0; i < burst; i++) {
      result.push(list[curIdx + i]);
    }
    indices.set(nextProvider, curIdx + burst);
  }

  return result;
}

export function balanceCollectionsOrganic(items: any[], targetCount: number, activeProviders?: string[]): any[] {
  const seen = new Set<string>();
  const deduped: any[] = [];

  for (const item of items) {
    if (!item || !item.title) continue;
    const author = item.subtitle || item.author || item.artist || "";
    const titleKey = normalizeAlbumTitle(item.title, author);
    const idKey = `${item.provider}:${item.id || item.web_url}`;
    const artUrl = (item.cover_url || item.artwork_url || item.coverUrl || "").trim();
    const artKey = artUrl.length > 25 ? artUrl : null;

    if (seen.has(idKey)) continue;
    if (titleKey && seen.has(titleKey)) continue;
    if (artKey && seen.has(artKey)) continue;

    seen.add(idKey);
    if (titleKey) seen.add(titleKey);
    if (artKey) seen.add(artKey);

    deduped.push(item);
  }

  return balanceItemsOrganicRandom(deduped, targetCount, activeProviders, (it) => it.provider);
}

export function balanceProvidersOrganic(tracks: TrackRef[], targetCount: number): TrackRef[] {
  const buckets = new Map<string, TrackRef[]>();
  const perProviderSeen = new Map<string, Set<string>>();

  const getSemanticKey = (t: TrackRef) => {
    const artist = (t.artists && t.artists.length > 0 ? t.artists[0] : "").toLowerCase().trim();
    const title = (t.title || "").toLowerCase().trim();
    if (!artist && !title) return "";
    return `${artist}:::${title}`;
  };

  for (const t of tracks) {
    const p = t.provider;
    if (!buckets.has(p)) {
      buckets.set(p, []);
      perProviderSeen.set(p, new Set());
    }
    const seenSet = perProviderSeen.get(p)!;
    const k = trackKey(t);
    const sk = getSemanticKey(t);

    if (seenSet.has(k) || (sk !== "" && seenSet.has(sk))) continue;
    seenSet.add(k);
    if (sk !== "") seenSet.add(sk);

    buckets.get(p)!.push(t);
  }

  const providers = Array.from(buckets.keys());
  if (providers.length === 0) return [];

  const normalizeArt = (s: string) => s.toLowerCase().replace(/[^a-zа-я0-9]/gi, "").trim();
  const getArts = (t: TrackRef) => {
    const res: string[] = [];
    if (Array.isArray(t.artists)) {
      for (const a of t.artists) {
        const n = normalizeArt(a);
        if (n.length >= 2) res.push(n);
      }
    }
    return res;
  };
  const sharesArtist = (a: TrackRef, b: TrackRef) => {
    const artsA = getArts(a);
    const artsB = getArts(b);
    return artsA.some((art) => artsB.includes(art));
  };

  const maxPerArtist = targetCount <= 15 ? 2 : Math.max(2, Math.floor(targetCount / 8));
  const artistCounts = new Map<string, number>();

  const getArtistPrimary = (t: TrackRef) => {
    const arts = getArts(t);
    return arts[0] || normalizeArt(t.artists?.[0] || "");
  };

  const globalSeenKey = new Set<string>();
  const globalSeenSk = new Set<string>();

  const canAddTrack = (t: TrackRef, current: TrackRef[], enforceStreak = true, capLimit: number = maxPerArtist) => {
    const k = trackKey(t);
    if (globalSeenKey.has(k)) return false;
    const sk = getSemanticKey(t);
    if (sk !== "" && globalSeenSk.has(sk)) return false;

    if (enforceStreak && current.length > 0) {
      const prev = current[current.length - 1];
      if (sharesArtist(prev, t)) return false;
    }
    const primary = getArtistPrimary(t);
    if (primary && (artistCounts.get(primary) || 0) >= capLimit) {
      return false;
    }
    const arts = getArts(t);
    for (const a of arts) {
      if ((artistCounts.get(a) || 0) >= capLimit) return false;
    }
    return true;
  };

  const recordArtist = (t: TrackRef) => {
    const arts = getArts(t);
    if (arts.length === 0) {
      const p = getArtistPrimary(t);
      if (p) artistCounts.set(p, (artistCounts.get(p) || 0) + 1);
    } else {
      for (const a of arts) {
        artistCounts.set(a, (artistCounts.get(a) || 0) + 1);
      }
    }
  };

  // Lightly shuffle within each bucket to avoid artist clusters from bulk search results
  for (const p of providers) {
    const list = buckets.get(p)!;
    for (let i = list.length - 1; i > 0; i--) {
      const j = Math.floor(Math.random() * (i + 1));
      [list[i], list[j]] = [list[j], list[i]];
    }
  }

  const result: TrackRef[] = [];
  const indices = new Map<string, number>();
  for (const p of providers) indices.set(p, 0);

  let lastProvider: string | null = null;
  let currentStreak = 0;

  for (const [enforceStreak, capLimit] of [
    [true, maxPerArtist],
    [false, maxPerArtist],
    [false, maxPerArtist + 1],
    [false, maxPerArtist + 2],
    [false, Math.max(4, maxPerArtist + 3)],
  ] as [boolean, number][]) {
    while (result.length < targetCount) {
      const available = providers.filter((p) => {
        const list = buckets.get(p) || [];
        let idx = indices.get(p) || 0;
        while (idx < list.length && !canAddTrack(list[idx], result, enforceStreak, capLimit)) {
          idx++;
        }
        return idx < list.length;
      });

      if (available.length === 0) break;

      let nextProvider: string;
      if (available.length === 1) {
        nextProvider = available[0];
      } else {
        const candidates = available.filter((p) => p !== lastProvider);
        const poolToPick = candidates.length > 0 ? candidates : available;
        const minPicks = Math.min(...poolToPick.map((p) => indices.get(p) || 0));
        const viable = poolToPick.filter((p) => (indices.get(p) || 0) <= minPicks + 1);
        nextProvider = viable[Math.floor(Math.random() * viable.length)];
      }

      if (nextProvider !== lastProvider) {
        currentStreak = 0;
        lastProvider = nextProvider;
      }

      const list = buckets.get(nextProvider)!;
      let curIdx = indices.get(nextProvider)!;

      while (curIdx < list.length && !canAddTrack(list[curIdx], result, enforceStreak, capLimit)) {
        curIdx++;
      }

      if (curIdx >= list.length) {
        indices.set(nextProvider, curIdx);
        continue;
      }

      const picked = list[curIdx];
      result.push(picked);
      globalSeenKey.add(trackKey(picked));
      const pickedSk = getSemanticKey(picked);
      if (pickedSk !== "") globalSeenSk.add(pickedSk);
      recordArtist(picked);
      indices.set(nextProvider, curIdx + 1);
      currentStreak++;

      const maxStreak = Math.floor(Math.random() * 2) + 1;
      if (currentStreak >= maxStreak) {
        currentStreak = 0;
        lastProvider = null;
      }
    }
  }

  return result;
}

export function normalizeProvider(provider: string | null | undefined): string {
  if (!provider) return "";
  const p = provider.trim().toLowerCase();
  if (p === "you_tube_music" || p === "youtube") return "youtube_music";
  if (p === "yandex_music") return "yandex";
  if (p === "sound_cloud") return "soundcloud";
  return p;
}

export function parseActiveProviders(
  pref: string | null | undefined,
  defaultProviders: string[] = ["yandex", "soundcloud", "deezer", "youtube_music", "spotify"]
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

export function balanceProvidersRoundRobin(tracks: TrackRef[], targetCount: number): TrackRef[] {
  return balanceProvidersOrganic(tracks, targetCount);
}

export function filterValidArtists(artists: string[] | null | undefined): string[] {
  if (!artists || !Array.isArray(artists)) return [];
  return artists
    .map((a) => a.trim())
    .filter((a) => a.length > 0 && !isJunkArtistString(a));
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

/**
 * Resolves a stored font identifier into a consistent CSS font-family stack.
 */
export function resolveFontFamily(font: string | null | undefined): string {
  if (!font || font === "Default" || font === "Inter") {
    return "Inter, -apple-system, 'Segoe UI', sans-serif";
  }
  if (font === "Helvetica Neue" || font === "Helvetica") {
    return "'Helvetica Neue', Helvetica, Arial, sans-serif";
  }
  const clean = font.trim();
  if (clean === "Times New Roman" || clean === "Georgia") return `'${clean}', serif`;
  if (clean === "Courier New") return "'Courier New', monospace";
  if (!/^[A-Za-z0-9 _-]{1,48}$/.test(clean)) {
    return "Inter, -apple-system, 'Segoe UI', sans-serif";
  }
  return `'${clean}', sans-serif`;
}

/**
 * Применяет пользовательский шрифт через CSS-переменную `--user-font` на `:root`,
 * не вешая inline-стиль на `document.body` (чтобы премиум-скины могли задавать свой шрифт через CSS).
 */
export function applyUserFont(font: string | null | undefined): void {
  if (typeof document === "undefined") return;
  const root = document.documentElement;
  root.style.setProperty("--user-font", resolveFontFamily(font));
  root.style.setProperty("--custom-font", font?.trim() || "Inter");
  if (document.body?.style.fontFamily) {
    document.body.style.removeProperty("font-family");
  }
}

function isPrivateYoutubeListId(listId: string): boolean {
  const upper = listId.trim().replace(/[a-z]/g, (c) => c.toUpperCase());
  return (
    upper === "LM" ||
    upper === "WL" ||
    upper === "LL" ||
    upper === "SE" ||
    upper === "SS" ||
    upper.startsWith("RD") ||
    upper.startsWith("OLAK5UY_")
  );
}

/**
 * Синхронизировано с `vessel_core::model::is_private_external_playlist_url_str` (`C-PRIV-01`).
 */
export function isPrivateExternalPlaylistUrl(rawUrl: string | null | undefined): boolean {
  if (!rawUrl) return false;
  const trimmed = rawUrl.trim();
  if (!trimmed) return false;
  try {
    const parsed = new URL(trimmed);
    const host = parsed.hostname.toLowerCase();
    const lowerFull = parsed.toString().toLowerCase();
    if (host.includes("soundcloud.com") && lowerFull.includes("/s-")) {
      return true;
    }
    if (host.includes("youtube.") || host.includes("youtu.be")) {
      for (const [k, v] of parsed.searchParams.entries()) {
        if (/^list$/i.test(k) && isPrivateYoutubeListId(v)) {
          return true;
        }
      }
    }
    if (host.includes("music.yandex.")) {
      const rawPath = parsed.pathname.startsWith("/")
        ? parsed.pathname.slice(1)
        : parsed.pathname;
      const segs = rawPath.split("/");
      for (let i = 0; i + 1 < segs.length; i++) {
        if (segs[i].toLowerCase() === "playlists" && segs[i + 1] === "3") {
          return true;
        }
      }
    }
    return false;
  } catch {
    const lower = trimmed.toLowerCase();
    return lower.includes("/s-") || lower.includes("/playlists/3");
  }
}

/**
 * Синхронизировано с `vessel_core::model::is_shareable_external_playlist_url`:
 * белый список публичных внешних плейлистов для телеметрии и Чартов.
 */
export function isShareableExternalPlaylistUrl(rawUrl: string | null | undefined): boolean {
  if (!rawUrl) return false;
  const trimmed = rawUrl.trim();
  if (!trimmed || isPrivateExternalPlaylistUrl(trimmed)) return false;
  try {
    const parsed = new URL(trimmed);
    if (parsed.protocol !== "https:" && parsed.protocol !== "http:") return false;
    const host = parsed.hostname.toLowerCase();
    const segs = parsed.pathname.split("/").filter(Boolean);
    if (segs.includes("album")) return false;
    if (host === "soundcloud.com" || host === "www.soundcloud.com" || host === "m.soundcloud.com") {
      return (
        segs.length === 3 &&
        segs[1] === "sets" &&
        !segs[0].startsWith("s-") &&
        !segs[2].startsWith("s-")
      );
    }
    if (host === "music.youtube.com" || host === "www.youtube.com" || host === "youtube.com") {
      const rawList =
        segs[0] === "playlist"
          ? parsed.searchParams.get("list")
          : segs[0] === "browse" && segs.length === 2 && segs[1].startsWith("VL")
            ? segs[1].slice(2)
            : null;
      if (!rawList) return false;
      const upper = rawList.trim().replace(/[a-z]/g, (c) => c.toUpperCase());
      return (
        !isPrivateYoutubeListId(upper) &&
        !upper.startsWith("FE") &&
        !upper.startsWith("MPRE")
      );
    }
    if (
      host === "music.yandex.ru" ||
      host === "music.yandex.com" ||
      host === "music.yandex.by" ||
      host === "music.yandex.kz"
    ) {
      if (segs.length === 4 && segs[0] === "users" && segs[2] === "playlists") {
        return segs[3] !== "3";
      }
      return segs.length === 2 && segs[0] === "playlists";
    }
    return (
      host === "open.spotify.com" ||
      host === "play.spotify.com" ||
      host === "deezer.com" ||
      host === "www.deezer.com"
    );
  } catch {
    return false;
  }
}

export function isAlbumCollection(pl: {
  is_album?: boolean;
  source_url?: string | null;
}): boolean {
  return Boolean(
    pl.is_album ||
      pl.source_url?.includes("/album/") ||
      pl.source_url?.includes("spotify:album:") ||
      pl.source_url?.includes("browse/MPRE"),
  );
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
  opts?: { forceIsAlbum?: boolean },
): { context: "album" | "playlist"; collection?: PlaybackCollectionContext } {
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

  if (pl.source_url) {
    if (!isShareableExternalPlaylistUrl(pl.source_url)) {
      return { context: "playlist", collection: undefined };
    }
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

  if (!pl.is_public) {
    return { context: "playlist", collection: undefined };
  }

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

export type AccountChangeReason = "logout" | "login";

/**
 * Broadcasts account changes so mounted components and module-scoped caches drop stale data.
 */
export function notifyAccountChanged(reason?: AccountChangeReason): void {
  if (typeof window !== "undefined") {
    window.dispatchEvent(new CustomEvent("vessel:account-changed", { detail: { reason } }));
  }
}
