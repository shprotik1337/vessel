import { useCallback, useState } from "react";
import type { FullState } from "../api/types";
import * as api from "../api/commands";
import { resolveFontFamily, type AccountChangeReason } from "../lib/utils";

const PRESERVED_DEVICE_STORAGE_KEYS = new Set([
  "vessel_lang",
  "vessel_scale",
  "vessel_scale_windowed",
  "vessel_scale_fullscreen",
]);

function clearAccountLocalStorage() {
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
  setIsSettingsOpen: (open: boolean) => void;
  refresh: () => Promise<void>;
  setState: (state: FullState) => void;
  triggerAutoplayLast: (state: FullState) => void;
  showToast: (message: string, error?: boolean, durationMs?: number) => void;
  resetSessionCaches: (reason?: AccountChangeReason) => void;
}

export function useAccountState({
  setView,
  setIsSettingsOpen,
  refresh,
  setState,
  triggerAutoplayLast,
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
    try {
      if (skipBackendCall !== true) {
        await api.authLogout();
      }
      clearAccountLocalStorage();
      if (typeof document !== "undefined") {
        document.body.style.fontFamily = resolveFontFamily("Inter");
        document.documentElement.style.setProperty("--custom-font", "Inter");
      }
      resetSessionCaches("logout");
      await refresh();
      setView("auth");
    } catch (e: any) {
      showToast(String(e), true);
    }
  }, [refresh, resetSessionCaches, setView, showToast]);

  const continueGuest = useCallback(async () => {
    try {
      await api.authContinueGuest();
      resetSessionCaches("guest");
      setView("home");
      const fresh = await api.getState();
      setState(fresh);
      await refresh();
      triggerAutoplayLast(fresh);
    } catch (e: any) {
      showToast(String(e), true);
    }
  }, [showToast, resetSessionCaches, refresh, triggerAutoplayLast, setView, setState]);

  return {
    isAuthModalOpen,
    setIsAuthModalOpen,
    isMigrationModalOpen,
    setIsMigrationModalOpen,
    openAuthModal,
    closeAuthModal,
    logoutAccount,
    continueGuest,
  };
}
