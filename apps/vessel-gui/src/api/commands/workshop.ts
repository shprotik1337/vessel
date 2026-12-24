import { invokeCommand } from "../invoke";
import { imageProxyUrl } from "../../lib/imageProxy";
import type {
  WorkshopInstallResponse,
  WorkshopItem,
  WorkshopKind,
  WorkshopListResponse,
  WorkshopPublishRequest,
  WorkshopSort,
} from "../generated/contracts";

export type {
  WorkshopInstallResponse,
  WorkshopItem,
  WorkshopKind,
  WorkshopListResponse,
  WorkshopPublishRequest,
  WorkshopSort,
};

export function workshopMediaUrl(mediaId: string): string {
  return imageProxyUrl("workshop_media", mediaId);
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
