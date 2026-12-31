import { useNavigation, useSession } from "../../../store";
import { useAccountSubscription } from "../../../store/AccountContext";
import { openSettingsTab } from "../../customize/customizeNav";
import { TierListEditor } from "./TierListEditor";
import { contrastColorForHex } from "./types";
import styles from "./TierList.module.css";

const PREVIEW_ROWS = [
  { label: "S", color: "#ff7f7f", count: 4 },
  { label: "A", color: "#ffbf7f", count: 5 },
  { label: "B", color: "#ffdf7f", count: 3 },
  { label: "C", color: "#ffff7f", count: 2 },
  { label: "D", color: "#bfff7f", count: 1 },
];

export function TierListView() {
  const { lang, accountState, openAuthModal } = useSession();
  const { navigateTo } = useNavigation();
  const { entitlements, loading } = useAccountSubscription();
  const ru = lang === "ru";

  const isAuth = accountState?.kind === "authenticated";
  const hasEliseyPro = Boolean(
    entitlements?.is_paid && entitlements.plan_code === "elisey_pro",
  );

  if (hasEliseyPro) {
    return <TierListEditor />;
  }

  if (isAuth && loading && !entitlements) {
    return null;
  }

  return (
    <div className={styles.lockedWrap}>
      <span className={styles.crownBadge}>
        <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.1" strokeLinecap="round" strokeLinejoin="round">
          <path d="M3 18h18l-1.5-10-4.5 4-3-6-3 6-4.5-4L3 18z" />
          <path d="M4 21h16" />
        </svg>
        Елисей Pro · Beta
      </span>

      <h2 className={styles.lockedTitle}>
        {ru ? "Музыкальный Тир-лист" : "Musical Tier List"}
      </h2>

      <p className={styles.lockedDesc}>
        {ru
          ? "Собирай тир-листы треков, альбомов и артистов прямо из поиска или своих плейлистов, включай треки в один клик и сохраняй готовый PNG. Доступно только с подпиской Елисей Pro."
          : "Build tier lists of tracks, albums and artists right from search or your playlists, play tracks in one click and export crisp PNGs. Exclusive to Елисей Pro."}
      </p>

      <div className={styles.lockedPreview} aria-hidden="true">
        {PREVIEW_ROWS.map((row) => (
          <div key={row.label} className={styles.lockedRow}>
            <div
              className={styles.lockedRowBadge}
              style={{
                backgroundColor: row.color,
                color: contrastColorForHex(row.color),
              }}
            >
              {row.label}
            </div>
            <div className={styles.lockedRowCells}>
              {Array.from({ length: row.count }).map((_, i) => (
                <div key={i} className={styles.lockedCellStub} />
              ))}
            </div>
          </div>
        ))}
      </div>

      {isAuth ? (
        <button
          type="button"
          className={styles.lockedCta}
          onClick={() => {
            try {
              sessionStorage.setItem("vessel:preferred_sub_tier", "elisey_pro");
            } catch {
              // ignore storage failures
            }
            openSettingsTab(navigateTo, "account_subscription");
          }}
        >
          {ru ? "Открыть с Елисей Pro" : "Unlock with Елисей Pro"}
        </button>
      ) : (
        <button type="button" className={styles.lockedCta} onClick={openAuthModal}>
          {ru ? "Войти в аккаунт Vessel" : "Sign in to Vessel"}
        </button>
      )}
    </div>
  );
}
