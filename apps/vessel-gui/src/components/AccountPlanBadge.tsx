import { useAccountSubscription } from "../store/AccountContext";
import styles from "./AccountPlanBadge.module.css";

export function AccountPlanBadge({ lang }: { lang: "ru" | "en" | string }) {
  const { entitlements } = useAccountSubscription();
  if (!entitlements) {
    return null;
  }

  const isPaid = entitlements.is_paid;
  const label = isPaid
    ? entitlements.plan_name || "Vessel Pro"
    : lang === "ru"
      ? "Базовый план"
      : entitlements.plan_name || "Free";

  return (
    <span
      className={isPaid ? `${styles.planPill} ${styles.planPillPaid}` : styles.planPill}
      title={entitlements.plan_code}
    >
      <span className={isPaid ? `${styles.planDot} ${styles.planDotPaid}` : styles.planDot} />
      <span>{label}</span>
    </span>
  );
}
