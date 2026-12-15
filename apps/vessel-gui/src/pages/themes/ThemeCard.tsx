import type { Lang } from "../../i18n";
import type { PreviewPalette, ThemeDefinition } from "../../themes/types";
import styles from "./Themes.module.css";

interface ThemeCardProps {
  theme: ThemeDefinition;
  lang: Lang;
  active: boolean;
  followsSystem: boolean;
  customPalette: PreviewPalette;
  onApply: () => void;
}

export function ThemeCard({
  theme,
  lang,
  active,
  followsSystem,
  customPalette,
  onApply,
}: ThemeCardProps) {
  const { Preview } = theme;
  const status = active
    ? followsSystem
      ? lang === "ru" ? "Активна, как в Windows" : "Active, follows Windows"
      : lang === "ru" ? "Активна" : "Active"
    : lang === "ru" ? "Применить" : "Apply";

  return (
    <button
      type="button"
      className={`${styles.card} ${active ? styles.cardActive : ""} theme-card`}
      aria-pressed={active}
      onClick={onApply}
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
        <span className={styles.cardStatus}>
          {active && (
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="3" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
              <polyline points="5 12.5 10 17.5 19 7" />
            </svg>
          )}
          {status}
        </span>
      </span>
    </button>
  );
}
