import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { emitAppEvent } from "../../src/lib/appEvents";
import type { AccountEntitlements } from "../../src/api/types";

const mockGetAccountEntitlements = vi.fn<() => Promise<AccountEntitlements | null>>();

vi.mock("../../src/api/commands", () => ({
  getAccountEntitlements: () => mockGetAccountEntitlements(),
}));

import {
  AccountSubscriptionProvider,
  useAccountSubscription,
} from "../../src/store/AccountContext";

function EntitlementsProbe() {
  const { entitlements, loading } = useAccountSubscription();
  return (
    <div>
      <span data-testid="loading">{String(loading)}</span>
      <span data-testid="tier">{entitlements?.plan_code ?? "none"}</span>
    </div>
  );
}

function makeEntitlements(planCode: string): AccountEntitlements {
  const isPro = planCode === "pro";
  return {
    user_id: "user-1",
    role: "user",
    plan_code: planCode,
    plan_name: isPro ? "Vessel Pro" : "Free",
    status: "active",
    is_paid: isPro,
    provider: isPro ? "stripe" : null,
    current_period_end_ms: null,
    features: {
      paywall_enforced: false,
      max_room_members: isPro ? 15 : 2,
      max_saved_presets: isPro ? 50 : 2,
      max_liked_tracks: isPro ? 10000 : 5000,
      max_playlists: isPro ? 100 : 50,
      max_playlist_tracks: isPro ? 10000 : 5000,
      max_usernames: isPro ? 3 : 1,
      profile_links_limit: isPro ? 3 : 0,
      max_showcase_items: isPro ? 10 : 3,
      custom_discord_rpc: isPro,
      premium_themes: isPro,
      cosmetics: {
        badge: isPro ? "pro" : null,
        badge_glow: isPro,
        nick_glow: isPro,
        custom_profile_theme: isPro,
        animated_avatar: isPro,
        animated_banner: isPro,
        custom_status_emoji: isPro,
        smokedope_track_review: false,
        fun_perks: false,
        extra: undefined,
      },
    },
  };
}

describe("AccountSubscriptionProvider (React Query integration)", () => {
  it("fetches entitlements, clears on vessel:account-changed, and refetches on vessel:server-reconnected", async () => {
    mockGetAccountEntitlements
      .mockResolvedValueOnce(makeEntitlements("pro"))
      .mockResolvedValueOnce(makeEntitlements("free"));

    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });

    render(
      <QueryClientProvider client={queryClient}>
        <AccountSubscriptionProvider isAuthenticated={true} serverOffline={false} userId="user-1">
          <EntitlementsProbe />
        </AccountSubscriptionProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByTestId("tier")).toHaveTextContent("pro");
    });
    expect(mockGetAccountEntitlements).toHaveBeenCalledTimes(1);

    // Server reconnect triggers invalidation & fresh fetch
    act(() => {
      emitAppEvent("vessel:server-reconnected");
    });

    await waitFor(() => {
      expect(screen.getByTestId("tier")).toHaveTextContent("free");
    });
    expect(mockGetAccountEntitlements).toHaveBeenCalledTimes(2);

    // Account change removes cached entitlements query immediately
    act(() => {
      emitAppEvent("vessel:account-changed", { reason: "logout" });
    });

    await waitFor(() => {
      expect(queryClient.getQueryData(["account-entitlements", "user-1"])).toBeUndefined();
    });
  });

  it("stays idle and returns null when signed out or offline", async () => {
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });

    render(
      <QueryClientProvider client={queryClient}>
        <AccountSubscriptionProvider isAuthenticated={false} serverOffline={false} userId={null}>
          <EntitlementsProbe />
        </AccountSubscriptionProvider>
      </QueryClientProvider>,
    );

    expect(screen.getByTestId("tier")).toHaveTextContent("none");
    expect(mockGetAccountEntitlements).not.toHaveBeenCalled();
  });
});
