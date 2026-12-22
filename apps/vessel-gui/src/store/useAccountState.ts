import { useCallback, useState } from "react";
import * as api from "../api/commands";
import { applyUserFont, type AccountChangeReason } from "../lib/utils";
import { STORAGE_KEYS } from "../lib/storageKeys";

const PRESERVED_DEVICE_STORAGE_KEYS = new Set<string>([
  STORAGE_KEYS.LANG_LEGACY,
  STORAGE_KEYS.SCALE,
  STORAGE_KEYS.SCALE_WINDOWED,
  STORAGE_KEYS.SCALE_FULLSCREEN,
]);

export function clearAccountLocalStorage() {
  try {
    for (const key of Object.keys(localStorage)) {
      if (key.startsWith("vessel_") && !PRESERVED_DEVICE_STORAGE_KEYS.has(key)) {
        localStorage.removeItem(key);
      }
    }
  } catch {}
}

interface UseAccountStateProps {
  setView: (view: string) => void;
  resetToView: (view: string) => void;
  setIsSettingsOpen: (open: boolean) => void;
  refresh: () => Promise<void>;
  showToast: (message: string, error?: boolean, durationMs?: number) => void;
  resetSessionCaches: (reason?: AccountChangeReason) => void;
}

export function useAccountState({
  setView,
  resetToView,
  setIsSettingsOpen,
  refresh,
  showToast,
  resetSessionCaches,
}: UseAccountStateProps) {
  const [isAuthModalOpen, setIsAuthModalOpen] = useState(false);
  const [isMigrationModalOpen, setIsMigrationModalOpen] = useState(false);

  const openAuthModal = useCallback(() => {
    setIsSettingsOpen(false);
    setView("auth");
  }, [setIsSettingsOpen, setView]);

  const closeAuthModal = useCallback(() => setIsAuthModalOpen(false), []);

  const logoutAccount = useCallback(async (skipBackendCall = false) => {
    let backendError: unknown = null;
    try {
      if (skipBackendCall !== true) {
        await api.authLogout();
      }
    } catch (e: unknown) {
      backendError = e;
    } finally {
      clearAccountLocalStorage();
      if (typeof document !== "undefined") {
        applyUserFont("Inter");
      }
      resetSessionCaches("logout");
      resetToView("auth");
      await refresh().catch(() => {});
    }
    if (backendError) {
      showToast(String(backendError), true);
    }
  }, [refresh, resetSessionCaches, resetToView, showToast]);

  return {
    isAuthModalOpen,
    setIsAuthModalOpen,
    isMigrationModalOpen,
    setIsMigrationModalOpen,
    openAuthModal,
    closeAuthModal,
    logoutAccount,
  };
}
