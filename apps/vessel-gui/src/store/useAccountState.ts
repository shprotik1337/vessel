import { useCallback, useState } from "react";
import type { FullState } from "../api/types";
import * as api from "../api/commands";

interface UseAccountStateProps {
  setView: (view: string) => void;
  setIsSettingsOpen: (open: boolean) => void;
  refresh: () => Promise<void>;
  setState: (state: FullState) => void;
  triggerAutoplayLast: (state: FullState) => void;
  showToast: (message: string, error?: boolean, durationMs?: number) => void;
  resetSessionCaches: () => void;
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

  const logoutAccount = useCallback(async () => {
    try {
      await api.authLogout();
      resetSessionCaches();
      await refresh();
      setView("auth");
    } catch (e: any) {
      showToast(String(e), true);
    }
  }, [refresh, resetSessionCaches, setView, showToast]);

  const continueGuest = useCallback(async () => {
    try {
      await api.authContinueGuest();
      resetSessionCaches();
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
