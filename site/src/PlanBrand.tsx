import type { PaidTierId } from "./pricing";

export function IconDiamond({ size = 14 }: { size?: number }) {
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
      className="tier-icon-plus"
      aria-hidden="true"
    >
      <path d="M6 3h12l4 6-10 13L2 9l4-6z" />
      <path d="M2 9h20" />
    </svg>
  );
}

export function IconCrown({ size = 14 }: { size?: number }) {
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
      className="tier-icon-pro"
      aria-hidden="true"
    >
      <path d="M3 18h18l-1.5-10-4.5 4-3-6-3 6-4.5-4L3 18z" />
      <path d="M4 21h16" />
    </svg>
  );
}

/** Переливающееся название тарифа Vessel+ или Елисей Pro — 1 в 1 с ПК-клиентом. */
export function TierWordmark({
  tier,
  withIcon = false,
  iconSize = 15,
}: {
  tier: PaidTierId;
  withIcon?: boolean;
  iconSize?: number;
}) {
  const isPro = tier === "elisey_pro";
  const label = isPro ? "Елисей Pro" : "Vessel+";
  return (
    <span className="tier-wordmark">
      {withIcon && (isPro ? <IconCrown size={iconSize} /> : <IconDiamond size={iconSize} />)}
      <span className={isPro ? "shimmer-pro" : "shimmer-plus"}>{label}</span>
    </span>
  );
}
