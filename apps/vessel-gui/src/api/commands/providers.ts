import { invoke } from "@tauri-apps/api/core";
import type { ProviderStatus } from "../types";

export async function getProviderStatus(): Promise<ProviderStatus[]> {
  return invoke<ProviderStatus[]>("get_provider_status");
}

export async function saveCredential(provider: string, value: string): Promise<void> {
  return invoke("save_credential", { provider, value });
}

export async function probeCredential(provider: string, value: string): Promise<boolean> {
  return invoke<boolean>("probe_credential", { provider, value });
}

export async function probeSavedCredential(provider: string): Promise<boolean> {
  return invoke<boolean>("probe_saved_credential", { provider });
}

export async function removeCredential(provider: string): Promise<void> {
  return invoke("remove_credential", { provider });
}

export async function setProviderEnabled(provider: string, enabled: boolean): Promise<void> {
  return invoke("set_provider_enabled", { provider, enabled });
}

export async function getSpotifyPlaybackSource(): Promise<string> {
  return invoke<string>("get_spotify_playback_source");
}

export async function setSpotifyPlaybackSource(source: string): Promise<void> {
  return invoke("set_spotify_playback_source", { source });
}

export async function spotifyBrowserLogin(): Promise<void> {
  return invoke("spotify_browser_login");
}

export async function spotifyCaptureCookies(): Promise<string> {
  return invoke<string>("spotify_capture_cookies");
}

export async function spotifyLoginWindowOpen(): Promise<boolean> {
  return invoke<boolean>("spotify_login_window_open");
}

export async function spotifyAuthCancel(): Promise<void> {
  return invoke("spotify_auth_cancel");
}

export async function soundcloudBrowserLogin(): Promise<void> {
  return invoke("soundcloud_browser_login");
}

export async function soundcloudLoginWindowOpen(): Promise<boolean> {
  return invoke<boolean>("soundcloud_login_window_open");
}

export async function soundcloudAuthCancel(): Promise<void> {
  return invoke("soundcloud_auth_cancel");
}

export async function deezerBrowserLogin(): Promise<void> {
  return invoke("deezer_browser_login");
}

export async function deezerLoginWindowOpen(): Promise<boolean> {
  return invoke<boolean>("deezer_login_window_open");
}

export async function deezerAuthCancel(): Promise<void> {
  return invoke("deezer_auth_cancel");
}

export async function yandexBrowserLogin(): Promise<void> {
  return invoke("yandex_browser_login");
}

export async function yandexLoginWindowOpen(): Promise<boolean> {
  return invoke<boolean>("yandex_login_window_open");
}

export async function yandexAuthCancel(): Promise<void> {
  return invoke("yandex_auth_cancel");
}

// kind (GUI) -> protocol-сегмент провайдера для маршрутов
export const PROVIDER_SEGMENT: Record<string, string> = {
  soundcloud: "soundcloud",
  yandex: "yandex_music",
  deezer: "deezer",
  spotify: "spotify",
  youtube_music: "youtube_music",
};
