import { useEffect, useRef } from "react";
import { useAccountSubscription } from "../store";
import { useCustomization } from "../customization";
import { isThemeSkinId } from "../themes/ids";
import { loadSkin } from "../themes/loader";
import * as api from "../api/commands";
import type { DiscordRpcSettings } from "../api/types";

const FROZEN_SKIN_KEY = "vessel:frozen-premium-skin";
const FROZEN_RPC_KEY = "vessel:frozen-discord-rpc";

const DEFAULT_RPC_SETTINGS: DiscordRpcSettings = {
  status_format: "app",
  show_time: true,
  show_artwork: true,
  custom_artwork_url: "",
  show_small_icon: true,
  show_paused: true,
  show_room: true,
  show_download_button: true,
};

function isDefaultRpc(s: DiscordRpcSettings): boolean {
  return (
    s.status_format === DEFAULT_RPC_SETTINGS.status_format &&
    s.show_time === DEFAULT_RPC_SETTINGS.show_time &&
    s.show_artwork === DEFAULT_RPC_SETTINGS.show_artwork &&
    !s.custom_artwork_url.trim() &&
    s.show_small_icon === DEFAULT_RPC_SETTINGS.show_small_icon &&
    s.show_paused === DEFAULT_RPC_SETTINGS.show_paused &&
    s.show_room === DEFAULT_RPC_SETTINGS.show_room &&
    s.show_download_button === DEFAULT_RPC_SETTINGS.show_download_button
  );
}

/**
 * Автоматически откатывает платные клиентские настройки (премиум-тему и кастомный Discord RPC)
 * к базовым при окончании подписки и замораживает их локально, чтобы при продлении вернуть обратно.
 */
export function EntitlementGuard() {
  const { entitlements } = useAccountSubscription();
  const { savedTheme, skinTrial, setThemeSkin } = useCustomization();
  const rpcSyncedRef = useRef<string | null>(null);

  const enforced = Boolean(entitlements?.features.paywall_enforced);
  const canPremiumThemes = !enforced || Boolean(entitlements?.features.premium_themes);
  const canCustomDiscordRpc = !enforced || Boolean(entitlements?.features.custom_discord_rpc);

  // 1) Премиум-темы: откат и заморозка при отсутствии прав, авто-восстановление при продлении
  useEffect(() => {
    if (!entitlements) return;
    if (!canPremiumThemes) {
      if (savedTheme.skin && !skinTrial) {
        try {
          localStorage.setItem(FROZEN_SKIN_KEY, savedTheme.skin);
        } catch {}
        setThemeSkin(null);
      }
      return;
    }
    if (canPremiumThemes && !savedTheme.skin && !skinTrial) {
      try {
        const frozen = localStorage.getItem(FROZEN_SKIN_KEY);
        if (frozen && isThemeSkinId(frozen)) {
          localStorage.removeItem(FROZEN_SKIN_KEY);
          void loadSkin(frozen).then(() => setThemeSkin(frozen)).catch(() => {});
        }
      } catch {}
    }
  }, [entitlements, canPremiumThemes, savedTheme.skin, skinTrial, setThemeSkin]);

  // 2) Кастомный Discord RPC: откат на стандарт и заморозка при отсутствии прав
  useEffect(() => {
    if (!entitlements) return;
    const stateKey = `${entitlements.user_id}:${enforced}:${canCustomDiscordRpc}`;
    if (rpcSyncedRef.current === stateKey) return;
    rpcSyncedRef.current = stateKey;

    if (!canCustomDiscordRpc) {
      void api
        .getDiscordRpcSettings()
        .then((current) => {
          if (!isDefaultRpc(current)) {
            try {
              localStorage.setItem(FROZEN_RPC_KEY, JSON.stringify(current));
            } catch {}
            return api.setDiscordRpcSettings(DEFAULT_RPC_SETTINGS).then(() => {
              window.dispatchEvent(new CustomEvent("vessel:discord-rpc-settings-updated"));
            });
          }
        })
        .catch(() => {});
    } else {
      try {
        const raw = localStorage.getItem(FROZEN_RPC_KEY);
        if (raw) {
          const parsed = JSON.parse(raw) as Partial<DiscordRpcSettings>;
          localStorage.removeItem(FROZEN_RPC_KEY);
          void api
            .setDiscordRpcSettings({ ...DEFAULT_RPC_SETTINGS, ...parsed })
            .then(() => {
              window.dispatchEvent(new CustomEvent("vessel:discord-rpc-settings-updated"));
            })
            .catch(() => {});
        }
      } catch {}
    }
  }, [entitlements, enforced, canCustomDiscordRpc]);

  return null;
}
