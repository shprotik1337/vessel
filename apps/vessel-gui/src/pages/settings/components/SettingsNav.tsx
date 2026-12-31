import { useMemo } from "react";
import { useSession } from "../../../store";
import { PlatformIcon } from "../../../components/PlatformIcon";
import {
  IconSearch,
  IconPlay,
  IconKeyboard,
  IconInterface,
  IconPlayer,
  IconTabs,
  IconDiscord,
  IconStorage,
  IconUser,
} from "../../../components/Icons";
import {
  SETTINGS_NAV_ITEMS,
  type SettingsGroup,
  type SettingsTab,
} from "../types";

interface SettingsNavProps {
  activeTab: SettingsTab;
  setActiveTab: (t: SettingsTab) => void;
  searchQuery: string;
  setSearchQuery: (q: string) => void;
  profilePreview?: {
    displayName: string;
    username: string;
    avatarUrl: string;
  } | null;
  onClose?: () => void;
}

const GROUP_META: Array<{ id: SettingsGroup; labelRu: string; labelEn: string }> = [
  { id: "account", labelRu: "Аккаунт", labelEn: "Account" },
  { id: "player", labelRu: "Плеер", labelEn: "Player" },
  { id: "interface", labelRu: "Интерфейс", labelEn: "Interface" },
  { id: "integrations", labelRu: "Интеграции", labelEn: "Integrations" },
  { id: "app", labelRu: "Приложение", labelEn: "Application" },
];

const PLATFORM_BRAND_COLOR: Record<string, string> = {
  service_youtube_music: "#FF0000",
  service_soundcloud: "#FF5500",
  service_deezer: "#A238FF",
  service_yandex: "#FFCC00",
  service_vk_music: "#0077FF",
  service_spotify: "#1DB954",
};

function renderItemIcon(id: SettingsTab) {
  switch (id) {
    case "playback":
      return <IconPlay size={16} />;
    case "hotkeys":
      return <IconKeyboard size={16} />;
    case "appearance":
      return <IconInterface size={16} />;
    case "themes":
      return (
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
          <path d="M12 3l1.9 5.2L19 10l-5.1 1.8L12 17l-1.9-5.2L5 10l5.1-1.8L12 3z" />
        </svg>
      );
    case "player":
      return <IconPlayer size={16} />;
    case "tabs":
      return <IconTabs size={16} />;
    case "custom":
      return (
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
          <rect x="3" y="3" width="18" height="18" rx="4" />
          <circle cx="9" cy="9" r="1.5" fill="currentColor" stroke="none" />
          <path d="M21 15l-4.5-4.5a1.5 1.5 0 0 0-2.1 0L6 19" />
        </svg>
      );
    case "service_youtube_music":
      return <PlatformIcon kind="youtube_music" size={16} color={PLATFORM_BRAND_COLOR[id]} />;
    case "service_soundcloud":
      return <PlatformIcon kind="soundcloud" size={16} color={PLATFORM_BRAND_COLOR[id]} />;
    case "service_deezer":
      return <PlatformIcon kind="deezer" size={16} color={PLATFORM_BRAND_COLOR[id]} />;
    case "service_yandex":
      return <PlatformIcon kind="yandex" size={16} />;
    case "service_vk_music":
      return <PlatformIcon kind="vk_music" size={16} color={PLATFORM_BRAND_COLOR[id]} />;
    case "service_spotify":
      return <PlatformIcon kind="spotify" size={16} color={PLATFORM_BRAND_COLOR[id]} />;
    case "discord":
      return <IconDiscord size={16} color="#5865F2" />;
    case "storage":
      return <IconStorage size={16} />;
    case "about":
      return (
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
          <circle cx="12" cy="12" r="10" />
          <line x1="12" y1="16" x2="12" y2="12" />
          <line x1="12" y1="8" x2="12.01" y2="8" />
        </svg>
      );
    case "account_privacy":
      return (
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
          <path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z" />
        </svg>
      );
    case "account_subscription":
      return (
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
          <path d="M6 3h12l4 6-10 13L2 9l4-6z" />
          <path d="M2 9h20" />
          <path d="M12 22L8 9l4-6 4 6-4 13z" />
        </svg>
      );
    case "account_taste":
      return (
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
          <line x1="4" y1="21" x2="4" y2="14" />
          <line x1="4" y1="10" x2="4" y2="3" />
          <line x1="12" y1="21" x2="12" y2="12" />
          <line x1="12" y1="8" x2="12" y2="3" />
          <line x1="20" y1="21" x2="20" y2="16" />
          <line x1="20" y1="12" x2="20" y2="3" />
          <line x1="2" y1="14" x2="6" y2="14" />
          <line x1="10" y1="8" x2="14" y2="8" />
          <line x1="18" y1="16" x2="22" y2="16" />
        </svg>
      );
    case "account_stats":
      return (
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
          <line x1="18" y1="20" x2="18" y2="10" />
          <line x1="12" y1="20" x2="12" y2="4" />
          <line x1="6" y1="20" x2="6" y2="14" />
        </svg>
      );
    default:
      return <IconUser size={16} />;
  }
}

