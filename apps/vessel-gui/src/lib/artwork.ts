import type { ImageProxyConfig } from "../api/types";
import { imageProxyUrl, toLocalProxyUrl } from "./imageProxy.ts";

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

function isLocalAssetOrProxyHttpUrl(url: string): boolean {
  try {
    const parsed = new URL(url);
    const protocol = parsed.protocol.toLowerCase();
    const host = parsed.hostname.toLowerCase();
    return (
      (protocol === "http:" || protocol === "https:") &&
      (host === "vessel-img.localhost" || host === "asset.localhost")
    );
  } catch {
    return /^https?:\/\/(?:vessel-img|asset)\.localhost(?:[/:?#]|$)/i.test(url);
  }
}

/** Готовые ответы: один и тот же адрес спрашивают при каждой перерисовке карточки. */
const resolvedLinks = new Map<string, string | undefined>();
/** Встроенные картинки весят сотни килобайт, поэтому их помним совсем немного. */
const resolvedInline = new Map<string, string | undefined>();
const MAX_LINKS = 600;
const MAX_INLINE = 24;

export function resolveArtworkUrl(url: string | null | undefined): string | undefined {
  if (!url || typeof url !== "string") return undefined;
  const inline = url.length > 2048;
  const cache = inline ? resolvedInline : resolvedLinks;
  if (cache.has(url)) return cache.get(url);
  const resolved = resolveFresh(url);
  if (cache.size >= (inline ? MAX_INLINE : MAX_LINKS)) cache.delete(cache.keys().next().value!);
  cache.set(url, resolved);
  return resolved;
}

function resolveFresh(url: string): string | undefined {
  const trimmed = url.trim();
  if (!trimmed) return undefined;

  // Схема видна по началу строки, целиком встроенную картинку не копируем
  const lower = trimmed.slice(0, 16).toLowerCase();

  if (lower.startsWith("data:")) {
    return SAFE_RASTER_DATA_RE.test(trimmed) ? trimmed : undefined;
  }

  if (trimmed.startsWith("/api/v1/media/profile/")) {
    const mediaId = trimmed.slice("/api/v1/media/profile/".length).split(/[?#]/)[0];
    if (mediaId && /^[0-9a-f]{64}\.(png|jpg|webp|gif)$/i.test(mediaId)) {
      return imageProxyUrl("profile_media", mediaId.toLowerCase());
    }
    return undefined;
  }

  if (
    lower.startsWith("blob:") ||
    (trimmed.startsWith("/") && !trimmed.startsWith("//")) ||
    lower.startsWith("asset:") ||
    lower.startsWith("vessel-img://") ||
    isLocalAssetOrProxyHttpUrl(trimmed)
  ) {
    return toLocalProxyUrl(trimmed);
  }

  if (/^https?:\/\//i.test(trimmed)) {
    return imageProxyUrl("url", trimmed);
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
