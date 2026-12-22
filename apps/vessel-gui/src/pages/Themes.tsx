import { useRef } from "react";
import { useSession } from "../store";
import { BUILTIN_THEMES, useCustomization } from "../customization";
import { isThemeSkinId, type ThemeId } from "../themes/ids";
import { loadSkin } from "../themes/loader";
import { PREMIUM_THEMES } from "../themes/registry";
import type { PreviewPalette } from "../themes/types";
import { ThemeCard } from "./themes/ThemeCard";
import { useCustomSlot } from "./themes/customSlot";
import { withThemeTransition } from "./themes/themeTransition";
import styles from "./themes/Themes.module.css";

const SAMPLE_PALETTE: PreviewPalette = BUILTIN_THEMES.find((theme) => theme.id === "nord") ?? BUILTIN_THEMES[0];

export function Themes({ embedded = false }: { embedded?: boolean } = {}) {
  const { lang } = useSession();
  const {
    savedTheme,
    activeThemeId,
    userPresets,
    setThemeSkin,
  } = useCustomization();
  const ru = lang === "ru";

  const { slotToApply } = useCustomSlot();
  const activeSkin = PREMIUM_THEMES.find((theme) => theme.id === savedTheme.skin) ?? null;

  const customPalette: PreviewPalette =
    savedTheme.themeMode === "custom" ? savedTheme : userPresets[slotToApply] ?? SAMPLE_PALETTE;

  const skinSwitchTokenRef = useRef(0);

  const togglePremiumTheme = async (id: ThemeId) => {
    if (!isThemeSkinId(id)) return;
    const token = ++skinSwitchTokenRef.current;
    if (savedTheme.skin === id) {
      withThemeTransition(() => setThemeSkin(null));
      return;
    }
    await loadSkin(id);
    if (skinSwitchTokenRef.current !== token) return;
    withThemeTransition(() => setThemeSkin(id));
  };

  return (
    <div className={`${embedded ? "" : "view "}themes-page ${styles.page}`}>
      <header className={styles.header}>
        <div>
          <div className={styles.titleRow}>
            <h1 className={styles.title}>{ru ? "Премиальные темы" : "Premium Themes"}</h1>
            <span className={styles.betaPill}>
              {ru ? "Бесплатно для всех" : "Free for everyone"}
            </span>
          </div>
          <p className={styles.subtitle}>
            {ru
              ? "Полное преображение Vessel: авторские шрифты, детали интерфейса и атмосфера каждого экрана. Ваши цвета и фон сохранятся и вернутся, когда тему отключите."
              : "Full transformations of Vessel: bespoke typography, chrome details and screen atmosphere. Your colors and wallpaper are kept and return when the theme is off."}
          </p>
        </div>

        {activeSkin && (
          <button
            type="button"
            className={styles.resetBtn}
            onClick={() => {
              skinSwitchTokenRef.current += 1;
              withThemeTransition(() => setThemeSkin(null));
            }}
          >
            {ru ? `Отключить «${activeSkin.name}»` : `Disable ${activeSkin.name}`}
          </button>
        )}
      </header>

      <div className={styles.grid}>
        {PREMIUM_THEMES.map((theme) => (
          <ThemeCard
            key={theme.id}
            theme={theme}
            lang={lang}
            active={theme.id === activeThemeId}
            followsSystem={false}
            customPalette={customPalette}
            onApply={() => { void togglePremiumTheme(theme.id); }}
          />
        ))}
      </div>
    </div>
  );
}
