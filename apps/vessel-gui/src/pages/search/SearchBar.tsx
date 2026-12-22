import { useCallback, useEffect, useRef, useState, type RefObject } from "react";
import { PlatformIcon } from "../../components/PlatformIcon";
import { ThemeSlot } from "../../themes/ThemeSlot";
import { t, type Lang } from "../../i18n";
import {
  IconDiscTab,
  IconMusicTab,
  IconPlaylistTab,
  IconSearchTab,
  IconUserTab,
} from "./searchIcons";
import { SEARCH_PLATFORMS, type SearchCategory } from "./searchTypes";
import anim from "./SearchAnimations.module.css";

const FLYOUT_CLOSE_MS = 140;

interface SearchBarProps {
  query: string;
  setQuery: (q: string) => void;
  provider: string;
  setProvider: (p: string) => void;
  category: SearchCategory;
  setCategory: (c: SearchCategory) => void;
  lang: Lang;
  hasActiveQuery: boolean;
  isSidebarTop: boolean;
  isSidebarAutoHide: boolean;
  inputRef: RefObject<HTMLInputElement>;
  /** Сколько найдено по разделам; разделы без запроса отсутствуют. */
  counts: Partial<Record<SearchCategory, number>>;
}

export function SearchBar({
  query,
  setQuery,
  provider,
  setProvider,
  category,
  setCategory,
  lang,
  hasActiveQuery,
  isSidebarTop,
  isSidebarAutoHide,
  inputRef,
  counts,
}: SearchBarProps) {
  const [flyoutMounted, setFlyoutMounted] = useState(false);
  const [flyoutClosing, setFlyoutClosing] = useState(false);
  const closeTimerRef = useRef<number | null>(null);
  const dropdownRef = useRef<HTMLDivElement>(null);

  const openFlyout = useCallback(() => {
    if (closeTimerRef.current) {
      window.clearTimeout(closeTimerRef.current);
      closeTimerRef.current = null;
    }
    setFlyoutClosing(false);
    setFlyoutMounted(true);
  }, []);

  const closeFlyout = useCallback(() => {
    if (!flyoutMounted || flyoutClosing) return;
    setFlyoutClosing(true);
    closeTimerRef.current = window.setTimeout(() => {
      setFlyoutMounted(false);
      setFlyoutClosing(false);
      closeTimerRef.current = null;
    }, FLYOUT_CLOSE_MS);
  }, [flyoutMounted, flyoutClosing]);

  const toggleFlyout = useCallback(() => {
    if (flyoutMounted && !flyoutClosing) {
      closeFlyout();
    } else {
      openFlyout();
    }
  }, [flyoutMounted, flyoutClosing, closeFlyout, openFlyout]);

  useEffect(() => {
    return () => {
      if (closeTimerRef.current) window.clearTimeout(closeTimerRef.current);
    };
  }, []);

  useEffect(() => {
    if (!flyoutMounted) return;
    const handleClickOutside = (e: MouseEvent) => {
      if (dropdownRef.current && !dropdownRef.current.contains(e.target as Node)) {
        closeFlyout();
      }
    };
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") closeFlyout();
    };
    window.addEventListener("mousedown", handleClickOutside);
    window.addEventListener("keydown", handleKeyDown);
    return () => {
      window.removeEventListener("mousedown", handleClickOutside);
      window.removeEventListener("keydown", handleKeyDown);
    };
  }, [flyoutMounted, closeFlyout]);

  const currentProviderObj =
    SEARCH_PLATFORMS.find((p) => p.key === provider) || SEARCH_PLATFORMS[0];

  const categoryTabs: { id: SearchCategory; label: string; icon: React.ReactNode }[] = [
    { id: "all", label: t(lang, "search.all"), icon: <IconSearchTab /> },
    { id: "tracks", label: t(lang, "search.tracks"), icon: <IconMusicTab /> },
    { id: "playlists", label: t(lang, "search.playlists"), icon: <IconPlaylistTab /> },
    { id: "albums", label: t(lang, "search.albums"), icon: <IconDiscTab /> },
    { id: "artists", label: t(lang, "search.artists"), icon: <IconUserTab /> },
  ];

  return (
    <div
      className={`page-panel-header search-header ${
        hasActiveQuery
          ? isSidebarTop && !isSidebarAutoHide
            ? "search-bar-offset-top"
            : "search-bar-compact-top"
          : "search-header-hero"
      }`}
      style={{ paddingBottom: hasActiveQuery ? 6 : 0 }}
    >
      <ThemeSlot name="search.masthead" query={query} />
      <div className="search-interactive-group">
        {/* Capsule Search Bar */}
        <div className="search-pill-container">
          <div className="search-pill">
            <svg
              className="search-pill-icon"
              width="18"
              height="18"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              strokeWidth="2.2"
              strokeLinecap="round"
              strokeLinejoin="round"
            >
              <circle cx="11" cy="11" r="8" />
              <line x1="21" y1="21" x2="16.65" y2="16.65" />
            </svg>

            <input
              ref={inputRef}
              type="text"
              className="search-pill-input"
              placeholder={lang === "ru" ? "Поиск..." : "Search..."}
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              autoComplete="off"
              spellCheck={false}
            />

            {query && (
              <button
                type="button"
                className="search-pill-clear-btn"
                onClick={() => {
                  setQuery("");
                  inputRef.current?.focus();
                }}
                title={lang === "ru" ? "Очистить" : "Clear"}
              >
                <svg
                  width="14"
                  height="14"
                  viewBox="0 0 24 24"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="2.5"
                  strokeLinecap="round"
                >
                  <line x1="18" y1="6" x2="6" y2="18" />
                  <line x1="6" y1="6" x2="18" y2="18" />
                </svg>
              </button>
            )}

            {/* Provider Flyout Trigger */}
            <div className="search-pill-provider-anchor" ref={dropdownRef}>
              <button
                className={`search-pill-provider-btn ${flyoutMounted && !flyoutClosing ? anim.providerBtnOpen : ""}`}
                onClick={toggleFlyout}
                type="button"
                aria-expanded={flyoutMounted && !flyoutClosing}
                title={currentProviderObj.label}
              >
                <PlatformIcon kind={currentProviderObj.key} size={22} color={currentProviderObj.color} />
              </button>

              {flyoutMounted && (
                <div
                  className={`search-provider-flyout ${flyoutClosing ? anim.flyoutClosing : anim.flyoutOpen}`}
                >
                  {SEARCH_PLATFORMS.map((p) => {
                    const selected = p.key === provider;
                    return (
                      <button
                        key={p.key}
                        type="button"
                        className={`search-flyout-item ${selected ? "selected" : ""}`}
                        onClick={() => {
                          setProvider(p.key);
                          closeFlyout();
                        }}
                        title={p.label}
                      >
                        <PlatformIcon kind={p.key} size={22} color={p.color} />
                      </button>
                    );
                  })}
                </div>
              )}
            </div>
          </div>
        </div>

        {/* Category Filter Pills (pinned while query is active to avoid layout jumps) */}
        <div className={`search-cat-pills-zone ${hasActiveQuery ? anim.catZonePinned : ""}`}>
          <div className="search-cat-pills">
            {categoryTabs.map((tab) => {
              const active = category === tab.id;
              return (
                <button
                  key={tab.id}
                  type="button"
                  className={`search-cat-pill ${active ? "active" : ""}`}
                  onClick={() => setCategory(tab.id)}
                >
                  <span className="search-cat-icon">{tab.icon}</span>
                  <span>{tab.label}</span>
                  <ThemeSlot name="search.count" count={counts[tab.id] ?? null} />
                </button>
              );
            })}
          </div>
        </div>
      </div>
    </div>
  );
}
