import { invokeCommand } from "../invoke";
import type {
  AccountEntitlements,
  AccountState,
  ActiveSessionInfo,
  AuthResult,
  BillingCheckoutRequest,
  BillingCheckoutResponse,
  BillingOrderStatusResponse,
  BillingStatusResponse,
  CaptchaChallenge,
  CloudSyncResult,
  CustomizationPayload,
  DiscordRpcSettings,
  DownloadBatchResult,
  FullState,
  GlobalHotkey,
  LoginRequest,
  PlansListResponse,
  ProfileMediaUploadResponse,
  ProfilePrivacySettings,
  RegisterRequest,
  StorageStats,
  SyncedUserSettings,
  TrackRef,
  UpdateProfileRequest,
  UserInfo,
  UserPresetPayload,
  UserSettingsResponse,
  VerifiedUpdateInfo,
  SaveUserSettingsRequest,
  SaveUserSettingsResponse,
} from "../types";

export type { CloudSyncResult, DiscordRpcSettings, DownloadBatchResult, SyncedUserSettings, UserSettingsResponse, SaveUserSettingsRequest, SaveUserSettingsResponse };

export async function getState(): Promise<FullState> {
  return invokeCommand<FullState>("get_state");
}

export async function resetSettings(): Promise<void> {
  return invokeCommand("reset_settings");
}

export async function resetData(): Promise<void> {
  return invokeCommand("reset_data");
}

export async function getLanguage(): Promise<string> {
  return invokeCommand<string>("get_language");
}

export async function setLanguage(language: string): Promise<void> {
  return invokeCommand("set_language", { language });
}

export async function getDiscordRpc(): Promise<boolean> {
  return invokeCommand<boolean>("get_discord_rpc");
}

export async function setDiscordRpc(enabled: boolean): Promise<void> {
  return invokeCommand("set_discord_rpc", { enabled });
}

export async function getDiscordRpcSettings(): Promise<DiscordRpcSettings> {
  return invokeCommand<DiscordRpcSettings>("get_discord_rpc_settings");
}

export async function setDiscordRpcSettings(
  settings: DiscordRpcSettings,
): Promise<DiscordRpcSettings> {
  return invokeCommand<DiscordRpcSettings>("set_discord_rpc_settings", { settings });
}

export async function pickFolder(): Promise<string | null> {
  return invokeCommand<string | null>("pick_folder");
}

export async function pickFile(extensions?: string[]): Promise<string | null> {
  return invokeCommand<string | null>("pick_file", { extensions: extensions ?? null });
}

export async function saveFileAs(
  defaultName?: string,
  extensions?: string[],
): Promise<string | null> {
  return invokeCommand<string | null>("save_file_as", {
    defaultName: defaultName ?? null,
    extensions: extensions ?? null,
  });
}

export type AppFolderKind = "downloads" | "cache" | "data";

export async function openAppFolder(folder: AppFolderKind): Promise<void> {
  return invokeCommand("open_app_folder", { folder });
}

export async function openUrl(url: string): Promise<void> {
  return invokeCommand("open_url", { url });
}

export async function getDataDir(): Promise<string> {
  return invokeCommand<string>("get_data_dir");
}

export async function getDatabasePath(): Promise<string> {
  return invokeCommand<string>("get_database_path");
}

export type VerifiedUpdateInfoDto = VerifiedUpdateInfo;

export async function checkAppUpdate(): Promise<VerifiedUpdateInfoDto | null> {
  return invokeCommand<VerifiedUpdateInfoDto | null>("check_app_update");
}

export async function installVerifiedUpdateCmd(
  downloadUrl: string,
  installerName: string,
  expectedSha256: string,
): Promise<void> {
  return invokeCommand("install_verified_update", {
    downloadUrl,
    installerName,
    expectedSha256,
  });
}

export async function windowMinimize(): Promise<void> {
  return invokeCommand("window_minimize");
}

export async function windowToggleMaximize(): Promise<void> {
  return invokeCommand("window_toggle_maximize");
}

export async function windowIsMaximized(): Promise<boolean> {
  return invokeCommand<boolean>("window_is_maximized");
}

