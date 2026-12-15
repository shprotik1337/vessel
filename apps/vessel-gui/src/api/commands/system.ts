import { invoke } from "@tauri-apps/api/core";
import type {
  AccountEntitlements,
  AccountState,
  ActiveSessionInfo,
  AuthResult,
  CaptchaChallenge,
  CloudSyncResult,
  DiscordRpcSettings,
  DownloadBatchResult,
  FullState,
  LoginRequest,
  RegisterRequest,
  StorageStats,
  SyncedUserSettings,
  TrackRef,
  UpdateProfileRequest,
  UserInfo,
  UserSettingsResponse,
  SaveUserSettingsRequest,
  SaveUserSettingsResponse,
} from "../types";

export type { CloudSyncResult, DiscordRpcSettings, DownloadBatchResult, SyncedUserSettings, UserSettingsResponse, SaveUserSettingsRequest, SaveUserSettingsResponse };

export async function getState(): Promise<FullState> {
  return invoke<FullState>("get_state");
}

export async function resetSettings(): Promise<void> {
  return invoke("reset_settings");
}

export async function resetData(): Promise<void> {
  return invoke("reset_data");
}

export async function getLanguage(): Promise<string> {
  return invoke<string>("get_language");
}

export async function setLanguage(language: string): Promise<void> {
  return invoke("set_language", { language });
}

export async function getDiscordRpc(): Promise<boolean> {
  return invoke<boolean>("get_discord_rpc");
}

export async function setDiscordRpc(enabled: boolean): Promise<void> {
  return invoke("set_discord_rpc", { enabled });
}

export async function getDiscordRpcSettings(): Promise<DiscordRpcSettings> {
  return invoke<DiscordRpcSettings>("get_discord_rpc_settings");
}

export async function setDiscordRpcSettings(
  settings: DiscordRpcSettings,
): Promise<DiscordRpcSettings> {
  return invoke<DiscordRpcSettings>("set_discord_rpc_settings", { settings });
}

export async function pickFolder(): Promise<string | null> {
  return invoke<string | null>("pick_folder");
}

export async function pickFile(extensions?: string[]): Promise<string | null> {
  return invoke<string | null>("pick_file", { extensions: extensions ?? null });
}

export async function saveFileAs(
  defaultName?: string,
  extensions?: string[],
): Promise<string | null> {
  return invoke<string | null>("save_file_as", {
    defaultName: defaultName ?? null,
    extensions: extensions ?? null,
  });
}

export type AppFolderKind = "downloads" | "cache" | "data";

export async function openAppFolder(folder: AppFolderKind): Promise<void> {
  return invoke("open_app_folder", { folder });
}

export async function openUrl(url: string): Promise<void> {
  return invoke("open_url", { url });
}

export async function getDataDir(): Promise<string> {
  return invoke<string>("get_data_dir");
}

export async function getDatabasePath(): Promise<string> {
  return invoke<string>("get_database_path");
}

export interface VerifiedUpdateInfoDto {
  has_update: boolean;
  current_version: string;
  latest_version: string;
  release_name: string;
  release_notes: string;
  release_url: string;
  published_at: string;
  download_url: string;
  installer_name: string;
  installer_size: number;
  signature_verified: boolean;
  installer_sha256: string;
}

export async function checkAppUpdate(): Promise<VerifiedUpdateInfoDto | null> {
  return invoke<VerifiedUpdateInfoDto | null>("check_app_update");
}

export async function installVerifiedUpdateCmd(
  downloadUrl: string,
  installerName: string,
  expectedSha256: string,
): Promise<void> {
  return invoke("install_verified_update", {
    downloadUrl,
    installerName,
    expectedSha256,
  });
}

export async function windowMinimize(): Promise<void> {
  return invoke("window_minimize");
}

export async function windowToggleMaximize(): Promise<void> {
  return invoke("window_toggle_maximize");
}

export async function windowIsMaximized(): Promise<boolean> {
  return invoke<boolean>("window_is_maximized");
}

export async function windowClose(): Promise<void> {
  return invoke("window_close");
}

export async function windowStartDragging(): Promise<void> {
  return invoke("window_start_dragging");
}

export async function windowSetZoom(scale: number): Promise<void> {
  return invoke("window_set_zoom", { scale });
}

export async function loadImageAsDataUrl(path: string): Promise<string> {
  return invoke<string>("load_image_as_data_url", { path });
}

export async function saveCustomWallpaper(sourcePath: string): Promise<string> {
  return invoke<string>("save_custom_wallpaper", { sourcePath });
}

export async function getCustomization(): Promise<any | null> {
  return invoke<any | null>("get_customization");
}

export async function getUserPresets(): Promise<any[] | null> {
  return invoke<any[] | null>("get_user_presets");
}

export async function saveCustomization(customization: any, userPresets?: any): Promise<void> {
  return invoke("save_customization", {
    customization,
    userPresets: userPresets ?? null,
  });
}

export async function downloadTrack(track: TrackRef): Promise<string> {
  return invoke<string>("download_track", { track });
}

export async function downloadTrackToCache(track: TrackRef): Promise<string> {
  return invoke<string>("download_track_to_cache", { track });
}

export async function downloadAllToCache(
  tracks: TrackRef[],
): Promise<DownloadBatchResult> {
  return invoke<DownloadBatchResult>("download_all_to_cache", { tracks });
}

