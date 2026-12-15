import { useEffect, useMemo, useState } from "react";
import { PageAmbientBackdrop } from "../components/PageAmbientBackdrop";
import { useApp } from "../store";
import { PlaylistCover } from "../components/PlaylistCover";
import { ConfirmModal, TextInputModal } from "../components/Modal";
import { PlaylistCoverModal } from "../components/PlaylistCoverModal";
import {
  CollectionContextMenu,
  type CollectionMenuTarget,
} from "../components/CollectionContextMenu";
import { CreateOrImportPlaylistModal } from "../components/CreateOrImportPlaylistModal";
import { ThemeSlot } from "../themes/ThemeSlot";
import { buildCollectionPlaybackOptions, resolveArtworkUrl } from "../lib/utils";
import { t } from "../i18n";
import * as api from "../api/commands";
import type { FollowedArtist, Playlist } from "../api/types";

type LibraryTab = "all" | "playlists" | "albums" | "artists";
type ViewMode = "grid" | "list";

const MORE_DOTS_SVG = (
  <svg width="15" height="15" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
    <circle cx="5" cy="12" r="2" />
    <circle cx="12" cy="12" r="2" />
    <circle cx="19" cy="12" r="2" />
  </svg>
);

export function Library() {
  const { state, navigateTo, showToast, refresh, playTracks, smartShuffle, cacheProgress, lang } =
    useApp();
  const [activeTab, setActiveTab] = useState<LibraryTab>("all");
  const [viewMode, setViewMode] = useState<ViewMode>(() => {
    try {
      return (localStorage.getItem("vessel_library_view_mode") as ViewMode) || "grid";
    } catch {
      return "grid";
    }
  });

  const [followedArtists, setFollowedArtists] = useState<FollowedArtist[]>([]);
  const [loadingArtists, setLoadingArtists] = useState(false);
  const [downloadedCount, setDownloadedCount] = useState<number>(0);
  const [localCount, setLocalCount] = useState<number>(0);
  const [excludedPlaylists, setExcludedPlaylists] = useState<string[]>([]);
  const [createOrImportOpen, setCreateOrImportOpen] = useState(false);
  const [ctxMenu, setCtxMenu] = useState<CollectionMenuTarget | null>(null);
  const [renameTarget, setRenameTarget] = useState<Playlist | null>(null);
  const [descTarget, setDescTarget] = useState<Playlist | null>(null);
  const [coverTarget, setCoverTarget] = useState<Playlist | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<{
    id: string;
    title: string;
    isAlbum: boolean;
  } | null>(null);

  const selectViewMode = (next: ViewMode) => {
    setViewMode(next);
    try {
      localStorage.setItem("vessel_library_view_mode", next);
    } catch {}
  };

  const accountKey =
    state?.account_state?.kind === "authenticated"
      ? state.account_state.user_id
      : state?.account_state?.kind ?? "signed_out";
  const playlistsCount = state?.playlists.length ?? 0;
  const libraryCount = state?.library.length ?? 0;

  useEffect(() => {
    let active = true;
    setLoadingArtists(true);
    void api
      .getFollowedArtists()
      .then((artists) => {
        if (active) {
          setFollowedArtists(artists);
          setLoadingArtists(false);
        }
      })
      .catch(() => {
        if (active) setLoadingArtists(false);
      });

    void api
      .getDownloadedTracks()
      .then((list) => {
        if (active) setDownloadedCount(list.length);
      })
      .catch(() => {});

    void api
      .getLocalTracks()
      .then((list) => {
        if (active) setLocalCount(list.length);
      })
      .catch(() => {});

    void api
      .getExcludedRecommendationPlaylists()
      .then((ids) => {
        if (active) setExcludedPlaylists(ids);
      })
      .catch(() => {});

    return () => {
      active = false;
    };
  }, [accountKey, playlistsCount, libraryCount]);

  const playlists = state?.playlists ?? [];
  const userPlaylists = useMemo(() => playlists.filter((p) => !p.is_album), [playlists]);
  const savedAlbums = useMemo(() => playlists.filter((p) => Boolean(p.is_album)), [playlists]);

  if (!state) return null;

  const openCollectionMenu = (e: React.MouseEvent, playlist: Playlist) => {
    e.preventDefault();
    e.stopPropagation();
    setCtxMenu({ kind: "collection", playlist, x: e.clientX, y: e.clientY });
  };

  const openCollectionMenuFromButton = (e: React.MouseEvent<HTMLButtonElement>, playlist: Playlist) => {
    e.preventDefault();
    e.stopPropagation();
    const rect = e.currentTarget.getBoundingClientRect();
    setCtxMenu({ kind: "collection", playlist, x: rect.left, y: rect.bottom + 6 });
  };

  const handlePlayCollection = (pl: Playlist) => {
    if (pl.tracks.length === 0) return;
    void playTracks(pl.tracks, 0, true, buildCollectionPlaybackOptions(pl));
  };

  const handleShuffleCollection = async (pl: Playlist) => {
    if (pl.tracks.length === 0) return;
    if (!state.player.shuffle && !smartShuffle) {
      await api.setShuffle(true).catch(() => {});
    }
    void playTracks(pl.tracks, Math.floor(Math.random() * pl.tracks.length), true, {
      preserveShuffle: true,
      ...buildCollectionPlaybackOptions(pl),
    });
  };

  const handleAddCollectionToQueue = async (pl: Playlist) => {
    if (pl.tracks.length === 0) return;
    try {
      for (const track of pl.tracks) {
        await api.addToQueue(track);
      }
      await refresh();
      showToast(
        lang === "ru"
          ? `Добавлено в очередь: ${pl.tracks.length}`
          : `Added to queue: ${pl.tracks.length}`,
      );
    } catch (error) {
      showToast(String(error), true);
    }
  };

  const handleOpenAlbumArtist = (pl: Playlist) => {
    const artist = (pl.artist_name || pl.tracks[0]?.artists?.[0] || "").trim();
    if (!artist) return;
    const provider = pl.tracks[0]?.provider;
    navigateTo("artist", { artist, provider });
  };

  const handleCacheCollection = async (pl: Playlist) => {
    if (pl.tracks.length === 0 || cacheProgress) return;
    try {
      showToast(lang === "ru" ? "Запуск кэширования…" : "Starting caching…");
      const res = await api.downloadAllToCache(pl.tracks);
      if (res.downloaded === 0 && res.failed === 0) {
        showToast(
          lang === "ru"
            ? `Все треки уже в кэше (${res.skipped})`
            : `All tracks are already cached (${res.skipped})`,
          false,
          4500,
        );
      }
    } catch (error) {
      showToast(String(error), true);
    }
  };

  const handleToggleTasteExclusion = async (pl: Playlist) => {
    try {
      const isNowExcluded = await api.togglePlaylistTasteExclusion(pl.id);
      setExcludedPlaylists((prev) =>
        isNowExcluded ? [...prev, pl.id] : prev.filter((id) => id !== pl.id),
      );
      showToast(
        isNowExcluded
          ? pl.is_album
            ? lang === "ru"
              ? "Альбом исключён из анализа вкуса"
              : "Album excluded from taste profile"
            : lang === "ru"
              ? "Плейлист исключён из анализа вкуса"
              : "Playlist excluded from taste profile"
          : pl.is_album
            ? lang === "ru"
              ? "Альбом снова учитывается в рекомендациях"
              : "Album included back into recommendations"
            : lang === "ru"
              ? "Плейлист снова учитывается в рекомендациях"
              : "Playlist included back into recommendations",
      );
    } catch (error) {
      showToast(String(error), true);
    }
  };

  const handleCopyLink = async (pl: Playlist) => {
    const link = pl.source_url?.trim();
    if (!link) return;
    try {
      await navigator.clipboard.writeText(link);
      showToast(lang === "ru" ? "Ссылка скопирована" : "Link copied");
    } catch {
      showToast(link);
    }
  };

  const handlePlaySystem = async (id: "favorites" | "downloads" | "local", shuffle: boolean) => {
    try {
      const tracks =
        id === "favorites"
          ? state.library
          : id === "downloads"
            ? await api.getDownloadedTracks()
            : await api.getLocalTracks();
      if (tracks.length === 0) return;
      if (shuffle && !state.player.shuffle && !smartShuffle) {
        await api.setShuffle(true).catch(() => {});
      }
      const start = shuffle ? Math.floor(Math.random() * tracks.length) : 0;
      void playTracks(tracks, start, true, shuffle ? { preserveShuffle: true } : undefined);
    } catch (error) {
      showToast(String(error), true);
    }
  };

  const doRename = async (nextTitle: string) => {
    if (!renameTarget) return;
    const trimmed = nextTitle.trim();
    if (!trimmed) return;
    if (trimmed === renameTarget.title) {
      setRenameTarget(null);
      return;
    }
    try {
      await api.renamePlaylist(renameTarget.id, trimmed);
      await refresh();
      setRenameTarget(null);
      showToast(`${t(lang, "common.renamed")} ${trimmed}`);
    } catch (error) {
      showToast(String(error), true);
    }
  };

  const doEditDescription = async (nextDesc: string) => {
    if (!descTarget) return;
    const trimmed = nextDesc.trim();
    try {
      await api.setPlaylistDescription(descTarget.id, trimmed);
      await refresh();
      setDescTarget(null);
      showToast(
        trimmed
          ? lang === "ru"
            ? "Описание обновлено"
            : "Description updated"
          : lang === "ru"
            ? "Описание очищено"
            : "Description cleared",
      );
    } catch (error) {
      showToast(String(error), true);
    }
  };

  const doChangeCover = async (coverUrl: string | null) => {
    if (!coverTarget) return;
    try {
      await api.setPlaylistCover(coverTarget.id, coverUrl);
      await refresh();
      setCoverTarget(null);
      showToast(coverUrl ? t(lang, "playlist.coverUpdated") : t(lang, "playlist.coverReset"));
    } catch (error) {
      showToast(String(error), true);
    }
  };

  const doDelete = async () => {
    if (!deleteTarget) return;
    try {
      await api.deletePlaylist(deleteTarget.id);
      await refresh();
      showToast(`${t(lang, "common.deleted")} ${deleteTarget.title}`);
      setDeleteTarget(null);
    } catch (error) {
      showToast(String(error), true);
    }
  };

  const systemCards = [
    {
      id: "favorites" as const,
      title: lang === "ru" ? "Любимые" : "Favorites",
      subtitle: lang === "ru" ? "Лайкнутые треки" : "Liked tracks",
      count: state.library.length,
      target: "favorites",
      icon: (size: number) => (
        <svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor">
          <path d="M20.84 4.61a5.5 5.5 0 0 0-7.78 0L12 5.67l-1.06-1.06a5.5 5.5 0 0 0-7.78 7.78l1.06 1.06L12 21.23l7.78-7.72 1.06-1.06a5.5 5.5 0 0 0 0-7.84z" />
        </svg>
      ),
    },
    {
      id: "downloads" as const,
      title: lang === "ru" ? "Скачанные" : "Downloaded",
      subtitle: lang === "ru" ? "Кэш и загрузки" : "Cache & downloads",
      count: downloadedCount,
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
      id: "local" as const,
      title: lang === "ru" ? "На устройстве" : "On Device",
      subtitle: lang === "ru" ? "Локальные файлы" : "Local audio files",
      count: localCount,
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

  const renderPlaylistsGrid = (items: Playlist[], includeSystem: boolean) => (
    <div className="library-cards-grid">
      {includeSystem &&
        systemCards.map((card) => (
          <div
            key={card.id}
            className="library-grid-card"
            data-collection={card.id}
            onClick={() => navigateTo(card.target)}
            onContextMenu={(e) => {
              e.preventDefault();
              e.stopPropagation();
              setCtxMenu({
                kind: "system",
                id: card.id,
                title: card.title,
                hasTracks: card.count > 0,
                x: e.clientX,
                y: e.clientY,
              });
            }}
          >
            <div className="library-system-cover">
              {card.icon(44)}
            </div>
            <div className="library-card-meta">
              <div className="library-card-title">{card.title}</div>
              <div className="library-card-sub">
                {card.subtitle}
              </div>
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
          onClick={() => navigateTo("playlist", { playlistId: pl.id })}
          onContextMenu={(e) => openCollectionMenu(e, pl)}
        >
          <div className="library-card-cover-wrap">
            <PlaylistCover tracks={pl.tracks} coverUrl={pl.cover_url} borderRadius={12} border={false} />
            <button
              type="button"
              className="library-card-more-btn"
              title={t(lang, "trackrow.more")}
              aria-label={t(lang, "trackrow.more")}
              onClick={(e) => openCollectionMenuFromButton(e, pl)}
            >
              {MORE_DOTS_SVG}
            </button>
          </div>
          <div className="library-card-meta">
            <ThemeSlot name="library.entry" playlist={pl} />
            <div className="library-card-title">{pl.title}</div>
            {pl.description && (
              <div className="library-card-sub">{pl.description}</div>
            )}
            <div className="library-card-count">
              {pl.tracks.length} {t(lang, "playlists.tracks")}
            </div>
          </div>
        </div>
      ))}
    </div>
  );

  const renderPlaylistsList = (items: Playlist[], includeSystem: boolean) => (
    <div className="library-list-stack">
      {includeSystem &&
        systemCards.map((card) => (
          <div
            key={card.id}
            className="library-list-row"
            data-collection={card.id}
            onClick={() => navigateTo(card.target)}
            onContextMenu={(e) => {
              e.preventDefault();
              e.stopPropagation();
              setCtxMenu({
                kind: "system",
                id: card.id,
                title: card.title,
                hasTracks: card.count > 0,
                x: e.clientX,
                y: e.clientY,
              });
            }}
          >
            <div className="library-list-system-thumb">
              {card.icon(22)}
            </div>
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
          onClick={() => navigateTo("playlist", { playlistId: pl.id })}
          onContextMenu={(e) => openCollectionMenu(e, pl)}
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
            onClick={(e) => openCollectionMenuFromButton(e, pl)}
            title={t(lang, "trackrow.more")}
            aria-label={t(lang, "trackrow.more")}
          >
            {MORE_DOTS_SVG}
          </button>
        </div>
      ))}
    </div>
  );

  const renderAlbums = () => {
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
              onClick={() => navigateTo("playlist", { playlistId: album.id })}
              onContextMenu={(e) => openCollectionMenu(e, album)}
            >
              <div className="library-card-cover-wrap">
                <PlaylistCover tracks={album.tracks} coverUrl={album.cover_url} borderRadius={12} border={false} />
                <button
                  type="button"
                  className="library-card-more-btn"
                  title={t(lang, "trackrow.more")}
                  aria-label={t(lang, "trackrow.more")}
                  onClick={(e) => openCollectionMenuFromButton(e, album)}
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
            onClick={() => navigateTo("playlist", { playlistId: album.id })}
            onContextMenu={(e) => openCollectionMenu(e, album)}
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
              onClick={(e) => openCollectionMenuFromButton(e, album)}
              title={t(lang, "trackrow.more")}
              aria-label={t(lang, "trackrow.more")}
            >
              {MORE_DOTS_SVG}
            </button>
          </div>
        ))}
      </div>
    );
  };

  const handleUnfollowArtist = async (e: React.MouseEvent, artist: FollowedArtist) => {
    e.stopPropagation();
    try {
      await api.unfollowArtist(artist.id, artist.provider, artist.name);
      setFollowedArtists((prev) =>
        prev.filter(
          (a) =>
            !(
              (a.id === artist.id && a.provider === artist.provider) ||
              a.name.trim().toLowerCase() === artist.name.trim().toLowerCase()
            ),
        ),
      );
      showToast(
        lang === "ru"
          ? `Отписка от ${artist.name}`
          : `Unfollowed ${artist.name}`,
      );
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const renderArtists = () => {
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
                  navigateTo("artist", {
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
                  onClick={(e) => void handleUnfollowArtist(e, artist)}
                >
                  <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round">
                    <line x1="18" y1="6" x2="6" y2="18" />
                    <line x1="6" y1="6" x2="18" y2="18" />
                  </svg>
                </button>
                <div className="library-artist-avatar">
                  {avatar ? (
                    <img src={avatar} alt="" loading="lazy" />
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
                navigateTo("artist", {
                  artist: artist.name,
                  provider: artist.provider,
                  artistId: artist.id,
                })
              }
            >
              <div className="library-list-avatar">
                {avatar ? (
                  <img src={avatar} alt="" loading="lazy" />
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
                onClick={(e) => void handleUnfollowArtist(e, artist)}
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
  };

  return (
    <div className="view library-page">
      <PageAmbientBackdrop fallbackClass="page-ambient-glow-fav" />
      <div className="library-header">
        <h1 className="library-page-title">
          {lang === "ru" ? "Библиотека" : "Library"}
        </h1>
        <ThemeSlot
          name="library.summary"
          favorites={state.library}
          playlists={userPlaylists}
          albums={savedAlbums}
          artistCount={followedArtists.length}
        />

        <div className="library-toolbar">
          <div className="library-tabs-track">
            {(
              [
                { id: "all", label: lang === "ru" ? "Все" : "All" },
                { id: "playlists", label: lang === "ru" ? "Плейлисты" : "Playlists" },
                { id: "albums", label: lang === "ru" ? "Альбомы" : "Albums" },
                { id: "artists", label: lang === "ru" ? "Исполнители" : "Artists" },
              ] as const
            ).map((tab) => {
              const isActive = activeTab === tab.id;
              return (
                <button
                  key={tab.id}
                  type="button"
                  onClick={() => setActiveTab(tab.id)}
                  className={`library-tab-btn ${isActive ? "active" : ""}`}
                >
                  {tab.label}
                </button>
              );
            })}
          </div>

          <div className="library-toolbar-actions">
            <div className="library-view-switch" role="group" aria-label={lang === "ru" ? "Режим отображения" : "View mode"}>
              <span
                className="library-view-switch-thumb"
                style={{ transform: `translateX(${viewMode === "list" ? 32 : 0}px)` }}
              />
              <button
                type="button"
                className={`library-view-toggle-btn ${viewMode === "grid" ? "active" : ""}`}
                onClick={() => selectViewMode("grid")}
                title={lang === "ru" ? "Сетка" : "Grid"}
                aria-label="Grid view"
              >
                <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5">
                  <rect x="2" y="2" width="5" height="5" rx="1" />
                  <rect x="9" y="2" width="5" height="5" rx="1" />
                  <rect x="9" y="9" width="5" height="5" rx="1" />
                  <rect x="2" y="9" width="5" height="5" rx="1" />
                </svg>
              </button>

              <button
                type="button"
                className={`library-view-toggle-btn ${viewMode === "list" ? "active" : ""}`}
                onClick={() => selectViewMode("list")}
                title={lang === "ru" ? "Список" : "List"}
                aria-label="List view"
              >
                <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round">
                  <line x1="2.5" y1="4" x2="2.5" y2="4" />
                  <line x1="6" y1="4" x2="13.5" y2="4" />
                  <line x1="2.5" y1="8" x2="2.5" y2="8" />
                  <line x1="6" y1="8" x2="13.5" y2="8" />
                  <line x1="2.5" y1="12" x2="2.5" y2="12" />
                  <line x1="6" y1="12" x2="13.5" y2="12" />
                </svg>
              </button>
            </div>

            <button
              type="button"
              className="library-create-btn"
              onClick={() => setCreateOrImportOpen(true)}
            >
              <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round">
                <line x1="8" y1="3" x2="8" y2="13" />
                <line x1="3" y1="8" x2="13" y2="8" />
              </svg>
              <span>{lang === "ru" ? "Создать плейлист" : "Create playlist"}</span>
            </button>
          </div>
        </div>
      </div>

      <div key={`${activeTab}-${viewMode}`} className={`library-animated-view ${activeTab === "all" ? "is-all-tab" : ""}`}>
        {activeTab === "all" && (
          <div className="library-all-sections">
            <section className="library-section" data-section="playlists">
              <button
                type="button"
                className="library-section-heading"
                onClick={() => setActiveTab("playlists")}
              >
                <span>{lang === "ru" ? "Плейлисты" : "Playlists"}</span>
                <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round">
                  <polyline points="9 18 15 12 9 6" />
                </svg>
              </button>
              {viewMode === "grid"
                ? renderPlaylistsGrid(userPlaylists, true)
                : renderPlaylistsList(userPlaylists, true)}
            </section>

            {savedAlbums.length > 0 && (
              <section className="library-section" data-section="albums">
                <button
                  type="button"
                  className="library-section-heading"
                  onClick={() => setActiveTab("albums")}
                >
                  <span>{lang === "ru" ? "Альбомы" : "Albums"}</span>
                  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round">
                    <polyline points="9 18 15 12 9 6" />
                  </svg>
                </button>
                {renderAlbums()}
              </section>
            )}

            {followedArtists.length > 0 && (
              <section className="library-section" data-section="artists">
                <button
                  type="button"
                  className="library-section-heading"
                  onClick={() => setActiveTab("artists")}
                >
                  <span>{lang === "ru" ? "Исполнители" : "Artists"}</span>
                  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round">
                    <polyline points="9 18 15 12 9 6" />
                  </svg>
                </button>
                {renderArtists()}
              </section>
            )}
          </div>
        )}

        {activeTab === "playlists" &&
          (viewMode === "grid"
            ? renderPlaylistsGrid(userPlaylists, true)
            : renderPlaylistsList(userPlaylists, true))}

        {activeTab === "albums" && renderAlbums()}

        {activeTab === "artists" && renderArtists()}
      </div>

      <CreateOrImportPlaylistModal
        isOpen={createOrImportOpen}
        onClose={() => setCreateOrImportOpen(false)}
      />

      <CollectionContextMenu
        menu={ctxMenu}
        lang={lang}
        isExcludedFromTaste={
          ctxMenu?.kind === "collection" && excludedPlaylists.includes(ctxMenu.playlist.id)
        }
        isCaching={Boolean(cacheProgress)}
        onClose={() => setCtxMenu(null)}
        onOpenSystem={(id) => navigateTo(id)}
        onPlaySystem={(id, shuffle) => void handlePlaySystem(id, shuffle)}
        onPlay={handlePlayCollection}
        onShufflePlay={(pl) => void handleShuffleCollection(pl)}
        onAddToQueue={(pl) => void handleAddCollectionToQueue(pl)}
        onOpenArtist={handleOpenAlbumArtist}
        onRename={(pl) => {
          if (!pl.is_album) setRenameTarget(pl);
        }}
        onEditDescription={(pl) => {
          if (!pl.is_album) setDescTarget(pl);
        }}
        onChangeCover={(pl) => {
          if (!pl.is_album) setCoverTarget(pl);
        }}
        onCacheAll={(pl) => void handleCacheCollection(pl)}
        onToggleTasteExclusion={(pl) => void handleToggleTasteExclusion(pl)}
        onCopyLink={(pl) => void handleCopyLink(pl)}
        onDelete={(pl) =>
          setDeleteTarget({ id: pl.id, title: pl.title, isAlbum: Boolean(pl.is_album) })
        }
      />

      {renameTarget && (
        <TextInputModal
          lang={lang}
          title={t(lang, "playlist.renamePrompt")}
          initial={renameTarget.title}
          confirmText={t(lang, "common.rename")}
          onSubmit={doRename}
          onClose={() => setRenameTarget(null)}
        />
      )}

      {descTarget && (
        <TextInputModal
          lang={lang}
          title={lang === "ru" ? "Описание плейлиста" : "Playlist description"}
          hint={lang === "ru" ? "Оставьте пустым, чтобы убрать описание" : "Leave empty to clear description"}
          placeholder={lang === "ru" ? "Например: вечерний чилл…" : "E.g. late night chill…"}
          initial={descTarget.description ?? ""}
          confirmText={t(lang, "common.save")}
          onSubmit={doEditDescription}
          onClose={() => setDescTarget(null)}
        />
      )}

      {coverTarget && (
        <PlaylistCoverModal
          lang={lang}
          playlistTitle={coverTarget.title}
          tracks={coverTarget.tracks}
          initialUrl={coverTarget.cover_url}
          onSave={doChangeCover}
          onClose={() => setCoverTarget(null)}
        />
      )}

      {deleteTarget && (
        <ConfirmModal
          lang={lang}
          title={
            deleteTarget.isAlbum
              ? lang === "ru"
                ? "Удалить альбом?"
                : "Remove album?"
              : lang === "ru"
                ? "Удалить плейлист?"
                : "Delete playlist?"
          }
          text={
            deleteTarget.isAlbum
              ? lang === "ru"
                ? `Удалить альбом «${deleteTarget.title}» из библиотеки?`
                : `Remove album "${deleteTarget.title}" from library?`
              : lang === "ru"
                ? `Удалить плейлист «${deleteTarget.title}»?`
                : `Delete playlist "${deleteTarget.title}"?`
          }
          confirmText={t(lang, "common.delete")}
          onConfirm={doDelete}
          onClose={() => setDeleteTarget(null)}
        />
      )}
    </div>
  );
}
