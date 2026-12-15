import { useApp } from "../store";
import { BUILTIN_THEMES, useCustomization } from "../customization";
import { isThemeSkinId, type ThemeId } from "../themes/ids";
import { THEME_LIBRARY } from "../themes/registry";
import type { PreviewPalette } from "../themes/types";
import { LAST_SETTINGS_TAB_KEY } from "./settings/types";
import { ThemeCard } from "./themes/ThemeCard";
import { useCustomSlot } from "./themes/customSlot";
import { withThemeTransition } from "./themes/themeTransition";
import styles from "./themes/Themes.module.css";

// Пока своих палитр нет, карточка Custom показывает пример, а не копию Dark.
const SAMPLE_PALETTE: PreviewPalette = BUILTIN_THEMES.find((theme) => theme.id === "nord") ?? BUILTIN_THEMES[0];

export function Themes() {
  const { lang, openSettings, showToast } = useApp();
  const {
    savedTheme,
    activeThemeId,
    userPresets,
    setThemeMode,
    setThemeSkin,
  } = useCustomization();
  const ru = lang === "ru";

  const { slotToApply, applySlot } = useCustomSlot();
  const followsSystem = !savedTheme.skin && savedTheme.themeMode === "system";

  const customPalette: PreviewPalette =
    savedTheme.themeMode === "custom" ? savedTheme : userPresets[slotToApply] ?? SAMPLE_PALETTE;

  const applyTheme = (id: ThemeId) => {
    if (id === activeThemeId && !followsSystem) return;
    if (isThemeSkinId(id)) {
      withThemeTransition(() => setThemeSkin(id));
      return;
    }
    if (id !== "custom") {
      withThemeTransition(() => setThemeMode(id));
      return;
    }
    if (savedTheme.themeMode === "custom") {
      withThemeTransition(() => setThemeSkin(null));
    } else if (slotToApply >= 0) {
      applySlot(slotToApply);
    } else {
      // Палитр ещё нет: первую собирают в настройках
      localStorage.setItem(LAST_SETTINGS_TAB_KEY, "appearance");
      openSettings();
      showToast(ru ? "Сначала создайте свою палитру" : "Create your own palette first");
    }
  };

  return (
    <div className={`view themes-page ${styles.page}`}>
      <header className={styles.header}>
        <div>
          <h1 className={styles.title}>{ru ? "Темы" : "Themes"}</h1>
          <p className={styles.subtitle}>
            {ru
              ? "Вид всего приложения: цвета, шрифты и характер экранов."
              : "The look of the whole app: colours, type and the character of each screen."}
          </p>
        </div>
      </header>

      <div className={styles.grid}>
        {THEME_LIBRARY.map((theme) => (
          <ThemeCard
            key={theme.id}
            theme={theme}
            lang={lang}
            active={theme.id === activeThemeId}
            followsSystem={followsSystem}
            customPalette={customPalette}
            onApply={() => applyTheme(theme.id)}
          />
        ))}
      </div>
    </div>
  );
}
