import { useAccountSubscription } from "../store/AccountContext";
import styles from "./AccountPlanBadge.module.css";

function IconDiamond({ size }: { size: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="2.1"
      strokeLinecap="round"
      strokeLinejoin="round"
      className={styles.iconPlus}
      aria-hidden="true"
    >
      <path d="M6 3h12l4 6-10 13L2 9l4-6z" />
      <path d="M2 9h20" />
    </svg>
  );
}

function IconCrown({ size }: { size: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="2.1"
      strokeLinecap="round"
      strokeLinejoin="round"
      className={styles.iconElisey}
      aria-hidden="true"
    >
      <path d="M3 18h18l-1.5-10-4.5 4-3-6-3 6-4.5-4L3 18z" />
      <path d="M4 21h16" />
    </svg>
  );
}

/**
 * Косметический переливающийся бейдж подписки (`Vessel+` / `Елисей Pro`).
 * Для бесплатного тарифа ничего не рендерит.
 */
export function TierBadge({
  badge,
  compact = false,
}: {
  badge?: string | null;
  compact?: boolean;
}) {
  const code = badge?.trim().toLowerCase();
  if (!code || code === "free") return null;

  const isElisey = code === "elisey_pro";
  const label = isElisey ? "Елисей Pro" : "Vessel+";
  const iconSize = compact ? 12 : 13;

  return (
    <span
      className={`${styles.badge} ${compact ? styles.badgeCompact : ""}`}
      title={label}
    >
      {isElisey ? <IconCrown size={iconSize} /> : <IconDiamond size={iconSize} />}
      <span className={isElisey ? styles.textElisey : styles.textPlus}>{label}</span>
    </span>
  );
}

export function AccountPlanBadge(_props: { lang?: "ru" | "en" | string }) {
  const { entitlements } = useAccountSubscription();
  if (!entitlements || !entitlements.is_paid) {
    return null;
  }

  const badge = entitlements.features.cosmetics.badge || entitlements.plan_code;
  return <TierBadge badge={badge} />;
}
