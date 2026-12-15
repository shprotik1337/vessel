import type { MouseEvent, ReactNode } from "react";
import { PlaylistCover } from "../../components/PlaylistCover";
import type { CollectionMenuTarget } from "../../components/CollectionContextMenu";
import { ThemeSlot } from "../../themes/ThemeSlot";
import { t } from "../../i18n";
import type { Playlist } from "../../api/types";

export const MORE_DOTS_SVG = (
  <svg width="15" height="15" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
    <circle cx="5" cy="12" r="2" />
    <circle cx="12" cy="12" r="2" />
    <circle cx="19" cy="12" r="2" />
  </svg>
);

export interface LibrarySystemCard {
  id: "favorites" | "downloads" | "local";
  title: string;
  subtitle: string;
  count: number;
  target: string;
  icon: (size: number) => ReactNode;
}

export function buildLibrarySystemCards(
  lang: "ru" | "en",
  counts: { favorites: number; downloads: number; local: number },
): LibrarySystemCard[] {
  return [
    {
      id: "favorites",
      title: lang === "ru" ? "Любимые" : "Favorites",
      subtitle: lang === "ru" ? "Лайкнутые треки" : "Liked tracks",
      count: counts.favorites,
      target: "favorites",
      icon: (size: number) => (
        <svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor">
          <path d="M20.84 4.61a5.5 5.5 0 0 0-7.78 0L12 5.67l-1.06-1.06a5.5 5.5 0 0 0-7.78 7.78l1.06 1.06L12 21.23l7.78-7.72 1.06-1.06a5.5 5.5 0 0 0 0-7.84z" />
        </svg>
      ),
    },
    {
      id: "downloads",
      title: lang === "ru" ? "Скачанные" : "Downloaded",
      subtitle: lang === "ru" ? "Кэш и загрузки" : "Cache & downloads",
      count: counts.downloads,
      target: "downloads",
      icon: (size: number) => (
        <svg
          width={size}
          height={size}
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          strokeWidth="2"
          strokeLinecap="round"
          strokeLinejoin="round"
        >
          <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" />
          <polyline points="7 10 12 15 17 10" />
          <line x1="12" y1="15" x2="12" y2="3" />
        </svg>
      ),
    },
    {
      id: "local",
      title: lang === "ru" ? "На устройстве" : "On Device",
      subtitle: lang === "ru" ? "Локальные файлы" : "Local audio files",
      count: counts.local,
      target: "local",
      icon: (size: number) => (
        <svg
          width={size}
          height={size}
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          strokeWidth="1.9"
          strokeLinecap="round"
          strokeLinejoin="round"
        >
          <path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z" />
        </svg>
      ),
    },
  ];
}

interface LibraryPlaylistsSectionProps {
  viewMode: "grid" | "list";
  items: Playlist[];
  includeSystem: boolean;
  systemCards: LibrarySystemCard[];
  lang: "ru" | "en";
  onNavigate: (page: string, params?: Record<string, string>) => void;
  onOpenSystemMenu: (menu: CollectionMenuTarget) => void;
  onOpenCollectionMenu: (e: MouseEvent, playlist: Playlist) => void;
  onOpenCollectionMenuFromButton: (e: MouseEvent<HTMLButtonElement>, playlist: Playlist) => void;
}

export function LibraryPlaylistsSection({
  viewMode,
  items,
  includeSystem,
  systemCards,
  lang,
  onNavigate,
  onOpenSystemMenu,
  onOpenCollectionMenu,
  onOpenCollectionMenuFromButton,
}: LibraryPlaylistsSectionProps) {
  if (viewMode === "grid") {
    return (
      <div className="library-cards-grid">
        {includeSystem &&
          systemCards.map((card) => (
            <div
              key={card.id}
              className="library-grid-card"
              data-collection={card.id}
              onClick={() => onNavigate(card.target)}
              onContextMenu={(e) => {
                e.preventDefault();
                e.stopPropagation();
                onOpenSystemMenu({
                  kind: "system",
                  id: card.id,
                  title: card.title,
                  hasTracks: card.count > 0,
                  x: e.clientX,
                  y: e.clientY,
                });
              }}
            >
              <div className="library-system-cover">{card.icon(44)}</div>
              <div className="library-card-meta">
                <div className="library-card-title">{card.title}</div>
                <div className="library-card-sub">{card.subtitle}</div>
                <div className="library-card-count">
                  {card.count} {t(lang, "playlists.tracks")}
                </div>
              </div>
            </div>
          ))}

        {items.map((pl) => (
          <div
            key={pl.id}
            className="library-grid-card"
            onClick={() => onNavigate("playlist", { playlistId: pl.id })}
            onContextMenu={(e) => onOpenCollectionMenu(e, pl)}
          >
            <div className="library-card-cover-wrap">
              <PlaylistCover tracks={pl.tracks} coverUrl={pl.cover_url} borderRadius={12} border={false} />
              <button
                type="button"
                className="library-card-more-btn"
                title={t(lang, "trackrow.more")}
                aria-label={t(lang, "trackrow.more")}
                onClick={(e) => onOpenCollectionMenuFromButton(e, pl)}
              >
                {MORE_DOTS_SVG}
              </button>
            </div>
            <div className="library-card-meta">
              <ThemeSlot name="library.entry" playlist={pl} />
              <div className="library-card-title">{pl.title}</div>
              {pl.description && <div className="library-card-sub">{pl.description}</div>}
              <div className="library-card-count">
                {pl.tracks.length} {t(lang, "playlists.tracks")}
              </div>
            </div>
          </div>
        ))}
      </div>
    );
  }

  return (
    <div className="library-list-stack">
      {includeSystem &&
        systemCards.map((card) => (
          <div
            key={card.id}
            className="library-list-row"
            data-collection={card.id}
            onClick={() => onNavigate(card.target)}
            onContextMenu={(e) => {
              e.preventDefault();
              e.stopPropagation();
              onOpenSystemMenu({
                kind: "system",
                id: card.id,
                title: card.title,
                hasTracks: card.count > 0,
                x: e.clientX,
                y: e.clientY,
              });
            }}
          >
            <div className="library-list-system-thumb">{card.icon(22)}</div>
            <div className="library-list-meta">
              <div className="library-list-title">{card.title}</div>
              <div className="library-list-sub">
                {card.subtitle} · {card.count} {t(lang, "playlists.tracks")}
              </div>
            </div>
          </div>
        ))}

      {items.map((pl) => (
        <div
          key={pl.id}
          className="library-list-row"
          onClick={() => onNavigate("playlist", { playlistId: pl.id })}
          onContextMenu={(e) => onOpenCollectionMenu(e, pl)}
        >
          <div className="library-list-thumb">
            <PlaylistCover size={50} tracks={pl.tracks} coverUrl={pl.cover_url} borderRadius={8} border={false} />
          </div>
          <div className="library-list-meta">
            <div className="library-list-title">{pl.title}</div>
            <div className="library-list-sub">
              {pl.description ? `${pl.description} · ` : ""}
              {pl.tracks.length} {t(lang, "playlists.tracks")}
            </div>
          </div>
          <ThemeSlot name="library.record" playlist={pl} />
          <button
            type="button"
            className="library-row-delete-btn"
            onClick={(e) => onOpenCollectionMenuFromButton(e, pl)}
            title={t(lang, "trackrow.more")}
            aria-label={t(lang, "trackrow.more")}
          >
            {MORE_DOTS_SVG}
          </button>
        </div>
      ))}
    </div>
  );
}
