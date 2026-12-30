import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  type ReactNode,
} from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import type { AccountEntitlements } from "../api/types";
import * as api from "../api/commands";
import { subscribeTauriEvent } from "../api/events";
import { onAppEvent } from "../lib/appEvents";
import { queryKeys } from "../lib/queryClient";

export interface AccountSubscriptionContextValue {
  entitlements: AccountEntitlements | null;
  loading: boolean;
  refreshEntitlements: () => Promise<void>;
}

const AccountSubscriptionContext = createContext<AccountSubscriptionContextValue | null>(null);

export const ACCOUNT_ENTITLEMENTS_QUERY_KEY = ["account-entitlements"] as const;
const MAX_JS_TIMEOUT_MS = 2_147_483_647;
const EXPIRY_GRACE_MS = 1_500;

function entitlementsSignature(ent: AccountEntitlements | null): string | null {
  if (!ent) return null;
  return `${ent.user_id}:${ent.plan_code}:${ent.is_paid}:${ent.status}:${ent.features.paywall_enforced}`;
}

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
  const prevSigRef = useRef<string | null>(null);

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
      prevSigRef.current = null;
      queryClient.removeQueries({ queryKey: ACCOUNT_ENTITLEMENTS_QUERY_KEY });
    });
    const offReconnected = onAppEvent("vessel:server-reconnected", () => {
      void refreshEntitlements();
    });
    const offWsUpdated = subscribeTauriEvent("vessel:entitlements-updated", (payload) => {
      if (!enabled || !userId || !payload || payload.user_id !== userId) return;
      queryClient.setQueryData([...ACCOUNT_ENTITLEMENTS_QUERY_KEY, userId], payload);
    });
    const offWsInvalidated = subscribeTauriEvent("vessel:entitlements-invalidated", () => {
      void refreshEntitlements();
    });
    return () => {
      offAccount();
      offReconnected();
      offWsUpdated();
      offWsInvalidated();
    };
  }, [enabled, queryClient, refreshEntitlements, userId]);

  const entitlements = isAuthenticated ? (query.data ?? null) : null;

  // При реальной смене тарифа/статуса/пэйволла вживую обновляем Community и открытый профиль.
  useEffect(() => {
    const sig = entitlementsSignature(entitlements);
    if (!sig) return;
    const prev = prevSigRef.current;
    prevSigRef.current = sig;
    if (prev && prev !== sig && prev.startsWith(`${entitlements?.user_id}:`)) {
      void queryClient.invalidateQueries({ queryKey: queryKeys.communityOverviewAll() });
      window.dispatchEvent(new CustomEvent("vessel:profile-updated"));
    }
  }, [entitlements, queryClient]);

  // Точное обновление в момент истечения срока подписки (1 локальный таймер, 0 лишних запросов до expires_at).
  useEffect(() => {
    if (!enabled || !entitlements?.is_paid || !entitlements.current_period_end_ms) return;
    const targetMs = entitlements.current_period_end_ms + EXPIRY_GRACE_MS;
    let timerId: number | null = null;
    let cancelled = false;

    const schedule = () => {
      if (cancelled) return;
      const remaining = targetMs - Date.now();
      if (remaining <= 0) {
        void refreshEntitlements();
        return;
      }
      const chunk = Math.min(remaining, MAX_JS_TIMEOUT_MS);
      timerId = window.setTimeout(() => {
        timerId = null;
        if (remaining > MAX_JS_TIMEOUT_MS) {
          schedule();
        } else if (!cancelled) {
          void refreshEntitlements();
        }
      }, chunk);
    };

    schedule();
    return () => {
      cancelled = true;
      if (timerId !== null) window.clearTimeout(timerId);
    };
  }, [enabled, entitlements?.is_paid, entitlements?.current_period_end_ms, refreshEntitlements]);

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
