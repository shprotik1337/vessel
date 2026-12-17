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
    case "vk":
    case "vk_music":
      return "VK Музыка";
    case "local":
      return "На устройстве";
    default:
      return provider;
  }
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

import { emitAppEvent, type AccountChangeReason } from "./appEvents.ts";

export type { AccountChangeReason };

/**
 * Broadcasts account changes so mounted components and module-scoped caches drop stale data.
 */
export function notifyAccountChanged(reason?: AccountChangeReason): void {
  emitAppEvent("vessel:account-changed", { reason });
}