export async function windowClose(): Promise<void> {
  return invokeCommand("window_close");
}

export async function windowStartDragging(): Promise<void> {
  return invokeCommand("window_start_dragging");
}

export async function windowSetZoom(scale: number): Promise<void> {
  return invokeCommand("window_set_zoom", { scale });
}

export async function loadImageAsDataUrl(path: string): Promise<string> {
  return invokeCommand<string>("load_image_as_data_url", { path });
}

export async function saveCustomWallpaper(sourcePath: string): Promise<string> {
  return invokeCommand<string>("save_custom_wallpaper", { sourcePath });
}

export async function getCustomization(): Promise<CustomizationPayload | null> {
  return invokeCommand<CustomizationPayload | null>("get_customization");
}

export async function getUserPresets(): Promise<UserPresetPayload[] | null> {
  return invokeCommand<UserPresetPayload[] | null>("get_user_presets");
}

export async function saveCustomization(
  customization: CustomizationPayload | object,
  userPresets?: Array<UserPresetPayload | object | null> | null,
): Promise<void> {
  return invokeCommand("save_customization", {
    customization,
    userPresets: userPresets ?? null,
  });
}

export async function downloadTrack(track: TrackRef): Promise<string> {
  return invokeCommand<string>("download_track", { track });
}

export async function downloadTrackToCache(track: TrackRef): Promise<string> {
  return invokeCommand<string>("download_track_to_cache", { track });
}

export async function downloadAllToCache(
  tracks: TrackRef[],
): Promise<DownloadBatchResult> {
  return invokeCommand<DownloadBatchResult>("download_all_to_cache", { tracks });
}

export async function getDownloadDir(): Promise<string> {
  return invokeCommand<string>("get_download_dir");
}

export async function setDownloadDir(path: string | null): Promise<void> {
  return invokeCommand("set_download_dir", { path });
}

export async function getCacheDir(): Promise<string> {
  return invokeCommand<string>("get_cache_dir");
}

export async function setCacheDir(path: string | null): Promise<void> {
  return invokeCommand("set_cache_dir", { path });
}

export async function authGetCaptcha(): Promise<CaptchaChallenge> {
  return invokeCommand<CaptchaChallenge>("auth_get_captcha");
}

export async function authRegister(req: RegisterRequest): Promise<AuthResult> {
  return invokeCommand<AuthResult>("auth_register", { req });
}

export async function authLogin(req: LoginRequest): Promise<AuthResult> {
  return invokeCommand<AuthResult>("auth_login", { req });
}

export async function authLogout(): Promise<void> {
  return invokeCommand("auth_logout");
}

export async function authLogoutAll(): Promise<void> {
  return invokeCommand("auth_logout_all");
}

export async function authListSessions(): Promise<ActiveSessionInfo[]> {
  return invokeCommand<ActiveSessionInfo[]>("auth_list_sessions");
}

export async function authRevokeSession(sessionId: string): Promise<boolean> {
  return invokeCommand<boolean>("auth_revoke_session", { sessionId });
}

export async function verifyReleaseSignature(
  manifestText: string,
  signatureHex: string,
): Promise<boolean> {
  return invokeCommand<boolean>("verify_release_signature", { manifestText, signatureHex });
}

export async function authMigrateData(): Promise<void> {
  return invokeCommand("auth_migrate_data");
}

export async function authSkipMigration(): Promise<void> {
  return invokeCommand("auth_skip_migration");
}

export async function authDownloadCloudData(): Promise<CloudSyncResult> {
  return invokeCommand<CloudSyncResult>("auth_download_cloud_data");
}

export async function authGetAccountState(): Promise<AccountState> {
  return invokeCommand<AccountState>("auth_get_account_state");
}

export async function authGetProfile(): Promise<UserInfo> {
  return invokeCommand<UserInfo>("auth_get_profile");
}

export async function getAccountEntitlements(): Promise<AccountEntitlements> {
  return invokeCommand<AccountEntitlements>("get_account_entitlements");
}

export async function getAccountPlans(): Promise<PlansListResponse> {
  return invokeCommand<PlansListResponse>("get_account_plans");
}