export async function getDownloadDir(): Promise<string> {
  return invoke<string>("get_download_dir");
}

export async function setDownloadDir(path: string | null): Promise<void> {
  return invoke("set_download_dir", { path });
}

export async function getCacheDir(): Promise<string> {
  return invoke<string>("get_cache_dir");
}

export async function setCacheDir(path: string | null): Promise<void> {
  return invoke("set_cache_dir", { path });
}

export async function authGetCaptcha(): Promise<CaptchaChallenge> {
  return invoke<CaptchaChallenge>("auth_get_captcha");
}

export async function authRegister(req: RegisterRequest): Promise<AuthResult> {
  return invoke<AuthResult>("auth_register", { req });
}

export async function authLogin(req: LoginRequest): Promise<AuthResult> {
  return invoke<AuthResult>("auth_login", { req });
}

export async function authLogout(): Promise<void> {
  return invoke("auth_logout");
}

export async function authLogoutAll(): Promise<void> {
  return invoke("auth_logout_all");
}

export async function authListSessions(): Promise<ActiveSessionInfo[]> {
  return invoke<ActiveSessionInfo[]>("auth_list_sessions");
}

export async function authRevokeSession(sessionId: string): Promise<boolean> {
  return invoke<boolean>("auth_revoke_session", { sessionId });
}

export async function verifyReleaseSignature(
  manifestText: string,
  signatureHex: string,
): Promise<boolean> {
  return invoke<boolean>("verify_release_signature", { manifestText, signatureHex });
}

export async function authMigrateData(): Promise<void> {
  return invoke("auth_migrate_data");
}

export async function authSkipMigration(): Promise<void> {
  return invoke("auth_skip_migration");
}

export async function authDownloadCloudData(): Promise<CloudSyncResult> {
  return invoke<CloudSyncResult>("auth_download_cloud_data");
}

export async function authGetAccountState(): Promise<AccountState> {
  return invoke<AccountState>("auth_get_account_state");
}

export async function authGetProfile(): Promise<UserInfo> {
  return invoke<UserInfo>("auth_get_profile");
}

export async function getAccountEntitlements(): Promise<AccountEntitlements> {
  return invoke<AccountEntitlements>("get_account_entitlements");
}

export async function authUpdateProfile(req: UpdateProfileRequest): Promise<UserInfo> {
  return invoke<UserInfo>("auth_update_profile", { req });
}

export async function getAutoCache(): Promise<boolean> {
  return invoke<boolean>("get_auto_cache");
}

export async function setAutoCache(enabled: boolean): Promise<void> {
  return invoke("set_auto_cache", { enabled });
}

export async function getAutoFallback(): Promise<boolean> {
  return invoke<boolean>("get_auto_fallback");
}

export async function setAutoFallback(enabled: boolean): Promise<void> {
  return invoke("set_auto_fallback", { enabled });
}

export async function getStorageStats(): Promise<StorageStats> {
  return invoke<StorageStats>("get_storage_stats");
}

export async function clearStorageCache(target?: "all" | "tracks" | "covers"): Promise<StorageStats> {
  return invoke<StorageStats>("clear_storage_cache", { target: target ?? null });
}

export async function authGetUserSettings(): Promise<UserSettingsResponse> {
  return invoke<UserSettingsResponse>("auth_get_user_settings");
}

export async function authSaveUserSettings(req: SaveUserSettingsRequest): Promise<SaveUserSettingsResponse> {
  return invoke<SaveUserSettingsResponse>("auth_save_user_settings", { req });
}

export async function authSyncSettings(localSettings?: SyncedUserSettings | null): Promise<UserSettingsResponse> {
  return invoke<UserSettingsResponse>("auth_sync_settings", { localSettings: localSettings ?? null });
}

export async function getDownloadedTracks(): Promise<TrackRef[]> {
  return invoke<TrackRef[]>("get_downloaded_tracks");
}

export async function removeDownloadedTrack(track: TrackRef): Promise<void> {
  return invoke("remove_downloaded_track", { track });
}

export async function getLocalTracks(): Promise<TrackRef[]> {
  return invoke<TrackRef[]>("get_local_tracks");
}

export async function pickAndAddLocalTracks(): Promise<TrackRef[]> {
  return invoke<TrackRef[]>("pick_and_add_local_tracks");
}

export async function addLocalTrackPaths(paths: string[]): Promise<TrackRef[]> {
  return invoke<TrackRef[]>("add_local_track_paths", { paths });
}

export async function removeLocalTrack(id: string): Promise<TrackRef[]> {
  return invoke<TrackRef[]>("remove_local_track", { id });
}

export interface GlobalHotkeyBinding {
  id: string;
  ctrl: boolean;
  alt: boolean;
  shift: boolean;
  /** Клавиша в обозначениях `KeyboardEvent.code`. */
  code: string;
  /** Повторять, пока клавиша зажата. */
  repeat: boolean;
}

/** Заменяет глобальные сочетания; возвращает id тех, что заняты другой программой. */
export async function setGlobalHotkeys(hotkeys: GlobalHotkeyBinding[]): Promise<string[]> {
  return invoke<string[]>("set_global_hotkeys", { hotkeys });
}
