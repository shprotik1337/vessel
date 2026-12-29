import type { MouseEvent } from "react";
import { CoverImage } from "../../components/CoverImage";
import { resolveArtworkUrl } from "../../lib/utils";
import type { FollowedArtist } from "../../api/types";

interface LibraryArtistsSectionProps {
  viewMode: "grid" | "list";
  followedArtists: FollowedArtist[];
  loadingArtists: boolean;
  lang: "ru" | "en";
  onNavigate: (page: string, params?: Record<string, string>) => void;
  onUnfollowArtist: (e: MouseEvent, artist: FollowedArtist) => Promise<void>;
}

export function LibraryArtistsSection({
  viewMode,
  followedArtists,
  loadingArtists,
  lang,
  onNavigate,
  onUnfollowArtist,
}: LibraryArtistsSectionProps) {
  if (loadingArtists && followedArtists.length === 0) {
    return (
      <div className="library-empty-box">
        <div className="t2">{lang === "ru" ? "Загрузка исполнителей…" : "Loading artists…"}</div>
      </div>
    );
  }

  if (followedArtists.length === 0) {
    return (
      <div className="library-empty-box">
        <div className="t1">{lang === "ru" ? "Нет отслеживаемых исполнителей" : "No followed artists"}</div>
        <div className="t2">
          {lang === "ru"
            ? "Нажмите кнопку «+ Подписаться» в карточке любого артиста, чтобы добавить его сюда"
            : "Click '+ Follow' on any artist card to pin them to your library"}
        </div>
      </div>
    );
  }

  if (viewMode === "grid") {
    return (
      <div className="library-cards-grid">
        {followedArtists.map((artist) => {
          const avatar = resolveArtworkUrl(artist.avatar_url);
          return (
            <div
              key={`${artist.provider}:${artist.id}`}
              className="library-artist-card"
              onClick={() =>
                onNavigate("artist", {
                  artist: artist.name,
                  provider: artist.provider,
                  artistId: artist.id,
                })
              }
            >
              <button
                type="button"
                className="library-artist-unfollow-btn"
                title={lang === "ru" ? "Отписаться" : "Unfollow"}
                onClick={(e) => void onUnfollowArtist(e, artist)}
              >
                <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round">
                  <line x1="18" y1="6" x2="6" y2="18" />
                  <line x1="6" y1="6" x2="18" y2="18" />
                </svg>
              </button>
              <div className="library-artist-avatar">
                {artist.avatar_url && avatar ? (
                  <CoverImage url={artist.avatar_url} alt="" loading="lazy" />
                ) : (
                  <svg width="40" height="40" viewBox="0 0 24 24" fill="none" stroke="var(--text3)" strokeWidth="1.8">
                    <path d="M20 21v-2a4 4 0 0 0-4-4H8a4 4 0 0 0-4 4v2" />
                    <circle cx="12" cy="7" r="4" />
                  </svg>
                )}
              </div>
              <div className="library-artist-name">{artist.name}</div>
              <div className="library-card-sub">{lang === "ru" ? "Исполнитель" : "Artist"}</div>
            </div>
          );
        })}
      </div>
    );
  }

  return (
    <div className="library-list-stack">
      {followedArtists.map((artist) => {
        const avatar = resolveArtworkUrl(artist.avatar_url);
        return (
          <div
            key={`${artist.provider}:${artist.id}`}
            className="library-list-row"
            onClick={() =>
              onNavigate("artist", {
                artist: artist.name,
                provider: artist.provider,
                artistId: artist.id,
              })
            }
          >
            <div className="library-list-avatar">
              {artist.avatar_url && avatar ? (
                <CoverImage url={artist.avatar_url} alt="" loading="lazy" />
              ) : (
                <svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="var(--text3)" strokeWidth="1.8">
                  <path d="M20 21v-2a4 4 0 0 0-4-4H8a4 4 0 0 0-4 4v2" />
                  <circle cx="12" cy="7" r="4" />
                </svg>
              )}
            </div>
            <div className="library-list-meta">
              <div className="library-list-title">{artist.name}</div>
              <div className="library-list-sub">{lang === "ru" ? "Исполнитель" : "Artist"}</div>
            </div>
            <button
              type="button"
              className="library-row-delete-btn"
              title={lang === "ru" ? "Отписаться" : "Unfollow"}
              onClick={(e) => void onUnfollowArtist(e, artist)}
            >
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round">
                <line x1="18" y1="6" x2="6" y2="18" />
                <line x1="6" y1="6" x2="18" y2="18" />
              </svg>
            </button>
          </div>
        );
      })}
    </div>
  );
}
