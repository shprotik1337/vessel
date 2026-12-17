import type { ImageProxyConfig } from "../api/types";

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
  if (lower.includes("userapi.com") || lower.includes("vkuserphoto.net")) {
    return "vk_music";
  }
  return null;
}

export const SAFE_RASTER_DATA_RE =
  /^data:image\/(png|jpeg|jpg|webp|gif|bmp|avif);base64,[A-Za-z0-9+/=]+$/i;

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
