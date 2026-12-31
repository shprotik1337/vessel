import { useCallback, useMemo } from "react";
import { useAccountSubscription, useNavigation, useSession, useToastActions } from "../store";
import { openSettingsTab } from "../pages/customize/customizeNav";

export interface PaywallState {
  enforced: boolean;
  isPaid: boolean;
  planCode: string;
  canCustomProfile: boolean;
  canAnimatedAvatar: boolean;
  canAnimatedBanner: boolean;
  canPremiumThemes: boolean;
  canCustomDiscordRpc: boolean;
  maxProfileLinks: number;
  maxShowcaseItems: number;
  maxFavoriteArtists: number;
  maxSavedPresets: number;
  maxLikedTracks: number;
  maxPlaylists: number;
  maxPlaylistTracks: number;
  maxRoomMembers: number;
  openPaywall: (featureRu?: string, featureEn?: string) => void;
}

export function usePaywall(): PaywallState {
  const { entitlements } = useAccountSubscription();
  const { navigateTo } = useNavigation();
  const { lang } = useSession();
  const { showToast } = useToastActions();

  const enforced = Boolean(entitlements?.features.paywall_enforced);
  const isPaid = Boolean(entitlements?.is_paid);
  const planCode = entitlements?.plan_code ?? "free";

  const openPaywall = useCallback(
    (featureRu?: string, featureEn?: string) => {
      const label = lang === "ru" ? featureRu : featureEn || featureRu;
      showToast(
        label
          ? lang === "ru"
            ? `${label} — доступно с Vessel+`
            : `${label} — available with Vessel+`
          : lang === "ru"
            ? "Эта функция доступна с подпиской Vessel+"
            : "This feature requires Vessel+",
      );
      openSettingsTab(navigateTo, "account_subscription");
    },
    [lang, navigateTo, showToast],
  );

  return useMemo<PaywallState>(
    () => ({
      enforced,
      isPaid,
      planCode,
      canCustomProfile: !enforced || Boolean(entitlements?.features.cosmetics.custom_profile_theme),
      canAnimatedAvatar: !enforced || Boolean(entitlements?.features.cosmetics.animated_avatar),
      canAnimatedBanner: !enforced || Boolean(entitlements?.features.cosmetics.animated_banner),
      canPremiumThemes: !enforced || Boolean(entitlements?.features.premium_themes),
      canCustomDiscordRpc: !enforced || Boolean(entitlements?.features.custom_discord_rpc),
      maxProfileLinks: enforced ? (entitlements?.features.profile_links_limit ?? 0) : 5,
      maxShowcaseItems: enforced ? (entitlements?.features.max_showcase_items ?? 3) : 10,
      maxFavoriteArtists: !enforced || isPaid ? 5 : 2,
      maxSavedPresets: enforced ? (entitlements?.features.max_saved_presets ?? 2) : 50,
      maxLikedTracks: enforced ? (entitlements?.features.max_liked_tracks ?? 5000) : 10000,
      maxPlaylists: enforced ? (entitlements?.features.max_playlists ?? 50) : 100,
      maxPlaylistTracks: enforced ? (entitlements?.features.max_playlist_tracks ?? 5000) : 10000,
      maxRoomMembers: enforced ? (entitlements?.features.max_room_members ?? 2) : 15,
      openPaywall,
    }),
    [enforced, isPaid, planCode, entitlements, openPaywall],
  );
}
