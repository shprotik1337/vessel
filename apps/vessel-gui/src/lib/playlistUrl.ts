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
