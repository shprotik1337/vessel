import type { ThemeColors } from "../../../../customization";
import { IconBackground, IconDisc } from "../../../../components/Icons";
import { resolveArtworkUrl } from "../../../../lib/utils";
import styles from "../CustomSection.module.css";

function IconPlus() {
  return (
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.1" strokeLinecap="round">
      <line x1="12" y1="5" x2="12" y2="19" />
      <line x1="5" y1="12" x2="19" y2="12" />
    </svg>
  );
}

function IconCloseX() {
  return (
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.1" strokeLinecap="round">
      <line x1="6" y1="6" x2="18" y2="18" />
      <line x1="18" y1="6" x2="6" y2="18" />
    </svg>
  );
}

export function fileBaseName(pathOrUrl: string | null | undefined, fallback: string): string {
  if (!pathOrUrl) return fallback;
  try {
    const u = new URL(pathOrUrl);
    const f = u.searchParams.get("file");
    if (f) {
      const parts = f.split(/[/\\]/);
      return parts[parts.length - 1] || fallback;
    }
  } catch {}
  const parts = pathOrUrl.split(/[/\\]/);
  return parts[parts.length - 1] || fallback;
}

interface CustomActiveSlotsCardProps {
  ru: boolean;
  savedTheme: ThemeColors;
  onPickSlot: (slot: "wallpaper" | "artwork" | "cursor" | "thumb") => void;
  onUpdateTheme: (patch: Partial<ThemeColors>) => void;
  onClearWallpaper: () => void;
  onClearArtwork: () => void;
  onClearCursor: () => void;
  onClearThumb: () => void;
}

