import type { Playlist } from "../../api/types";

export interface SearchPlatform {
  key: string;
  label: string;
  color: string;
}

export const SEARCH_PLATFORMS: SearchPlatform[] = [
  { key: "soundcloud", label: "SoundCloud", color: "#FF5500" },
  { key: "youtube_music", label: "YouTube Music", color: "#FF0000" },
  { key: "deezer", label: "Deezer", color: "#A238FF" },
  { key: "yandex_music", label: "Yandex Music", color: "#FFCC00" },
  { key: "vk_music", label: "VK Музыка", color: "#0077FF" },
];

export const PROVIDER_VALUE: Record<string, string> = {
  soundcloud: "soundcloud",
  deezer: "deezer",
  youtube_music: "youtube_music",
  yandex_music: "yandex_music",
  vk_music: "vk_music",
};

export type SearchCategory = "all" | "tracks" | "playlists" | "albums" | "artists";

export interface PreviewState {
  playlist: Playlist | null;
  loading: boolean;
  provider: string | null;
}
