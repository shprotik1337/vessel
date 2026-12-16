import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import type { AccountEntitlements } from "../api/types";
import * as api from "../api/commands";
import { onAppEvent } from "../lib/appEvents";

export interface AccountSubscriptionContextValue {
  entitlements: AccountEntitlements | null;
  loading: boolean;
  refreshEntitlements: () => Promise<void>;
}

const AccountSubscriptionContext = createContext<AccountSubscriptionContextValue | null>(null);

export function AccountSubscriptionProvider({
  isAuthenticated,
  serverOffline,
  userId,
  children,
}: {
  isAuthenticated: boolean;
  serverOffline: boolean;
  userId: string | null;
  children: ReactNode;
}) {
  const [entitlements, setEntitlements] = useState<AccountEntitlements | null>(null);
  const [loading, setLoading] = useState<boolean>(false);

  const refreshEntitlements = useCallback(async () => {
    if (!isAuthenticated || serverOffline) {
      return;
    }
    setLoading(true);
    try {
      const next = await api.getAccountEntitlements();
      setEntitlements(next);
    } catch {
      // keep previous state or null on transient failure
    } finally {
      setLoading(false);
    }
  }, [isAuthenticated, serverOffline]);

  useEffect(() => {
    if (!isAuthenticated) {
      setEntitlements(null);
      setLoading(false);
      return;
    }
    if (!serverOffline) {
      void refreshEntitlements();
    }
  }, [isAuthenticated, serverOffline, userId, refreshEntitlements]);

  useEffect(() => {
    const offAccount = onAppEvent("vessel:account-changed", () => {
      setEntitlements(null);
      setLoading(false);
    });
    const offReconnected = onAppEvent("vessel:server-reconnected", () => {
      void refreshEntitlements();
    });
    return () => {
      offAccount();
      offReconnected();
    };
  }, [refreshEntitlements]);

  const value = useMemo<AccountSubscriptionContextValue>(
    () => ({
      entitlements,
      loading,
      refreshEntitlements,
    }),
    [entitlements, loading, refreshEntitlements],
  );

  return (
    <AccountSubscriptionContext.Provider value={value}>
      {children}
    </AccountSubscriptionContext.Provider>
  );
}

export function useAccountSubscription(): AccountSubscriptionContextValue {
  const ctx = useContext(AccountSubscriptionContext);
  if (!ctx) {
    throw new Error("useAccountSubscription must be used within AccountSubscriptionProvider");
  }
  return ctx;
}
