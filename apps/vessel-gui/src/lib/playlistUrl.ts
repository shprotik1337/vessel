function asciiLower(s: string): string {
  return s.replace(/[A-Z]/g, (c) => c.toLowerCase());
}

function asciiUpper(s: string): string {
  return s.replace(/[a-z]/g, (c) => c.toUpperCase());
}

function isPrivateYoutubeListId(listId: string): boolean {
  const upper = asciiUpper(listId.trim());
  return (
    upper === "LM" ||
    upper === "WL" ||
    upper === "LL" ||
    upper === "SE" ||
    upper === "SS" ||
    upper.startsWith("RD") ||
    upper.startsWith("OLAK5UY_") ||
    upper.startsWith("FE") ||
    upper.startsWith("MPRE")
  );
}

function normalizeHost(hostname: string): string {
  return asciiLower(hostname).replace(/\.+$/, "");
}

function hostMatches(host: string, domain: string): boolean {
  return host === domain || host.endsWith(`.${domain}`);
}

function isYandexMusicHost(host: string): boolean {
  return (
    hostMatches(host, "music.yandex.ru") ||
    hostMatches(host, "music.yandex.com") ||
    hostMatches(host, "music.yandex.by") ||
    hostMatches(host, "music.yandex.kz") ||
    hostMatches(host, "music.yandex.uz") ||
    hostMatches(host, "music.yandex.com.tr")
  );
}

function isYandexLikesId(seg: string): boolean {
  return seg.trim().replace(/^0+/, "") === "3";
}