export async function billingGetStatus(): Promise<BillingStatusResponse> {
  return invokeCommand<BillingStatusResponse>("billing_get_status");
}

export async function billingCreateCheckout(
  req: BillingCheckoutRequest,
): Promise<BillingCheckoutResponse> {
  return invokeCommand<BillingCheckoutResponse>("billing_create_checkout", { req });
}

export async function billingGetOrderStatus(
  orderId: string,
): Promise<BillingOrderStatusResponse> {
  return invokeCommand<BillingOrderStatusResponse>("billing_get_order_status", { orderId });
}

export async function authUpdateProfile(req: UpdateProfileRequest): Promise<UserInfo> {
  return invokeCommand<UserInfo>("auth_update_profile", { req });
}

export async function authGetPrivacy(): Promise<ProfilePrivacySettings> {
  return invokeCommand<ProfilePrivacySettings>("auth_get_privacy");
}

export async function authUpdatePrivacy(
  settings: ProfilePrivacySettings,
): Promise<ProfilePrivacySettings> {
  return invokeCommand<ProfilePrivacySettings>("auth_update_privacy", { settings });
}

export async function authUploadProfileMedia(
  slot: "avatar" | "banner" | "background",
  dataBase64: string,
): Promise<ProfileMediaUploadResponse> {
  return invokeCommand<ProfileMediaUploadResponse>("auth_upload_profile_media", {
    slot,
    dataBase64,
  });
}

export async function getAutoCache(): Promise<boolean> {
  return invokeCommand<boolean>("get_auto_cache");
}

export async function setAutoCache(enabled: boolean): Promise<void> {
  return invokeCommand("set_auto_cache", { enabled });
}

export async function getAutoFallback(): Promise<boolean> {
  return invokeCommand<boolean>("get_auto_fallback");
}

export async function setAutoFallback(enabled: boolean): Promise<void> {
  return invokeCommand("set_auto_fallback", { enabled });
}

export async function getStorageStats(): Promise<StorageStats> {
  return invokeCommand<StorageStats>("get_storage_stats");
}

export async function clearStorageCache(target?: "all" | "tracks" | "covers"): Promise<StorageStats> {
  return invokeCommand<StorageStats>("clear_storage_cache", { target: target ?? null });
}

export async function authGetUserSettings(): Promise<UserSettingsResponse> {
  return invokeCommand<UserSettingsResponse>("auth_get_user_settings");
}

export async function authSaveUserSettings(req: SaveUserSettingsRequest): Promise<SaveUserSettingsResponse> {
  return invokeCommand<SaveUserSettingsResponse>("auth_save_user_settings", { req });
}

export async function authSyncSettings(localSettings?: SyncedUserSettings | null): Promise<UserSettingsResponse> {
  return invokeCommand<UserSettingsResponse>("auth_sync_settings", { localSettings: localSettings ?? null });
}

export async function getDownloadedTracks(): Promise<TrackRef[]> {
  return invokeCommand<TrackRef[]>("get_downloaded_tracks");
}

export async function removeDownloadedTrack(track: TrackRef): Promise<void> {
  return invokeCommand("remove_downloaded_track", { track });
}

export async function getLocalTracks(): Promise<TrackRef[]> {
  return invokeCommand<TrackRef[]>("get_local_tracks");
}

export async function pickAndAddLocalTracks(): Promise<TrackRef[]> {
  return invokeCommand<TrackRef[]>("pick_and_add_local_tracks");
}

export async function addLocalTrackPaths(paths: string[]): Promise<TrackRef[]> {
  return invokeCommand<TrackRef[]>("add_local_track_paths", { paths });
}

export async function removeLocalTrack(id: string): Promise<TrackRef[]> {
  return invokeCommand<TrackRef[]>("remove_local_track", { id });
}

export type GlobalHotkeyBinding = GlobalHotkey;

/** Заменяет глобальные сочетания; возвращает id тех, что заняты другой программой. */
export async function setGlobalHotkeys(hotkeys: GlobalHotkeyBinding[]): Promise<string[]> {
  return invokeCommand<string[]>("set_global_hotkeys", { hotkeys });
}
