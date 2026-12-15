import type { CSSProperties } from "react";
import { DARK_THEME_PRESET, LIGHT_THEME_PRESET } from "../../customization/builtinThemes";
import { sanitizeHexColor } from "../../customization/colorUtils";
import { resolveArtworkUrl, safeCssUrl } from "../../lib/utils";
import type { PreviewPalette, ThemePreviewProps } from "../types";
import styles from "./PalettePreviews.module.css";

/** Уменьшенное окно Vessel: рельс, «Моя волна», карточки и плеер в цветах палитры. */
function PaletteWindow({ palette }: { palette: PreviewPalette }) {
  const wallpaperUrl = resolveArtworkUrl(palette.wallpaperData);
  const style = {
    "--pv-accent": sanitizeHexColor(palette.accentColor, "#ffffff"),
    "--pv-bg": sanitizeHexColor(palette.appBgColor, "#000000"),
    "--pv-side": sanitizeHexColor(palette.sidebarBgColor, "#000000"),
    "--pv-player": sanitizeHexColor(palette.playerBgColor, "#000000"),
    "--pv-card": sanitizeHexColor(palette.cardBgColor, "#000000"),
    "--pv-text": sanitizeHexColor(palette.textColor, "#ffffff"),
    ...(wallpaperUrl ? { backgroundImage: safeCssUrl(wallpaperUrl) } : {}),
  } as CSSProperties;

  return (
    <div className={styles.window} style={style} aria-hidden="true">
      <div className={styles.rail}>
        <span className={styles.railActive} />
        <span />
        <span />
        <span />
      </div>
      <div className={styles.page}>
        <div className={styles.hero}>
          <div className={styles.heroText}>
            <span className={styles.title} />
            <span className={styles.line} />
            <span className={styles.button} />
          </div>
          <div className={styles.arc}>
            <span />
            <span />
            <span />
          </div>
        </div>
        <div className={styles.cards}>
          {[0, 1, 2, 3, 4].map((i) => (
            <span key={i} className={styles.card} />
          ))}
        </div>
      </div>
      <div className={styles.player}>
        <span className={styles.playerArt} />
        <span className={styles.playerPlay} />
        <span className={styles.playerBar} />
      </div>
    </div>
  );
}

export function DarkPreview() {
  return <PaletteWindow palette={DARK_THEME_PRESET} />;
}

export function LightPreview() {
  return <PaletteWindow palette={LIGHT_THEME_PRESET} />;
}

export function CustomPreview({ customPalette }: ThemePreviewProps) {
  return <PaletteWindow palette={customPalette} />;
}