export function CustomActiveSlotsCard({
  ru,
  savedTheme,
  onPickSlot,
  onUpdateTheme,
  onClearWallpaper,
  onClearArtwork,
  onClearCursor,
  onClearThumb,
}: CustomActiveSlotsCardProps) {
  const wallpaperUrl = resolveArtworkUrl(savedTheme.wallpaperData);
  const customArtUrl = resolveArtworkUrl(savedTheme.customTrackArt);
  const cursorPreviewUrl = resolveArtworkUrl(savedTheme.customCursorSourceUrl) || savedTheme.customCursor || undefined;
  const thumbPreviewUrl = resolveArtworkUrl(savedTheme.customThumb);
  const artMode = savedTheme.customTrackArtMode === "missing_only" ? "missing_only" : "always";

  return (
    <div className={styles.slotsCard}>
      {/* Фон + Размытие / Затемнение */}
      <div className={styles.slotRow}>
        <div
          className={styles.slotThumb}
          onClick={() => onPickSlot("wallpaper")}
          title={ru ? "Выбрать фон" : "Choose wallpaper"}
        >
          {wallpaperUrl ? <img src={wallpaperUrl} alt="" /> : <IconBackground size={20} />}
        </div>
        <div className={styles.slotBody}>
          {wallpaperUrl ? (
            <div className={styles.inlineSliders}>
              <div className={styles.inlineSlider}>
                <div className={styles.inlineSliderFill} style={{ width: `${(savedTheme.wallpaperBlur / 40) * 100}%` }} />
                <span className={styles.inlineSliderLabel}>{ru ? "Размытие" : "Blur"}</span>
                <span className={styles.inlineSliderVal}>{savedTheme.wallpaperBlur}px</span>
                <input
                  type="range"
                  min={0}
                  max={40}
                  value={savedTheme.wallpaperBlur}
                  className={styles.inlineRange}
                  onChange={(e) => onUpdateTheme({ wallpaperBlur: Number(e.target.value) })}
                />
              </div>
              <div className={styles.inlineSlider}>
                <div className={styles.inlineSliderFill} style={{ width: `${(savedTheme.wallpaperDim / 90) * 100}%` }} />
                <span className={styles.inlineSliderLabel}>{ru ? "Затемнение" : "Dim"}</span>
                <span className={styles.inlineSliderVal}>{savedTheme.wallpaperDim}%</span>
                <input
                  type="range"
                  min={0}
                  max={90}
                  value={savedTheme.wallpaperDim}
                  className={styles.inlineRange}
                  onChange={(e) => onUpdateTheme({ wallpaperDim: Number(e.target.value) })}
                />
              </div>
            </div>
          ) : (
            <>
              <div className={styles.slotTitle}>{ru ? "Фон приложения" : "App Wallpaper"}</div>
              <div className={styles.slotSub}>
                {ru ? "Картинка или GIF на задний план" : "Image or GIF background"}
              </div>
            </>
          )}
        </div>
        <button
          type="button"
          className={styles.slotActionBtn}
          onClick={() => (wallpaperUrl ? onClearWallpaper() : onPickSlot("wallpaper"))}
          title={wallpaperUrl ? (ru ? "Убрать фон" : "Clear wallpaper") : (ru ? "Выбрать файл" : "Choose file")}
        >
          {wallpaperUrl ? <IconCloseX /> : <IconPlus />}
        </button>
      </div>

      {/* Обложка трека + Режим */}
      <div className={styles.slotRow} style={{ alignItems: customArtUrl ? "flex-start" : "center" }}>
        <div
          className={styles.slotThumb}
          onClick={() => onPickSlot("artwork")}
          title={ru ? "Выбрать обложку" : "Choose artwork"}
        >
          {customArtUrl ? <img src={customArtUrl} alt="" /> : <IconDisc size={20} />}
        </div>
        <div className={styles.slotBody}>
          <div className={styles.slotTitle}>{ru ? "Обложка" : "Track Artwork"}</div>
          <div className={styles.slotSub}>
            {customArtUrl
              ? fileBaseName(savedTheme.customTrackArt, ru ? "Пользовательская обложка" : "Custom artwork")
              : (ru ? "Заменить обложку трека в плеере" : "Replace track artwork in player")}
          </div>
          {customArtUrl && (
            <div className={styles.modeBlock}>
              <div className={styles.slotSub}>
                {ru ? "Ставить на все треки или только без обложки" : "Apply to all tracks or missing artwork only"}
              </div>
              <div className={styles.modePills}>
                <button
                  type="button"
                  className={`${styles.modePill} ${artMode === "always" ? styles.modePillActive : ""}`}
                  onClick={() => onUpdateTheme({ customTrackArtMode: "always" })}
                >
                  {ru ? "Всегда" : "Always"}
                </button>
                <button
                  type="button"
                  className={`${styles.modePill} ${artMode === "missing_only" ? styles.modePillActive : ""}`}
                  onClick={() => onUpdateTheme({ customTrackArtMode: "missing_only" })}
                >
                  {ru ? "Если нет обложки" : "If missing"}
                </button>
              </div>
            </div>
          )}
        </div>
        <button
          type="button"
          className={styles.slotActionBtn}
          onClick={() => (customArtUrl ? onClearArtwork() : onPickSlot("artwork"))}
          title={customArtUrl ? (ru ? "Убрать обложку" : "Clear artwork") : (ru ? "Выбрать файл" : "Choose file")}
        >
          {customArtUrl ? <IconCloseX /> : <IconPlus />}
        </button>
      </div>

      {/* Курсор */}
      <div className={styles.slotRow}>
        <div
          className={`${styles.slotThumb} ${styles.slotThumbContain}`}
          onClick={() => onPickSlot("cursor")}
          title={ru ? "Выбрать курсор" : "Choose cursor"}
        >
          {cursorPreviewUrl ? (
            <img src={cursorPreviewUrl} alt="" />
          ) : (
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
              <path d="M5 3l14 9-7 1.5L9 20 5 3z" />
            </svg>
          )}
        </div>
        <div className={styles.slotBody}>
          <div className={styles.slotTitle}>{ru ? "Курсор" : "Cursor"}</div>
          <div className={styles.slotSub}>
            {savedTheme.customCursor
              ? fileBaseName(savedTheme.customCursorSourceUrl, ru ? "Кастомный курсор активен" : "Custom cursor active")
              : (ru ? "Вместо указателя мыши" : "Replaces mouse pointer")}
          </div>
        </div>
        <button
          type="button"
          className={styles.slotActionBtn}
          onClick={() => (savedTheme.customCursor ? onClearCursor() : onPickSlot("cursor"))}
          title={savedTheme.customCursor ? (ru ? "Сбросить курсор" : "Reset cursor") : (ru ? "Выбрать файл" : "Choose file")}
        >
          {savedTheme.customCursor ? <IconCloseX /> : <IconPlus />}
        </button>
      </div>

      {/* Ползунок */}
      <div className={styles.slotRow}>
        <div
          className={`${styles.slotThumb} ${styles.slotThumbContain}`}
          onClick={() => onPickSlot("thumb")}
          title={ru ? "Выбрать ползунок" : "Choose slider thumb"}
        >
          {thumbPreviewUrl ? (
            <img src={thumbPreviewUrl} alt="" />
          ) : (
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
              <line x1="4" y1="8" x2="20" y2="8" />
              <circle cx="14" cy="8" r="2.5" />
              <line x1="4" y1="16" x2="20" y2="16" />
              <circle cx="9" cy="16" r="2.5" />
            </svg>
          )}
        </div>
        <div className={styles.slotBody}>
          <div className={styles.slotTitle}>{ru ? "Ползунок" : "Slider Thumb"}</div>
          <div className={styles.slotSub}>
            {thumbPreviewUrl
              ? fileBaseName(savedTheme.customThumb, ru ? "Кастомный ползунок активен" : "Custom slider active")
              : (ru ? "На бегунке ползунков" : "Shown on progress and volume sliders")}
          </div>
        </div>
        <button
          type="button"
          className={styles.slotActionBtn}
          onClick={() => (thumbPreviewUrl ? onClearThumb() : onPickSlot("thumb"))}
          title={thumbPreviewUrl ? (ru ? "Сбросить ползунок" : "Reset slider thumb") : (ru ? "Выбрать файл" : "Choose file")}
        >
          {thumbPreviewUrl ? <IconCloseX /> : <IconPlus />}
        </button>
      </div>
    </div>
  );
}
