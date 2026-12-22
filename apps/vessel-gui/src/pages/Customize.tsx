import type { ReactNode } from "react";
import { useNavigation, useSession } from "../store";
import { Themes } from "./Themes";
import { BaseThemePicker } from "./customize/BaseThemePicker";
import { LookTab } from "./customize/LookTab";
import { useUiScaleFont } from "./customize/useUiScaleFont";
import type { CustomizeTab } from "./customize/customizeNav";
import { PlayerSection } from "./settings/sections/PlayerSection";
import { TabsSection } from "./settings/sections/TabsSection";
import { CustomSection } from "./settings/sections/CustomSection";
import styles from "./customize/Customize.module.css";

export const CUSTOMIZE_META: Record<CustomizeTab, { ru: string; en: string; descRu: string; descEn: string; icon: ReactNode }> = {
  themes: {
    ru: "Темы",
    en: "Themes",
    descRu: "Базовый режим и премиальные темы",
    descEn: "Base mode and premium themes",
    icon: (
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
        <path d="M12 3l1.9 5.2L19 10l-5.1 1.8L12 17l-1.9-5.2L5 10l5.1-1.8L12 3z" />
      </svg>
    ),
  },
  look: {
    ru: "Внешний вид",
    en: "Appearance",
    descRu: "Палитра, стекло, масштаб и шрифт",
    descEn: "Palette, glass, scale and font",
    icon: (
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
        <path d="M12 2.8a9.2 9.2 0 1 0 0 18.4c1.3 0 2-.9 2-1.9 0-.6-.3-1-.6-1.4-.3-.4-.6-.8-.6-1.4 0-1 .8-1.7 1.8-1.7h2.2a4.4 4.4 0 0 0 4.4-4.4c0-4.2-4.1-7.6-9.2-7.6z" />
      </svg>
    ),
  },
  layout: {
    ru: "Раскладка",
    en: "Layout",
    descRu: "Где и как стоят плеер и навигация",
    descEn: "Where the player and navigation sit",
    icon: (
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
        <rect x="3" y="3" width="18" height="18" rx="3" />
        <line x1="9" y1="3" x2="9" y2="21" />
        <line x1="9" y1="16" x2="21" y2="16" />
      </svg>
    ),
  },
  media: {
    ru: "Медиа и пресеты",
    en: "Media & presets",
    descRu: "Фон, обложка, курсор, ползунок и пресеты",
    descEn: "Wallpaper, artwork, cursor, slider and presets",
    icon: (
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
        <rect x="3" y="3" width="18" height="18" rx="4" />
        <circle cx="9" cy="9" r="1.5" fill="currentColor" stroke="none" />
        <path d="M21 15l-4.5-4.5a1.5 1.5 0 0 0-2.1 0L6 19" />
      </svg>
    ),
  },
};

/**
 * Один раздел группы «Оформление» в настройках: темы, внешний вид, раскладка, медиа и пресеты.
 * onLeave закрывает настройки перед переходом в Мастерскую.
 */
export function CustomizeSection({ section, onLeave }: { section: CustomizeTab; onLeave?: () => void }) {
  const { lang } = useSession();
  const { navigateTo } = useNavigation();
  const ru = lang === "ru";
  const meta = CUSTOMIZE_META[section];
  const { scale, font, setScale, setFont } = useUiScaleFont();
  const showWorkshopLink = section === "themes" || section === "media";

  return (
    <div className={`customize-page ${styles.page}`}>
      <header className={`${styles.header} ${styles.headerEmbedded}`}>
        <div>
          <h1 className="sett-page-title">{ru ? meta.ru : meta.en}</h1>
          <p className="sett-page-sub">{ru ? meta.descRu : meta.descEn}.</p>
        </div>
        {showWorkshopLink && (
          <button
            type="button"
            className={styles.workshopLink}
            onClick={() => {
              onLeave?.();
              navigateTo("workshop");
            }}
          >
            <span>{ru ? "Больше в Мастерской" : "More in Workshop"}</span>
            <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round">
              <line x1="5" y1="12" x2="19" y2="12" />
              <polyline points="13 6 19 12 13 18" />
            </svg>
          </button>
        )}
      </header>

      <div className={`${styles.body} ${section === "themes" ? styles.bodyWide : ""}`}>
        {section === "themes" && (
          <>
            <BaseThemePicker />
            <div className={styles.premiumWrap}>
              <Themes embedded />
            </div>
          </>
        )}

        {section === "look" && (
          <LookTab scale={scale} onScale={setScale} selectedFont={font} onFontSelect={setFont} />
        )}

        {section === "layout" && (
          <>
            <div className="sett-section-label">{ru ? "Плеер" : "Player"}</div>
            <PlayerSection />
            <div className="sett-section-label">{ru ? "Панель навигации" : "Navigation bar"}</div>
            <TabsSection />
          </>
        )}

        {section === "media" && (
          <CustomSection scale={scale} selectedFont={font} onScale={setScale} onFontSelect={setFont} />
        )}
      </div>
    </div>
  );
}
