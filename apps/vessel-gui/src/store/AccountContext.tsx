import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  type ReactNode,
} from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import type { AccountEntitlements } from "../api/types";
import * as api from "../api/commands";
import { onAppEvent } from "../lib/appEvents";

export interface AccountSubscriptionContextValue {
  entitlements: AccountEntitlements | null;
  loading: boolean;
  refreshEntitlements: () => Promise<void>;
}

const AccountSubscriptionContext = createContext<AccountSubscriptionContextValue | null>(null);

export const ACCOUNT_ENTITLEMENTS_QUERY_KEY = ["account-entitlements"] as const;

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
  const queryClient = useQueryClient();
  const enabled = isAuthenticated && !serverOffline && Boolean(userId);

  const query = useQuery<AccountEntitlements | null>({
    queryKey: [...ACCOUNT_ENTITLEMENTS_QUERY_KEY, userId ?? "signed-out"],
    queryFn: async () => api.getAccountEntitlements(),
    enabled,
    staleTime: 60_000,
    gcTime: 5 * 60_000,
    retry: 1,
  });

  const refreshEntitlements = useCallback(async () => {
    if (!enabled) return;
    await queryClient.invalidateQueries({
      queryKey: [...ACCOUNT_ENTITLEMENTS_QUERY_KEY, userId ?? "signed-out"],
    });
  }, [enabled, queryClient, userId]);

  useEffect(() => {
    const offAccount = onAppEvent("vessel:account-changed", () => {
      queryClient.removeQueries({ queryKey: ACCOUNT_ENTITLEMENTS_QUERY_KEY });
    });
    const offReconnected = onAppEvent("vessel:server-reconnected", () => {
      void refreshEntitlements();
    });
    return () => {
      offAccount();
      offReconnected();
    };
  }, [queryClient, refreshEntitlements]);

  const entitlements = isAuthenticated ? (query.data ?? null) : null;
  const loading = enabled && query.isFetching;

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
