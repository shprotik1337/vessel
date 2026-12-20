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

function pluralRuForm(n: number, one: string, few: string, many: string): string {
  const mod10 = n % 10;
  const mod100 = n % 100;
  if (mod10 === 1 && mod100 !== 11) return one;
  if (mod10 >= 2 && mod10 <= 4 && (mod100 < 12 || mod100 > 14)) return few;
  return many;
}

/**
 * Относительное время («5 мин назад» / «5m ago»). `lang` по умолчанию `"en"` —
 * передавайте язык интерфейса везде, где он доступен.
 */
export function relativeTime(ms: number, lang: "ru" | "en" = "en"): string {
  const diff = Date.now() - ms;
  const minutes = Math.floor(diff / 60_000);
  const hours = Math.floor(minutes / 60);
  const days = Math.floor(hours / 24);
  const weeks = Math.floor(days / 7);
  const months = Math.floor(days / 30);
  const years = Math.floor(days / 365);
  if (lang === "ru") {
    if (minutes < 1) return "только что";
    if (minutes < 60) return `${minutes} мин назад`;
    if (hours < 24) return `${hours} ч назад`;
    if (days === 1) return "вчера";
    if (days < 7) return `${days} ${pluralRuForm(days, "день", "дня", "дней")} назад`;
    if (weeks < 5) return `${weeks} ${pluralRuForm(weeks, "неделю", "недели", "недель")} назад`;
    if (months < 12) return `${months} ${pluralRuForm(months, "месяц", "месяца", "месяцев")} назад`;
    return `${years} ${pluralRuForm(years, "год", "года", "лет")} назад`;
  }
  if (minutes < 1) return "just now";
  if (minutes < 60) return `${minutes}m ago`;
  if (hours < 24) return `${hours}h ago`;
  if (days === 1) return "yesterday";
  if (days < 7) return `${days}d ago`;
  if (weeks < 5) return `${weeks}w ago`;
  if (months < 12) return `${months}mo ago`;
  return `${years}y ago`;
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
