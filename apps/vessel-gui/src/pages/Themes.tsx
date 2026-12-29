import { useRef } from "react";
import { useNavigation, useSession } from "../store";
import { usePaywall } from "../lib/usePaywall";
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
  const { closeSettings } = useNavigation();
  const paywall = usePaywall();
  const {
    savedTheme,
    activeThemeId,
    userPresets,
    setThemeSkin,
    skinTrial,
    startSkinTrial,
    stopSkinTrial,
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
    if (savedTheme.skin === id && skinTrial?.skinId !== id) {
      withThemeTransition(() => setThemeSkin(null));
      return;
    }
    if (!paywall.canPremiumThemes) {
      paywall.openPaywall("Авторские премиум-темы", "Designer premium themes");
      return;
    }
    await loadSkin(id);
    if (skinSwitchTokenRef.current !== token) return;
    withThemeTransition(() => setThemeSkin(id));
  };

  const handleTryOn = async (id: ThemeId, name: string) => {
    if (!isThemeSkinId(id)) return;
    if (skinTrial?.skinId === id) {
      withThemeTransition(() => stopSkinTrial());
      return;
    }
    await startSkinTrial(id, name, 180_000);
    if (embedded) {
      closeSettings();
    }
  };

  return (
    <div className={`${embedded ? "" : "view "}themes-page ${styles.page}`}>
      <header className={styles.header}>
        <div>
          <div className={styles.titleRow}>
            <h1 className={styles.title}>{ru ? "Авторские темы" : "Designer themes"}</h1>
            <span className={styles.betaPill}>
              {paywall.enforced
                ? paywall.canPremiumThemes
                  ? ru ? "Vessel+ · Все темы открыты" : "Vessel+ · All themes unlocked"
                  : ru ? "Vessel+ · Примерка 3 мин бесплатно" : "Vessel+ · Free 3-min try-on"
                : ru ? "Бесплатно в бете · Примерка 3 мин" : "Free in beta · 3-min try-on"}
            </span>
          </div>
          <p className={styles.subtitle}>
            {ru
              ? "Полное преображение Vessel: авторские шрифты, детали интерфейса и атмосфера каждого экрана. Нажмите «Опробовать», чтобы походить по приложению 3 минуты под свою музыку."
              : "Full transformations of Vessel: bespoke typography, chrome details and screen atmosphere. Click Try to explore the app for 3 minutes while your music keeps playing."}
          </p>
        </div>

        {activeSkin && (
          <button
            type="button"
            className={styles.resetBtn}
            onClick={() => {
              skinSwitchTokenRef.current += 1;
              if (skinTrial) {
                withThemeTransition(() => stopSkinTrial());
              } else {
                withThemeTransition(() => setThemeSkin(null));
              }
            }}
          >
            {skinTrial
              ? ru ? `Завершить примерку «${activeSkin.name}»` : `Stop trying ${activeSkin.name}`
              : ru ? `Отключить «${activeSkin.name}»` : `Disable ${activeSkin.name}`}
          </button>
        )}
      </header>

      {PREMIUM_THEMES.length === 0 ? (
        <div className={styles.emptyOssCard}>
          {ru
            ? "Авторские премиум-темы не входят в открытый исходный код (OSS) и доступны в официальных сборках Vessel."
            : "Designer premium themes are not included in open-source builds and are available in official Vessel releases."}
        </div>
      ) : (
        <div className={styles.grid}>
          {PREMIUM_THEMES.map((theme) => (
            <ThemeCard
              key={theme.id}
              theme={theme}
              lang={lang}
              active={theme.id === activeThemeId}
              trialActive={skinTrial?.skinId === theme.id}
              locked={!paywall.canPremiumThemes && theme.id !== activeThemeId}
              followsSystem={false}
              customPalette={customPalette}
              onApply={() => { void togglePremiumTheme(theme.id); }}
              onTryOn={() => { void handleTryOn(theme.id, theme.name); }}
            />
          ))}
        </div>
      )}
    </div>
  );
}
