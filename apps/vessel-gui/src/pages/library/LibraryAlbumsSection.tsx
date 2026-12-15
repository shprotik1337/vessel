import type { MouseEvent } from "react";
import { PlaylistCover } from "../../components/PlaylistCover";
import { ThemeSlot } from "../../themes/ThemeSlot";
import { t } from "../../i18n";
import type { Playlist } from "../../api/types";
import { MORE_DOTS_SVG } from "./LibraryPlaylistsSection";

interface LibraryAlbumsSectionProps {
  viewMode: "grid" | "list";
  savedAlbums: Playlist[];
  lang: "ru" | "en";
  onNavigate: (page: string, params?: Record<string, string>) => void;
  onOpenCollectionMenu: (e: MouseEvent, playlist: Playlist) => void;
  onOpenCollectionMenuFromButton: (e: MouseEvent<HTMLButtonElement>, playlist: Playlist) => void;
}

export function LibraryAlbumsSection({
  viewMode,
  savedAlbums,
  lang,
  onNavigate,
  onOpenCollectionMenu,
  onOpenCollectionMenuFromButton,
}: LibraryAlbumsSectionProps) {
  if (savedAlbums.length === 0) {
    return (
      <div className="library-empty-box">
        <div className="t1">{lang === "ru" ? "Нет сохранённых альбомов" : "No saved albums yet"}</div>
        <div className="t2">
          {lang === "ru"
            ? "Импортируйте альбом по ссылке или добавьте его в карточке артиста"
            : "Import an album via link or save one from an artist profile"}
        </div>
      </div>
    );
  }

  if (viewMode === "grid") {
    return (
      <div className="library-cards-grid">
        {savedAlbums.map((album) => (
          <div
            key={album.id}
            className="library-grid-card is-album"
            onClick={() => onNavigate("playlist", { playlistId: album.id })}
            onContextMenu={(e) => onOpenCollectionMenu(e, album)}
          >
            <div className="library-card-cover-wrap">
              <PlaylistCover tracks={album.tracks} coverUrl={album.cover_url} borderRadius={12} border={false} />
              <button
                type="button"
                className="library-card-more-btn"
                title={t(lang, "trackrow.more")}
                aria-label={t(lang, "trackrow.more")}
                onClick={(e) => onOpenCollectionMenuFromButton(e, album)}
              >
                {MORE_DOTS_SVG}
              </button>
            </div>
            <div className="library-card-meta">
              <ThemeSlot name="library.entry" playlist={album} />
              <div className="library-card-title">{album.title}</div>
              <div className="library-card-sub">
                {album.artist_name || (lang === "ru" ? "Альбом" : "Album")}
              </div>
              <div className="library-card-count">
                {album.tracks.length} {t(lang, "playlists.tracks")}
              </div>
            </div>
          </div>
        ))}
      </div>
    );
  }

  return (
    <div className="library-list-stack">
      {savedAlbums.map((album) => (
        <div
          key={album.id}
          className="library-list-row"
          onClick={() => onNavigate("playlist", { playlistId: album.id })}
          onContextMenu={(e) => onOpenCollectionMenu(e, album)}
        >
          <div className="library-list-thumb">
            <PlaylistCover size={50} tracks={album.tracks} coverUrl={album.cover_url} borderRadius={8} border={false} />
          </div>
          <div className="library-list-meta">
            <div className="library-list-title">{album.title}</div>
            <div className="library-list-sub">
              {album.artist_name || (lang === "ru" ? "Альбом" : "Album")} · {album.tracks.length}{" "}
              {t(lang, "playlists.tracks")}
            </div>
          </div>
          <ThemeSlot name="library.record" playlist={album} />
          <button
            type="button"
            className="library-row-delete-btn"
            onClick={(e) => onOpenCollectionMenuFromButton(e, album)}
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
