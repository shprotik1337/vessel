import pkg from "../../package.json";
import type { UpdateProgressPayload } from "../api/types";
import {
  checkAppUpdate,
  installVerifiedUpdateCmd,
  openUrl,
} from "../api/commands";

export const APP_CURRENT_VERSION = pkg.version;
export const GITHUB_REPO = "shprotik1337/vessel";
const ALLOWED_RELEASE_HTML_PREFIX = `https://github.com/${GITHUB_REPO}/releases/`;
const ALLOWED_RELEASE_DOWNLOAD_PREFIX = `https://github.com/${GITHUB_REPO}/releases/download/`;

export interface UpdateInfo {
  hasUpdate: boolean;
  currentVersion: string;
  latestVersion: string;
  releaseName: string;
  releaseNotes: string;
  releaseUrl: string;
  publishedAt: string;
  downloadUrl?: string;
  installerName?: string;
  installerSize?: number;
  /** Автоустановка на этой ОС недоступна: обновление ставится вручную. */
  manualOnly?: boolean;
  signatureVerified: boolean;
  installerSha256?: string;
}

export type UpdateProgressEvent = UpdateProgressPayload;

import { normalizeVersion, compareVersions } from "./semver";
export { normalizeVersion, compareVersions };

export function isAllowedReleasePageUrl(url: string | undefined | null): boolean {
  if (!url) return false;
  const trimmed = url.trim();
  if (trimmed.includes("..")) return false;
  try {
    const parsed = new URL(trimmed);
    return (
      parsed.protocol === "https:" &&
      parsed.hostname === "github.com" &&
      !parsed.username &&
      !parsed.password &&
      !parsed.pathname.includes("..") &&
      parsed.pathname.startsWith(`/${GITHUB_REPO}/releases/`) &&
      trimmed.startsWith(ALLOWED_RELEASE_HTML_PREFIX)
    );
  } catch {
    return false;
  }
}

export function isAllowedReleaseAssetUrl(url: string | undefined | null): boolean {
  if (!url) return false;
  const trimmed = url.trim();
  if (trimmed.includes("..")) return false;
  try {
    const parsed = new URL(trimmed);
    return (
      parsed.protocol === "https:" &&
      parsed.hostname === "github.com" &&
      !parsed.username &&
      !parsed.password &&
      !parsed.pathname.includes("..") &&
      parsed.pathname.startsWith(`/${GITHUB_REPO}/releases/download/`) &&
      trimmed.startsWith(ALLOWED_RELEASE_DOWNLOAD_PREFIX)
    );
  } catch {
    return false;
  }
}

/**
 * Fail-closed проверка обновлений через Rust-ядро (обязательная проверка Ed25519-подписи SHA256SUMS.txt).
 */
export async function checkForUpdates(
  currentVersion = APP_CURRENT_VERSION,
): Promise<UpdateInfo | null> {
  try {
    const dto = await checkAppUpdate();
    if (!dto) {
      return null;
    }

    if (!dto.has_update) {
      return {
        hasUpdate: false,
        currentVersion: dto.current_version || currentVersion,
        latestVersion: dto.latest_version || currentVersion,
        releaseName: dto.release_name || `Vessel ${currentVersion}`,
        releaseNotes: dto.release_notes || "",
        releaseUrl: isAllowedReleasePageUrl(dto.release_url)
          ? dto.release_url
          : `https://github.com/${GITHUB_REPO}/releases/`,
        publishedAt: dto.published_at || "",
        signatureVerified: false,
      };
    }

    // Linux: для этой ОС в релизе нет установщика — только уведомление со ссылкой на страницу релиза.
    const manualOnly = !dto.installer_name && !dto.download_url;
    if (manualOnly) {
      return {
        hasUpdate: true,
        manualOnly: true,
        currentVersion: dto.current_version || currentVersion,
        latestVersion: dto.latest_version,
        releaseName: dto.release_name || `Vessel ${dto.latest_version}`,
        releaseNotes: dto.release_notes || "",
        releaseUrl: isAllowedReleasePageUrl(dto.release_url)
          ? dto.release_url
          : `https://github.com/${GITHUB_REPO}/releases/`,
        publishedAt: dto.published_at || "",
        signatureVerified: false,
      };
    }

    // FAIL-CLOSED: если есть обновление, требуем подтверждённую подпись Ed25519, валидный SHA-256 и URL официального репо
    if (
      !dto.signature_verified ||
      !dto.installer_name ||
      !/^[0-9a-f]{64}$/i.test(dto.installer_sha256 || "") ||
      !isAllowedReleaseAssetUrl(dto.download_url)
    ) {
      console.error("[Updater] Blocked unverified or unsigned release payload");
      return null;
    }

    return {
      hasUpdate: true,
      currentVersion: dto.current_version || currentVersion,
      latestVersion: dto.latest_version,
      releaseName: dto.release_name || `Vessel ${dto.latest_version}`,
      releaseNotes: dto.release_notes || "",
      releaseUrl: isAllowedReleasePageUrl(dto.release_url)
        ? dto.release_url
        : `https://github.com/${GITHUB_REPO}/releases/`,
      publishedAt: dto.published_at || "",
      downloadUrl: dto.download_url,
      installerName: dto.installer_name,
      installerSize: dto.installer_size,
      signatureVerified: true,
      installerSha256: dto.installer_sha256.toLowerCase(),
    };
  } catch (err) {
    console.warn("[Updater] Failed to check/verify updates:", err);
    return null;
  }
}

/**
 * Скачивает обновление внутри Vessel, проверяет SHA-256 по подписанному Ed25519-манифесту и запускает установщик.
 */
export async function installVerifiedUpdate(info: UpdateInfo): Promise<void> {
  if (
    !info.hasUpdate ||
    !info.signatureVerified ||
    !info.downloadUrl ||
    !info.installerName ||
    !info.installerSha256 ||
    !/^[0-9a-f]{64}$/i.test(info.installerSha256) ||
    !isAllowedReleaseAssetUrl(info.downloadUrl)
  ) {
    throw new Error("Обновление заблокировано: отсутствует проверенная цифровая подпись релиза.");
  }
  await installVerifiedUpdateCmd(
    info.downloadUrl,
    info.installerName,
    info.installerSha256,
  );
}

/**
 * Безопасно открывает внешний http/https URL в системном браузере через Rust (без window.open fallback).
 */
export async function openExternal(url: string): Promise<void> {
  if (!url || typeof url !== "string") return;
  const trimmed = url.trim();
  let parsed: URL;
  try {
    parsed = new URL(trimmed);
  } catch {
    return;
  }
  if (parsed.protocol !== "https:" && parsed.protocol !== "http:") {
    return;
  }
  if (parsed.username || parsed.password) {
    return;
  }
  try {
    await openUrl(parsed.toString());
  } catch (e) {
    console.warn("[Updater] openUrl rejected:", e);
  }
}