export function SettingsNav({
  activeTab,
  setActiveTab,
  searchQuery,
  setSearchQuery,
}: SettingsNavProps) {
  const { lang } = useSession();

  const normalizedQuery = searchQuery.trim().toLowerCase();

  const groupedItems = useMemo(() => {
    return GROUP_META.map((group) => {
      const groupMatch =
        !normalizedQuery ||
        group.labelRu.toLowerCase().includes(normalizedQuery) ||
        group.labelEn.toLowerCase().includes(normalizedQuery);

      const items = SETTINGS_NAV_ITEMS.filter((item) => {
        if (item.group !== group.id) return false;
        if (groupMatch) return true;
        return (
          item.labelRu.toLowerCase().includes(normalizedQuery) ||
          item.labelEn.toLowerCase().includes(normalizedQuery) ||
          item.keywords.some((kw) => kw.includes(normalizedQuery))
        );
      });

      return { ...group, items };
    }).filter((g) => g.items.length > 0);
  }, [normalizedQuery]);

  return (
    <aside className="sett-sidebar">
      {/* Search bar */}
      <div className="sett-sidebar-search-wrap">
        <div className="sett-sidebar-search">
          <span className="sett-sidebar-search-icon">
            <IconSearch size={14} />
          </span>
          <input
            type="text"
            className="sett-sidebar-search-input"
            placeholder={lang === "ru" ? "Поиск настроек..." : "Search settings..."}
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            aria-label={lang === "ru" ? "Поиск настроек" : "Search settings"}
          />
          {searchQuery && (
            <button
              type="button"
              className="sett-sidebar-search-clear"
              onClick={() => setSearchQuery("")}
              title={lang === "ru" ? "Очистить" : "Clear"}
              aria-label={lang === "ru" ? "Очистить поиск" : "Clear search"}
            >
              ✕
            </button>
          )}
        </div>
      </div>

      {/* Category tree */}
      <nav className="sett-sidebar-nav" aria-label={lang === "ru" ? "Разделы настроек" : "Settings sections"}>
        {groupedItems.length === 0 ? (
          <div className="sett-sidebar-empty">
            {lang === "ru" ? "Ничего не найдено" : "No settings found"}
          </div>
        ) : (
          groupedItems.map((group) => (
            <div key={group.id} className="sett-sidebar-group">
              <div className="sett-sidebar-group-title">
                {lang === "ru" ? group.labelRu : group.labelEn}
              </div>
              <div className="sett-sidebar-group-list">
                {group.items.map((item) => {
                  const isActive = activeTab === item.id;
                  return (
                    <button
                      key={item.id}
                      type="button"
                      className={`sett-sidebar-item ${isActive ? "active" : ""}`}
                      onClick={() => setActiveTab(item.id)}
                    >
                      <span className="sett-sidebar-item-icon">
                        {renderItemIcon(item.id)}
                      </span>
                      <span className="sett-sidebar-item-label">
                        {lang === "ru" ? item.labelRu : item.labelEn}
                      </span>
                    </button>
                  );
                })}
              </div>
            </div>
          ))
        )}
      </nav>
    </aside>
  );
}
