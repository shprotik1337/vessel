import { invokeCommand } from "../invoke";

export type WorkshopKind = "preset" | "wallpaper" | "equalizer";
export type WorkshopSort = "popular" | "newest" | "downloads";

export interface WorkshopItem {
  id: string;
  kind: WorkshopKind;
  title: string;
  description: string;
  tags: string[];
  author_id: string;
  author_username: string;
  author_display_name?: string | null;
  author_avatar_url?: string | null;
  preview_media_ids: string[];
  wallpaper_media_id?: string | null;
  payload: Record<string, unknown>;
  downloads_count: number;
  installed: boolean;
  is_owner: boolean;
  created_at_ms: number;
  updated_at_ms: number;
}

export interface WorkshopListResponse {
  items: WorkshopItem[];
  total: number;
  has_more: boolean;
}

export interface WorkshopPublishRequest {
  kind: WorkshopKind;
  title: string;
  description: string;
  tags: string[];
  payload: Record<string, unknown>;
  preview_data_urls: string[];
  wallpaper_data_url?: string | null;
  extra_media_data_urls?: Record<string, string>;
}

export interface WorkshopInstallResponse {
  item_id: string;
  installed: boolean;
  downloads_count: number;
}

export function workshopMediaUrl(mediaId: string): string {
  return `http://vessel-img.localhost/?workshop_media=${encodeURIComponent(mediaId)}`;
}

export const workshopList = (params: {
  kind?: WorkshopKind | "all";
  sort?: WorkshopSort;
  q?: string;
  installed?: boolean;
  limit?: number;
  offset?: number;
} = {}) =>
  invokeCommand<WorkshopListResponse>("workshop_list", {
    kind: params.kind && params.kind !== "all" ? params.kind : null,
    sort: params.sort ?? "popular",
    q: params.q?.trim() ? params.q.trim() : null,
    installed: params.installed ?? false,
    limit: params.limit ?? 30,
    offset: params.offset ?? 0,
  });

export const workshopPublish = (req: WorkshopPublishRequest) =>
  invokeCommand<WorkshopItem>("workshop_publish", { req });

export const workshopInstall = (itemId: string) =>
  invokeCommand<WorkshopInstallResponse>("workshop_install", { itemId });

export const workshopUninstall = (itemId: string) =>
  invokeCommand<WorkshopInstallResponse>("workshop_uninstall", { itemId });

export const workshopDelete = (itemId: string) =>
  invokeCommand<void>("workshop_delete", { itemId });

export const workshopReport = (itemId: string, reason: string) =>
  invokeCommand<void>("workshop_report", { itemId, reason });

export const workshopDownloadWallpaper = (mediaId: string) =>
  invokeCommand<string>("workshop_download_wallpaper", { mediaId });

export const workshopRemoveLocalWallpaper = (mediaId: string) =>
  invokeCommand<void>("workshop_remove_local_wallpaper", { mediaId });

export const workshopReadWallpaperDataUrl = (wallpaperUrl: string) =>
  invokeCommand<string | null>("workshop_read_wallpaper_data_url", { wallpaperUrl });

export interface SavedCustomFileInfo {
  url: string;
  name: string;
  kind: "image" | "gif";
}

export const saveCustomWallpaperFromUrl = (url: string) =>
  invokeCommand<SavedCustomFileInfo>("save_custom_wallpaper_from_url", { url });
