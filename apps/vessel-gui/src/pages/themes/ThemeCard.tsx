import type { Lang } from "../../i18n";
import type { PreviewPalette, ThemeDefinition } from "../../themes/types";
import { PaywallDiamond } from "../../components/PaywallLock";
import styles from "./Themes.module.css";

interface ThemeCardProps {
  theme: ThemeDefinition;
  lang: Lang;
  active: boolean;
  followsSystem: boolean;
  customPalette: PreviewPalette;
  onApply: () => void;
  onTryOn?: () => void;
  trialActive?: boolean;
  locked?: boolean;
}

export function ThemeCard({
  theme,
  lang,
  active,
  followsSystem,
  customPalette,
  onApply,
  onTryOn,
  trialActive = false,
  locked = false,
}: ThemeCardProps) {
  const { Preview } = theme;
  const status = active && !trialActive
    ? followsSystem
      ? lang === "ru" ? "Активна, как в Windows" : "Active, follows Windows"
      : lang === "ru" ? "Активна" : "Active"
    : locked
      ? "Vessel+"
      : lang === "ru" ? "Применить" : "Apply";

  return (
    <div
      role="button"
      tabIndex={0}
      className={`${styles.card} ${active ? styles.cardActive : ""} theme-card`}
      aria-pressed={active}
      onClick={onApply}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          onApply();
        }
      }}
      data-theme-id={theme.id}
    >
      <span className={styles.preview}>
        <Preview lang={lang} customPalette={customPalette} />
      </span>
      <span className={styles.cardBody}>
        <span className={styles.cardText}>
          <span className={styles.cardName}>{theme.name}</span>
          <span className={styles.cardDesc}>{theme.description[lang]}</span>
        </span>
        <span className={styles.cardActions}>
          {onTryOn && (!active || trialActive) && (
            <button
              type="button"
              className={`${styles.tryBtn} ${trialActive ? styles.tryBtnActive : ""}`}
              onClick={(e) => {
                e.stopPropagation();
                onTryOn();
              }}
            >
              {trialActive
                ? lang === "ru" ? "Завершить примерку" : "Stop try-on"
                : lang === "ru" ? "Опробовать · 3 мин" : "Try · 3 min"}
            </button>
          )}
          <button
            type="button"
            className={`${styles.cardStatus} ${locked ? styles.cardStatusLocked : ""}`}
            onClick={(e) => {
              e.stopPropagation();
              onApply();
            }}
          >
            {active && !trialActive && (
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="3" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                <polyline points="5 12.5 10 17.5 19 7" />
              </svg>
            )}
            {locked && (!active || trialActive) && (
              <PaywallDiamond size={13} className={styles.lockDiamond} />
            )}
            {status}
          </button>
        </span>
      </span>
    </div>
  );
}
