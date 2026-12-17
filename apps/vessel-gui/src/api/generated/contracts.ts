// Canonical client <-> core/server contracts.
// Synchronized with g:\vessel\src\model.rs & g:\vessel\src\protocol.rs.
// Checked in CI via apps/vessel-gui/tools/check-contracts.mjs.

export type ProviderKind =
  | "soundcloud"
  | "yandex_music"
  | "deezer"
  | "spotify"
  | "youtube_music"
  | "you_tube_music"
  | "vk_music"
  | "local";

export type PlaybackStatus = "playing" | "paused" | "buffering" | "stopped" | "error";

export type UserRole = "user" | "moderator" | "admin";

export type SubscriptionStatus =
  | "active"
  | "trialing"
  | "past_due"
  | "canceled"
  | "expired"
  | "revoked";

export interface CosmeticEntitlements {
  badge?: string | null;
  custom_profile_theme: boolean;
  animated_avatar: boolean;
  animated_banner: boolean;
  custom_status_emoji: boolean;
  extra?: Record<string, unknown>;
}

export interface PlanFeatures {
  max_room_members: number;
  cosmetics: CosmeticEntitlements;
}

export interface PlanInfo {
  code: string;
  name: string;
  active: boolean;
  sort_order: number;
  features: PlanFeatures;
}

export interface PlansListResponse {
  plans: PlanInfo[];
}

export interface AccountEntitlements {
  user_id: string;
  role: UserRole;
  plan_code: string;
  plan_name: string;
  status: SubscriptionStatus;
  is_paid: boolean;
  provider?: string | null;
  current_period_end_ms?: number | null;
  features: PlanFeatures;
}
