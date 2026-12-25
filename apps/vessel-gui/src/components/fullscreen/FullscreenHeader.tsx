import type React from "react";
import type { Lang } from "../../i18n";
import { t } from "../../i18n";
import * as api from "../../api/commands";
import { LyricsProviderIsland } from "./LyricsProviderIsland";

export const CLOSE_SVG = (
  <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round">
    <line x1="18" y1="6" x2="6" y2="18" />
    <line x1="6" y1="6" x2="18" y2="18" />
  </svg>
);

const NOTE_MINI_SVG = (
  <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
    <path d="M9 18V5l12-2v13" />
    <circle cx="6" cy="18" r="3" />
    <circle cx="18" cy="16" r="3" />
  </svg>
);

export interface FullscreenHeaderProps {
  onClose: () => void;
  lang: Lang;
  trackKey?: string;
  hasWordSync?: boolean;
  statusNotice?: string | null;
}

export function FullscreenHeader({
  onClose,
  lang,
  trackKey = "",
  hasWordSync = true,
  statusNotice = null,
}: FullscreenHeaderProps) {
  const stopDrag = (e: React.MouseEvent) => {
    e.stopPropagation();
  };

  const handleDragMouseDown = (e: React.MouseEvent) => {
    if (e.button === 0 && e.detail === 1) {
      void api.windowStartDragging();
    }
  };

  const handleDragDoubleClick = (e: React.MouseEvent) => {
    e.stopPropagation();
    void api.windowToggleMaximize();
  };

  return (
    <div
      className="fs-top-bar"
      onMouseDown={handleDragMouseDown}
      onDoubleClick={handleDragDoubleClick}
    >
      <div
        className="fs-top-left"
        onMouseDown={stopDrag}
        onDoubleClick={stopDrag}
      >
        <LyricsProviderIsland
          trackKey={trackKey}
          hasWordSync={hasWordSync}
          lang={lang}
        />
      </div>

      <div className="fs-top-center" aria-live="polite">
        <div className={`fs-status-pill ${statusNotice ? "is-visible" : ""}`}>
          {NOTE_MINI_SVG}
          <span>{statusNotice || (lang === "ru" ? "Текст песни не найден" : "Lyrics not found")}</span>
        </div>
      </div>

      <div
        className="fs-top-right"
        onMouseDown={stopDrag}
        onDoubleClick={stopDrag}
      >
        <button
          type="button"
          className="fs-close-btn"
          onClick={onClose}
          title={t(lang, "fullscreen.close")}
          aria-label="Close fullscreen"
        >
          {CLOSE_SVG}
        </button>
      </div>
    </div>
  );
}
