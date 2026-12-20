import React, { useEffect, useRef, useState } from "react";
import { useNavigation, usePlayerCore } from "../store";
import { t } from "../i18n";
import * as api from "../api/commands";

interface TitlebarProps {
  hasUpdate?: boolean;
  onOpenUpdate?: () => void;
}

const UPDATE_DOWNLOAD_SVG = (
  <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round">
    <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" />
    <polyline points="7 10 12 15 17 10" />
    <line x1="12" y1="15" x2="12" y2="3" />
  </svg>
);

const MAXIMIZE_GUARD_MS = 350;

export function Titlebar({ hasUpdate, onOpenUpdate }: TitlebarProps = {}) {
  const { lang } = usePlayerCore();
  const { canGoBack, canGoForward, goBack, goForward, view } = useNavigation();
  const ru = lang === "ru";
  const [isMaximized, setIsMaximized] = useState(false);
  const lastMaximizeAtRef = useRef<number>(0);

  useEffect(() => {
    void api.windowIsMaximized().then(setIsMaximized).catch(() => {});

    const onResize = () => {
      void api.windowIsMaximized().then(setIsMaximized).catch(() => {});
    };
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);

  const stopBtnEvent = (e: React.MouseEvent) => {
    e.stopPropagation();
  };

  const handleMinimize = (e: React.MouseEvent) => {
    e.stopPropagation();
    if (Date.now() - lastMaximizeAtRef.current < MAXIMIZE_GUARD_MS) return;
    void api.windowMinimize();
  };

  const handleToggleMaximize = (e?: React.MouseEvent) => {
    if (e) e.stopPropagation();
    const now = Date.now();
    if (now - lastMaximizeAtRef.current < 180) return;
    lastMaximizeAtRef.current = now;
    void api.windowToggleMaximize().then(() => {
      void api.windowIsMaximized().then(setIsMaximized).catch(() => {});
    });
  };

  const handleClose = (e: React.MouseEvent) => {
    e.stopPropagation();
    if (Date.now() - lastMaximizeAtRef.current < MAXIMIZE_GUARD_MS) return;
    void api.windowClose();
  };

  const handleDragSpaceDoubleClick = (e: React.MouseEvent) => {
    e.stopPropagation();
    handleToggleMaximize();
  };

  const handleDragSpaceMouseDown = (e: React.MouseEvent) => {
    // Only single primary click on drag space starts window dragging (never on dblclick or buttons)
    if (e.button === 0 && e.detail === 1) {
      void api.windowStartDragging();
    }
  };

  return (
    <header className="titlebar">
      {view !== "auth" && (
        <div className="titlebar-nav">
          <button
            type="button"
            className="titlebar-nav-btn"
            onMouseDown={stopBtnEvent}
            onDoubleClick={stopBtnEvent}
            onClick={(e) => {
              e.stopPropagation();
              goBack();
            }}
            disabled={!canGoBack}
            title={ru ? "Назад (Alt+←)" : "Back (Alt+←)"}
            aria-label={ru ? "Назад" : "Back"}
          >
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round">
              <polyline points="15 18 9 12 15 6" />
            </svg>
          </button>
          <button
            type="button"
            className="titlebar-nav-btn"
            onMouseDown={stopBtnEvent}
            onDoubleClick={stopBtnEvent}
            onClick={(e) => {
              e.stopPropagation();
              goForward();
            }}
            disabled={!canGoForward}
            title={ru ? "Вперёд (Alt+→)" : "Forward (Alt+→)"}
            aria-label={ru ? "Вперёд" : "Forward"}
          >
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round">
              <polyline points="9 18 15 12 9 6" />
            </svg>
          </button>
        </div>
      )}
      <div
        className="titlebar-drag-space"
        onMouseDown={handleDragSpaceMouseDown}
        onDoubleClick={handleDragSpaceDoubleClick}
      />

      <div className="titlebar-right">
        {hasUpdate && (
          <button
            type="button"
            className="titlebar-update-btn"
            onMouseDown={stopBtnEvent}
            onDoubleClick={stopBtnEvent}
            onClick={(e) => {
              e.stopPropagation();
              onOpenUpdate?.();
            }}
            title={lang === "ru" ? "Доступно обновление Vessel" : "Vessel update available"}
            aria-label="Обновить"
          >
            {UPDATE_DOWNLOAD_SVG}
            <span>{lang === "ru" ? "Обновить" : "Update"}</span>
          </button>
        )}
        <button
          type="button"
          className="titlebar-btn minimize"
          onMouseDown={stopBtnEvent}
          onDoubleClick={stopBtnEvent}
          onClick={handleMinimize}
          title={t(lang, "titlebar.minimize")}
          aria-label={t(lang, "titlebar.minimize")}
        >
          <svg width="10" height="1" viewBox="0 0 10 1">
            <line
              x1="0"
              y1="0.5"
              x2="10"
              y2="0.5"
              stroke="currentColor"
              strokeWidth="1"
            />
          </svg>
        </button>

        <button
          type="button"
          className="titlebar-btn maximize"
          onMouseDown={stopBtnEvent}
          onDoubleClick={stopBtnEvent}
          onClick={handleToggleMaximize}
          title={
            isMaximized
              ? t(lang, "titlebar.restore")
              : t(lang, "titlebar.maximize")
          }
          aria-label={isMaximized ? t(lang, "titlebar.restore") : t(lang, "titlebar.maximize")}
        >
          {isMaximized ? (
            <svg
              width="10"
              height="10"
              viewBox="0 0 10 10"
              fill="none"
              stroke="currentColor"
              strokeWidth="1"
            >
              <path d="M2.5 1.5h6v6" />
              <rect x="1.5" y="2.5" width="6" height="6" />
            </svg>
          ) : (
            <svg
              width="10"
              height="10"
              viewBox="0 0 10 10"
              fill="none"
              stroke="currentColor"
              strokeWidth="1"
            >
              <rect x="1" y="1" width="8" height="8" />
            </svg>
          )}
        </button>

        <button
          type="button"
          className="titlebar-btn close"
          onMouseDown={stopBtnEvent}
          onDoubleClick={stopBtnEvent}
          onClick={handleClose}
          title={t(lang, "titlebar.close")}
          aria-label="Close"
        >
          <svg
            width="10"
            height="10"
            viewBox="0 0 10 10"
            stroke="currentColor"
            strokeWidth="1.2"
          >
            <line x1="1" y1="1" x2="9" y2="9" />
            <line x1="9" y1="1" x2="1" y2="9" />
          </svg>
        </button>
      </div>
    </header>
  );
}
