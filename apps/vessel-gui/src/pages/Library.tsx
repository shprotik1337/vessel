import { useEffect, useMemo, useState } from "react";
import { PageAmbientBackdrop } from "../components/PageAmbientBackdrop";
import { useEntryState, useLibrary, useNavigation, usePlaybackState, useSession, useToastActions } from "../store";
import {
  CollectionContextMenu,
  type CollectionMenuTarget,
} from "../components/CollectionContextMenu";
import { CreateOrImportPlaylistModal } from "../components/CreateOrImportPlaylistModal";
import { ThemeSlot } from "../themes/ThemeSlot";
import { buildCollectionPlaybackOptions } from "../lib/utils";
import { STORAGE_KEYS } from "../lib/storageKeys";
import { t } from "../i18n";
import * as api from "../api/commands";
import type { FollowedArtist, Playlist } from "../api/types";
import {
  buildLibrarySystemCards,
  LibraryPlaylistsSection,
} from "./library/LibraryPlaylistsSection";
import { LibraryAlbumsSection } from "./library/LibraryAlbumsSection";
import { LibraryArtistsSection } from "./library/LibraryArtistsSection";
import { LibraryModals, type LibraryDeleteTarget } from "./library/LibraryModals";

type LibraryTab = "all" | "playlists" | "albums" | "artists";
type ViewMode = "grid" | "list";

export function Library() {
  const { player, playTracks, smartShuffle } = usePlaybackState();
  const { libraryLoaded, library, playlists, cacheProgress } = useLibrary();
  const { accountState, lang } = useSession();
  const { navigateTo } = useNavigation();
  const { showToast } = useToastActions();
  const [activeTab, setActiveTab] = useEntryState<LibraryTab>("tab", "all");
  const [viewMode, setViewMode] = useState<ViewMode>(() => {
    try {
      return (localStorage.getItem(STORAGE_KEYS.LIBRARY_VIEW_MODE) as ViewMode) || "grid";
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
  const [deleteTarget, setDeleteTarget] = useState<LibraryDeleteTarget | null>(null);

  const selectViewMode = (next: ViewMode) => {
    setViewMode(next);
    try {
      localStorage.setItem(STORAGE_KEYS.LIBRARY_VIEW_MODE, next);
    } catch {}
  };

  const accountKey =
    accountState?.kind === "authenticated"
      ? accountState.user_id
      : accountState?.kind ?? "signed_out";
  const playlistsCount = playlists.length;

  // Загружаем подписки, скачанные и локальные файлы при смене аккаунта (без лишних IPC при каждом лайке)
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

    return () => {
      active = false;
    };
  }, [accountKey]);

  useEffect(() => {
    let active = true;
    void api
      .getExcludedRecommendationPlaylists()
      .then((ids) => {
        if (active) setExcludedPlaylists(ids);
      })
      .catch(() => {});

    return () => {
      active = false;
    };
  }, [accountKey, playlistsCount]);

  const userPlaylists = useMemo(() => playlists.filter((p) => !p.is_album), [playlists]);
  const savedAlbums = useMemo(() => playlists.filter((p) => Boolean(p.is_album)), [playlists]);

  if (!libraryLoaded) return null;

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
    void playTracks(
      pl.tracks,
      0,
      true,
      buildCollectionPlaybackOptions(pl, { isOwnedVesselPlaylist: true }),
    );
  };

  const handleShuffleCollection = async (pl: Playlist) => {
    if (pl.tracks.length === 0) return;
    if (!player?.shuffle && !smartShuffle) {
      await api.setShuffle(true).catch(() => {});
    }
    void playTracks(pl.tracks, Math.floor(Math.random() * pl.tracks.length), true, {
      preserveShuffle: true,
      ...buildCollectionPlaybackOptions(pl, { isOwnedVesselPlaylist: true }),
    });
  };

  const handleAddCollectionToQueue = async (pl: Playlist) => {
    if (pl.tracks.length === 0) return;
    try {
      for (const track of pl.tracks) {
        await api.addToQueue(track);
      }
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
    const first = pl.tracks[0];
    const provider = first?.provider;
    if (provider === "local") return;
    const matchIdx = first?.artists?.findIndex(
      (a) => a.trim().toLowerCase() === artist.toLowerCase(),
    );
    const artistId =
      matchIdx !== undefined && matchIdx >= 0 ? first?.artist_ids?.[matchIdx] ?? undefined : undefined;
    navigateTo("artist", { artist, provider, artistId });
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
          ? library
          : id === "downloads"
            ? await api.getDownloadedTracks()
            : await api.getLocalTracks();
      if (tracks.length === 0) return;
      if (shuffle && !player?.shuffle && !smartShuffle) {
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
      showToast(`${t(lang, "common.deleted")} ${deleteTarget.title}`);
      setDeleteTarget(null);
    } catch (error) {
      showToast(String(error), true);
    }
  };

  const systemCards = buildLibrarySystemCards(lang, {
    favorites: library.length,
    downloads: downloadedCount,
    local: localCount,
  });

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

  const renderPlaylists = (items: Playlist[], includeSystem: boolean) => (
    <LibraryPlaylistsSection
      viewMode={viewMode}
      items={items}
      includeSystem={includeSystem}
      systemCards={systemCards}
      lang={lang}
      onNavigate={navigateTo}
      onOpenSystemMenu={setCtxMenu}
      onOpenCollectionMenu={openCollectionMenu}
      onOpenCollectionMenuFromButton={openCollectionMenuFromButton}
    />
  );

  const renderAlbums = () => (
    <LibraryAlbumsSection
      viewMode={viewMode}
      savedAlbums={savedAlbums}
      lang={lang}
      onNavigate={navigateTo}
      onOpenCollectionMenu={openCollectionMenu}
      onOpenCollectionMenuFromButton={openCollectionMenuFromButton}
    />
  );

  const renderArtists = () => (
    <LibraryArtistsSection
      viewMode={viewMode}
      followedArtists={followedArtists}
      loadingArtists={loadingArtists}
      lang={lang}
      onNavigate={navigateTo}
      onUnfollowArtist={handleUnfollowArtist}
    />
  );

  const pageTitle = lang === "ru" ? "Библиотека" : "Library";

  return (
    <div className="view library-page">
      <PageAmbientBackdrop fallbackClass="page-ambient-glow-fav" />
      <div className="library-header">
        <h1 className="library-page-title">
          <ThemeSlot name="title" text={pageTitle} fallback={pageTitle} />
        </h1>
        <ThemeSlot
          name="library.summary"
          favorites={library}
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
              {renderPlaylists(userPlaylists, true)}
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

        {activeTab === "playlists" && renderPlaylists(userPlaylists, true)}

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

      <LibraryModals
        lang={lang}
        renameTarget={renameTarget}
        descTarget={descTarget}
        coverTarget={coverTarget}
        deleteTarget={deleteTarget}
        onRename={doRename}
        onCloseRename={() => setRenameTarget(null)}
        onEditDescription={doEditDescription}
        onCloseDescription={() => setDescTarget(null)}
        onChangeCover={doChangeCover}
        onCloseCover={() => setCoverTarget(null)}
        onDelete={doDelete}
        onCloseDelete={() => setDeleteTarget(null)}
      />
    </div>
  );
}
