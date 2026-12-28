import { convertFileSrc } from "@tauri-apps/api/core";

const WEBVIEW2_BASE = "http://vessel-img.localhost/";
const PROXY_BASE_RE = /^(?:https?:\/\/vessel-img\.localhost|vessel-img:\/\/localhost)\//i;

/** Базовый URL протокола vessel-img: WebView2 и WebKitGTK записывают кастомные схемы по-разному. */
function imageProxyBase(): string {
  try {
    return convertFileSrc("", "vessel-img");
  } catch {
    // вне Tauri (тесты)
    return WEBVIEW2_BASE;
  }
}

export function imageProxyUrl(param: "url" | "file" | "workshop_media" | "profile_media", value: string): string {
  return `${imageProxyBase()}?${param}=${encodeURIComponent(value)}`;
}

/** Приводит URL прокси, сохранённый на другой ОС, к форме текущей. */
export function toLocalProxyUrl(url: string): string {
  return url.replace(PROXY_BASE_RE, () => imageProxyBase());
}