function hasPrivateVkAudioPlaylistIn(text: string): boolean {
  let pos = 0;
  while (true) {
    const idx = text.indexOf("audio_playlist", pos);
    if (idx === -1) return false;
    const afterStart = idx + "audio_playlist".length;
    const rest = text.slice(afterStart).split(/[&#?]/)[0];
    if (rest.includes("/") || rest.split("_").length >= 3) {
      return true;
    }
    pos = afterStart;
  }
}

const I64_MIN = -(1n << 63n);
const I64_MAX = (1n << 63n) - 1n;
const U64_MAX = (1n << 64n) - 1n;

function isValidNonZeroI64(raw: string): boolean {
  if (!/^-?\d+$/.test(raw)) return false;
  try {
    const n = BigInt(raw);
    return n !== 0n && n >= I64_MIN && n <= I64_MAX;
  } catch {
    return false;
  }
}

function isValidU64(raw: string): boolean {
  if (!/^\d+$/.test(raw)) return false;
  try {
    const n = BigInt(raw);
    return n >= 0n && n <= U64_MAX;
  } catch {
    return false;
  }
}

function decodePercentStrictOnce(raw: string): string | null {
  try {
    return decodeURIComponent(raw);
  } catch {
    return null;
  }
}

function decodePercentStrict(raw: string): string | null {
  const first = decodePercentStrictOnce(raw);
  if (first === null) return null;
  if (first.includes("%")) {
    return decodePercentStrictOnce(first);
  }
  return first;
}

function decodeSegments(pathname: string): string[] | null {
  const rawSegs = pathname.split("/").filter(Boolean);
  const out: string[] = [];
  for (const seg of rawSegs) {
    const dec = decodePercentStrict(seg);
    if (dec === null) return null;
    out.push(dec);
  }
  return out;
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
    const host = normalizeHost(parsed.hostname);
    const segs = decodeSegments(parsed.pathname);
    if (segs === null) return true; // fail-closed on malformed percent-encoding
    const rawFrag = parsed.hash.startsWith("#") ? parsed.hash.slice(1) : parsed.hash;
    const frag = decodePercentStrict(rawFrag);
    if (frag === null) return true;
    const fragLower = asciiLower(frag);

    if (hostMatches(host, "soundcloud.com")) {
      if (
        segs.some((s) => {
          const l = asciiLower(s);
          return l.startsWith("s-") || l.includes("/s-");
        })
      ) {
        return true;
      }
      for (const [k, v] of parsed.searchParams.entries()) {
        if (/^secret_token$/i.test(k) && v.trim().length > 0) return true;
      }
      if (fragLower.includes("/s-") || fragLower.includes("secret_token")) {
        return true;
      }
    }
    if (hostMatches(host, "youtube.com") || hostMatches(host, "youtu.be")) {
      for (const [k, v] of parsed.searchParams.entries()) {
        if (/^list$/i.test(k) && isPrivateYoutubeListId(v)) {
          return true;
        }
      }
      if (
        segs.length >= 2 &&
        asciiLower(segs[0]) === "browse" &&
        asciiUpper(segs[1]).startsWith("VL") &&
        isPrivateYoutubeListId(segs[1].slice(2))
      ) {
        return true;
      }
    }
    if (isYandexMusicHost(host)) {
      for (let i = 0; i + 1 < segs.length; i++) {
        if (asciiLower(segs[i]) === "playlists" && isYandexLikesId(segs[i + 1])) {
          return true;
        }
      }
      if (
        segs.length >= 3 &&
        asciiLower(segs[0]) === "users" &&
        asciiLower(segs[2]) === "likes"
      ) {
        return true;
      }
      const fragSegs = fragLower.split("/").filter(Boolean);
      if (fragSegs.length >= 3 && fragSegs[0] === "playlist" && isYandexLikesId(fragSegs[2])) {
        return true;
      }
    }
    if (hostMatches(host, "vk.com") || hostMatches(host, "vk.ru")) {
      const firstSeg = asciiLower(segs[0] ?? "");
      if (firstSeg === "audio" || firstSeg === "audios" || firstSeg.startsWith("audios")) {
        return true;
      }
      if (
        segs.length >= 3 &&
        asciiLower(segs[0]) === "music" &&
        asciiLower(segs[1]) === "playlist" &&
        (segs.length >= 4 || segs[2].includes("/") || segs[2].split("_").length >= 3)
      ) {
        return true;
      }
      for (const [k, v] of parsed.searchParams.entries()) {
        if (/^(access_key|access_hash|hash)$/i.test(k) && v.trim().length > 0) {
          return true;
        }
        if (!/^(z|act)$/i.test(k)) continue;
        const decodedV = decodePercentStrict(v);
        if (decodedV === null) return true;
        const low = asciiLower(decodedV);
        if (low.startsWith("audio_playlist")) {
          const rest = low.slice("audio_playlist".length);
          if (rest.includes("/") || rest.split("_").length >= 3) {
            return true;
          }
        }
      }
      if (
        fragLower.includes("access_key=") ||
        fragLower.includes("access_hash=") ||
        fragLower.includes("hash=") ||
        hasPrivateVkAudioPlaylistIn(fragLower)
      ) {
        return true;
      }
    }
    if (host === "open.spotify.com" || host === "play.spotify.com") {
      if (segs.some((s) => asciiLower(s) === "collection")) {
        return true;
      }
      for (const [k, v] of parsed.searchParams.entries()) {
        if (/^pt$/i.test(k) && v.trim().length > 0) return true;
      }
    }
    if (host === "deezer.com" || host === "www.deezer.com" || host === "m.deezer.com") {
      if (segs.some((s) => asciiLower(s) === "loved" || asciiLower(s) === "profile")) {
        return true;
      }
    }
    return false;
  } catch {
    const dec = decodePercentStrict(trimmed);
    const lower = (dec ?? trimmed).toLowerCase();
    return (
      lower.includes("/s-") ||
      lower.includes("/playlists/3") ||
      lower.includes("/likes") ||
      lower.includes("audios") ||
      lower.includes("audio_playlist") ||
      lower.includes("access_key=") ||
      lower.includes("secret_token=") ||
      lower.includes("list=lm") ||
      lower.includes("browse/vllm")
    );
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
    const host = normalizeHost(parsed.hostname);
    const segs = decodeSegments(parsed.pathname);
    if (segs === null) return false;
    if (segs.some((s) => s.toLowerCase() === "album" || s.toLowerCase() === "albums")) {
      return false;
    }
    if (host === "soundcloud.com" || host === "www.soundcloud.com" || host === "m.soundcloud.com") {
      return (
        segs.length === 3 &&
        segs[1].toLowerCase() === "sets" &&
        !segs[0].toLowerCase().startsWith("s-") &&
        !segs[2].toLowerCase().startsWith("s-")
      );
    }
    if (
      host === "music.youtube.com" ||
      host === "www.youtube.com" ||
      host === "youtube.com" ||
      host === "m.youtube.com"
    ) {
      let rawList: string | null = null;
      if (asciiLower(segs[0] ?? "") === "playlist") {
        for (const [k, v] of parsed.searchParams.entries()) {
          if (/^list$/i.test(k)) {
            rawList = v;
            break;
          }
        }
      } else if (
        asciiLower(segs[0] ?? "") === "browse" &&
        segs.length === 2 &&
        asciiUpper(segs[1]).startsWith("VL")
      ) {
        rawList = segs[1].slice(2);
      }
      if (!rawList) return false;
      const upper = asciiUpper(rawList.trim());
      return upper.length > 0 && !isPrivateYoutubeListId(upper);
    }
    if (isYandexMusicHost(host)) {
      if (
        segs.length === 4 &&
        asciiLower(segs[0]) === "users" &&
        asciiLower(segs[2]) === "playlists"
      ) {
        return segs[3].trim().length > 0 && !isYandexLikesId(segs[3]);
      }
      return (
        segs.length === 2 &&
        asciiLower(segs[0]) === "playlists" &&
        segs[1].trim().length > 0 &&
        !isYandexLikesId(segs[1])
      );
    }
    if (
      host === "vk.com" ||
      host === "www.vk.com" ||
      host === "m.vk.com" ||
      host === "vk.ru" ||
      host === "www.vk.ru" ||
      host === "m.vk.ru"
    ) {
      if (
        segs.length === 3 &&
        asciiLower(segs[0]) === "music" &&
        asciiLower(segs[1]) === "playlist"
      ) {
        const parts = segs[2].split("_");
        return parts.length === 2 && isValidNonZeroI64(parts[0]) && isValidU64(parts[1]);
      }
      for (const [k, v] of parsed.searchParams.entries()) {
        if (!/^z$/i.test(k)) continue;
        const low = asciiLower(v);
        if (!low.startsWith("audio_playlist")) continue;
        const rest = low.slice("audio_playlist".length);
        if (rest.includes("/")) return false;
        const parts = rest.split("_");
        if (parts.length === 2 && isValidNonZeroI64(parts[0]) && isValidU64(parts[1])) {
          return true;
        }
      }
      return false;
    }
    if (host === "open.spotify.com" || host === "play.spotify.com") {
      for (let i = 0; i + 1 < segs.length; i++) {
        if (segs[i].toLowerCase() === "playlist" && /^[A-Za-z0-9]+$/.test(segs[i + 1])) {
          return true;
        }
      }
      return false;
    }
    if (host === "deezer.com" || host === "www.deezer.com") {
      for (let i = 0; i + 1 < segs.length; i++) {
        if (segs[i].toLowerCase() === "playlist" && /^\d+$/.test(segs[i + 1])) {
          return true;
        }
      }
      return false;
    }
    return false;
  } catch {
    return false;
  }
}
