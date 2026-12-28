import { PageAmbientBackdrop } from "../components/PageAmbientBackdrop";
import { ThemeSlot } from "../themes/ThemeSlot";
import { useState, useRef, useEffect } from "react";

import { useEntryState, useLibrary, useNavigation, usePlaybackState, useSession, useToastActions } from "../store";
import { TrackRow } from "../components/TrackRow";
import { VirtualTrackList } from "../components/VirtualTrackList";
import { PlaylistCover } from "../components/PlaylistCover";
import { TextInputModal, ConfirmModal } from "../components/Modal";
import { PlaylistCoverModal } from "../components/PlaylistCoverModal";
import {
  trackKey,
  formatDuration,
  artistLabel,
  isAlbumCollection,
  buildCollectionPlaybackOptions,
} from "../lib/utils";
import { t } from "../i18n";
import type { TrackRef } from "../api/types";
import * as api from "../api/commands";

interface PlaylistDetailProps {
  playlistId: string;
}

type SortMode = "custom" | "title" | "artist" | "added";
type SortDir = "asc" | "desc";

export function PlaylistDetail({ playlistId }: PlaylistDetailProps) {
  const { player, nowPlaying, playTracks, smartShuffle } = usePlaybackState();
  const { libraryLoaded, playlists, cacheProgress, externalPlaylist } = useLibrary();
  const { lang, refresh } = useSession();
  const { navigateTo, goBack } = useNavigation();
  const { showToast } = useToastActions();
  const [sort, setSort] = useEntryState<SortMode>("sort", "custom");
  const [dir, setDir] = useEntryState<SortDir>("dir", "desc");
  const [sortDropdownOpen, setSortDropdownOpen] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const [addedTimes, setAddedTimes] = useState<Map<string, number>>(new Map());
  const [renameOpen, setRenameOpen] = useState(false);
  const [descOpen, setDescOpen] = useState(false);
  const [coverOpen, setCoverOpen] = useState(false);
  const [deleteOpen, setDeleteOpen] = useState(false);
  const [savingPlaylist, setSavingPlaylist] = useState(false);
  const [excludedPlaylists, setExcludedPlaylists] = useState<string[]>([]);
  const dragRef = useRef<{ from: number } | null>(null);
  const [dragOver, setDragOver] = useState<number | null>(null);

  useEffect(() => {
    void api.getExcludedRecommendationPlaylists().then(setExcludedPlaylists).catch(() => {});
  }, []);

  useEffect(() => {
    if (!sortDropdownOpen && !menuOpen) return;
    const close = () => {
      setSortDropdownOpen(false);
      setMenuOpen(false);
    };
    window.addEventListener("click", close);
    return () => window.removeEventListener("click", close);
  }, [sortDropdownOpen, menuOpen]);

  useEffect(() => {
    if (playlistId === "external") {
      setAddedTimes(new Map());
      return;
    }
    let cancelled = false;
    void (async () => {
      try {
        const times = await api.getPlaylistTrackTimes(playlistId);
        if (!cancelled) {
          setAddedTimes(new Map(times.map((t) => [t.key, t.timestamp_ms])));
        }
      } catch {
        // сортировка по дате просто не сработает
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [playlistId, refresh]);

  if (!libraryLoaded) return null;

  const inferPlaylistProvider = (tracks?: TrackRef[] | null, sourceUrl?: string | null): string | null => {
    const first = tracks?.[0]?.provider?.toLowerCase();
    if (first) {
      if (first === "you_tube_music") return "youtube_music";
      if (first === "yandex") return "yandex_music";
      if (first === "vk") return "vk_music";
      return first;
    }
    const u = (sourceUrl || "").toLowerCase();
    if (u.includes("yandex.")) return "yandex_music";
    if (u.includes("vk.com") || u.includes("vk.ru")) return "vk_music";
    if (u.includes("spotify")) return "spotify";
    if (u.includes("deezer")) return "deezer";
    if (u.includes("soundcloud")) return "soundcloud";
    if (u.includes("youtube") || u.includes("youtu.be")) return "youtube_music";
    return null;
  };

  const isExternal = playlistId === "external";
  const foundPlaylist = playlists.find((p) => {
    if (p.id === playlistId) return true;
    if (!isExternal || !externalPlaylist) return false;
    if (p.source_url && externalPlaylist.source_url) {
      return p.source_url === externalPlaylist.source_url;
    }
    if (externalPlaylist.id && p.id === externalPlaylist.id) {
      return true;
    }
    if (
      p.is_album &&
      externalPlaylist.is_album &&
      p.title.trim().toLowerCase() === externalPlaylist.title.trim().toLowerCase()
    ) {
      const pProv = inferPlaylistProvider(p.tracks, p.source_url);
      const extProv = inferPlaylistProvider(externalPlaylist.tracks, externalPlaylist.source_url);
      if (pProv && extProv && pProv !== extProv) {
        return false;
      }
      const pArtist = (p.artist_name || p.tracks?.[0]?.artists?.[0] || "").trim().toLowerCase();
      const extArtist = (externalPlaylist.artist_name || externalPlaylist.tracks?.[0]?.artists?.[0] || "").trim().toLowerCase();
      if (pArtist && extArtist && pArtist !== extArtist) {
        return false;
      }
      return Boolean(pProv && extProv);
    }
    return false;
  });
  const isSaved = Boolean(foundPlaylist);
  const playlist = foundPlaylist
    ? {
        ...foundPlaylist,
        artist_name: foundPlaylist.artist_name || (isExternal ? externalPlaylist?.artist_name : null) || null,
        author_url: foundPlaylist.author_url || (isExternal ? externalPlaylist?.author_url : null) || null,
        author_id: foundPlaylist.author_id || (isExternal ? externalPlaylist?.author_id : null) || null,
      }
    : isExternal
      ? externalPlaylist
      : null;
  if (!playlist) {
    return (
      <div className="view">
        <div className="empty">
          <div className="t1">{t(lang, "playlist.notFound1")}</div>
          <div className="t2">{t(lang, "playlist.notFound2")}</div>
        </div>
      </div>
    );
  }

  const isAlbum =
    isAlbumCollection(playlist) || Boolean(isExternal && externalPlaylist?.is_album);

  const nowKey = nowPlaying ? trackKey(nowPlaying) : null;
  const totalMs = playlist.tracks.reduce((sum, t) => sum + (t.duration_ms ?? 0), 0);

  const collectionPlaybackOpts = buildCollectionPlaybackOptions(playlist, {
    forceIsAlbum: isAlbum,
    isOwnedVesselPlaylist: isSaved,
  });

  const sortTracks = (tracks: TrackRef[]): TrackRef[] => {
    if (sort === "custom") return tracks;
    const origIndex = new Map<TrackRef, number>();
    for (let i = 0; i < tracks.length; i += 1) {
      origIndex.set(tracks[i], i);
    }
    const arr = [...tracks];
    const mult = dir === "asc" ? 1 : -1;
    arr.sort((a, b) => {
      switch (sort) {
        case "title":
          return a.title.localeCompare(b.title) * mult;
        case "artist":
          return artistLabel(a.artists).localeCompare(artistLabel(b.artists)) * mult;
        case "added": {
          const diff = (addedTimes.get(trackKey(a)) ?? 0) - (addedTimes.get(trackKey(b)) ?? 0);
          if (diff !== 0) return diff * mult;
          return (origIndex.get(a) ?? 0) - (origIndex.get(b) ?? 0);
        }
        default:
          return 0;
      }
    });
    return arr;
  };

  const visible = sortTracks(playlist.tracks);

  const playOne = (track: TrackRef) => {
    const idx = visible.findIndex((t) => trackKey(t) === trackKey(track));
    void playTracks(visible, idx < 0 ? 0 : idx, false, collectionPlaybackOpts);
  };

  const playAll = async () => {
    if (visible.length === 0) return;
    try {
      void playTracks(visible, 0, true, collectionPlaybackOpts);
    } catch (error) {
      showToast(String(error), true);
    }
  };

  const shufflePlay = async () => {
    if (visible.length === 0) return;
    if (!player?.shuffle && !smartShuffle) {
      try {
        await api.setShuffle(true);
      } catch {}
    }
    try {
      void playTracks(visible, Math.floor(Math.random() * visible.length), true, {
        preserveShuffle: true,
        ...collectionPlaybackOpts,
      });
    } catch (error) {
      showToast(String(error), true);
    }
  };

  const downloadAll = async () => {
    if (visible.length === 0 || cacheProgress) return;
    try {
      showToast(lang === "ru" ? "Запуск кэширования…" : "Starting caching…");
      const res = await api.downloadAllToCache(visible);
      if (res.downloaded === 0 && res.failed === 0) {
        showToast(
          lang === "ru"
            ? `Все треки уже в кэше (${res.skipped})`
            : `All tracks are already cached (${res.skipped})`,
          false,
          5000,
        );
      } else {
        const parts: string[] = [];
        if (res.downloaded > 0) {
          parts.push(lang === "ru" ? `Скачано: ${res.downloaded}` : `Downloaded: ${res.downloaded}`);
        }
        if (res.skipped > 0) {
          parts.push(lang === "ru" ? `в кэше: ${res.skipped}` : `already cached: ${res.skipped}`);
        }
        if (res.failed > 0) {
          parts.push(lang === "ru" ? `сбоев: ${res.failed}` : `failed: ${res.failed}`);
        }
        showToast(parts.join(" · "), res.failed > 0 && res.downloaded === 0, 5500);
      }
    } catch (error) {
      showToast(String(error), true);
    }
  };

  const removeAt = async (index: number) => {
    const playlistId = playlist.id;
    const removedTrack = playlist.tracks[index];
    const lengthBefore = playlist.tracks.length;
    try {
      await api.removeFromPlaylist(playlistId, index);
      await refresh();
    } catch (error) {
      showToast(String(error), true);
      return;
    }
    if (!removedTrack) return;
    showToast(lang === "ru" ? "Трек убран из плейлиста" : "Track removed from playlist", false, 6000, {
      label: lang === "ru" ? "Отменить" : "Undo",
      onClick: () => {
        void (async () => {
          try {
            // add_to_playlist добавляет в конец — затем возвращаем трек на прежнее место.
            const added = await api.addToPlaylist(playlistId, removedTrack);
            if (added) {
              const lastIndex = lengthBefore - 1;
              if (index < lastIndex) {
                await api.reorderPlaylist(playlistId, lastIndex, index);
              }
            }
            await refresh();
          } catch (error) {
            showToast(String(error), true);
          }
        })();
      },
    });
  };

  const rename = async (title: string) => {
    if (isAlbum) return;
    const name = title.trim();
    if (!name || name === playlist.title) {
      setRenameOpen(false);
      return;
    }
    try {
      await api.renamePlaylist(playlist.id, name);
      setRenameOpen(false);
      showToast(`${t(lang, "common.renamed")} ${name}`);
    } catch (error) {
      showToast(String(error), true);
    }
  };

  const changeDescription = async (desc: string) => {
    if (isAlbum) return;
    const trimmed = desc.trim();
    try {
      await api.setPlaylistDescription(playlist.id, trimmed);
      setDescOpen(false);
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

  const changeCover = async (value: string | null) => {
    if (isAlbum) return;
    try {
      const normalized = value?.trim() || null;
      await api.setPlaylistCover(playlist.id, normalized);
      setCoverOpen(false);
      showToast(normalized ? t(lang, "playlist.coverUpdated") : t(lang, "playlist.coverReset"));
    } catch (error) {
      showToast(String(error), true);
    }
  };

  const deletePl = async () => {
    try {
      await api.deletePlaylist(playlist.id);
      setDeleteOpen(false);
      navigateTo("playlists", { replace: true });
      showToast(`${t(lang, "common.deleted")} ${playlist.title}`);
    } catch (error) {
      showToast(String(error), true);
    }
  };

  const reorder = async (from: number, to: number) => {
    try {
      await api.reorderPlaylist(playlist.id, from, to);
    } catch (error) {
      showToast(String(error), true);
    }
  };

  const onRowMouseDown = (e: React.MouseEvent, i: number) => {
    if (isAlbum || sort !== "custom") return;
    if (e.button !== 0) return;
    dragRef.current = { from: i };
    setDragOver(i);
  };

  const onRowMouseEnter = (i: number) => {
    if (dragRef.current && dragOver !== i) setDragOver(i);
  };

  const onRowMouseUp = () => {
    const drag = dragRef.current;
    dragRef.current = null;
    if (isSaved && drag && dragOver != null && drag.from !== dragOver) {
      void reorder(drag.from, dragOver);
    }
    setDragOver(null);
  };

  const handleTogglePublic = async () => {
    if (!isSaved || isAlbum) return;
    const nextPublic = !Boolean(playlist.is_public);
    try {
      await api.setPlaylistPublic(playlist.id, nextPublic);
      setMenuOpen(false);
      showToast(
        nextPublic
          ? (lang === "ru" ? "Плейлист стал публичным и может попасть в Чарты" : "Playlist is now public and eligible for Charts")
          : (lang === "ru" ? "Плейлист скрыт из Чартов (приватный)" : "Playlist hidden from Charts (private)")
      );
    } catch (e) {
      showToast(String(e), true);
    }
  };

  const handleSaveToLibrary = async () => {
    if (!playlist || playlist._loading || savingPlaylist) return;
    setSavingPlaylist(true);
    try {
      const { _loading: _ignoreLoading, _loadToken: _ignoreToken, ...cleanPlaylist } = playlist;
      await api.saveImportedPlaylist({
        ...cleanPlaylist,
        is_album: isAlbum,
      });
      showToast(
        isAlbum
          ? (lang === "ru" ? "Альбом добавлен в медиатеку" : "Album saved to library")
          : (lang === "ru" ? "Плейлист добавлен в библиотеку" : "Playlist saved to library")
      );
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setSavingPlaylist(false);
    }
  };

  const sortOptions: { mode: SortMode; label: string }[] = [
    { mode: "custom", label: t(lang, "playlist.customOrder") },
    { mode: "title", label: t(lang, "playlist.titleSort") },
    { mode: "artist", label: t(lang, "playlist.artistSort") },
    { mode: "added", label: t(lang, "playlist.dateAdded") },
  ];

  const toggleSort = (mode: SortMode) => {
    if (sort === mode) {
      setDir((d) => (d === "asc" ? "desc" : "asc"));
    } else {
      setSort(mode);
      setDir(mode === "added" ? "desc" : "asc");
    }
  };

  const isExcludedFromTaste = excludedPlaylists.includes(playlist.id);

  const handleToggleTasteExclusion = async () => {
    try {
      const isNowExcluded = await api.togglePlaylistTasteExclusion(playlist.id);
      setExcludedPlaylists((prev) =>
        isNowExcluded ? [...prev, playlist.id] : prev.filter((id) => id !== playlist.id)
      );
      setMenuOpen(false);
      showToast(
        isNowExcluded
          ? (lang === "ru" ? "Плейлист исключён из анализа вкуса" : "Playlist excluded from taste profile")
          : (lang === "ru" ? "Плейлист снова учитывается в рекомендациях" : "Playlist included back into recommendations")
      );
    } catch (e) {
      showToast(String(e), true);
    }
  };

  return (
    <div className="view">
      <div style={{ marginBottom: 18 }}>
        <button className="btn-back-pill" onClick={goBack} title={t(lang, "common.back")}>
          {t(lang, "common.back")}
        </button>
      </div>
      <div className="page-panel">
        <PageAmbientBackdrop
          url={playlist.cover_url || playlist.tracks[0]?.artwork_url}
          className="page-ambient-collection"
        />
        <div className="page-panel-header">
          <div className="hero-ref">
            <div className="hero-ref-cover">
              <PlaylistCover tracks={playlist.tracks} coverUrl={playlist.cover_url} size={260} borderRadius={20} />
            </div>
            <div className="hero-ref-info">
              <ThemeSlot
                name="edition.head"
                kind={isAlbum ? "album" : "playlist"}
                id={playlist.source_url || playlist.id}
                title={playlist.title}
                tracks={playlist.tracks}
                description={playlist.description}
                createdAtMs={isSaved ? playlist.created_at_ms : undefined}
                updatedAtMs={isSaved ? playlist.updated_at_ms : undefined}
              />
              <div className="hero-ref-title" style={{ maxWidth: 650, wordBreak: "break-word" }}>
                {playlist.title}
              </div>
              <div className="hero-ref-subtitle">
                {isAlbum
                  ? (lang === "ru" ? "Альбом" : "Album")
                  : t(lang, "playlist.title")}
                {playlist.artist_name && (
                  <>
                    {" · "}
                    {!isAlbum && playlist.author_id ? (
                      <button
                        type="button"
                        className="hero-ref-author-link"
                        onClick={() => navigateTo("user-profile", { userId: playlist.author_id! })}
                        title={
                          lang === "ru"
                            ? `Открыть профиль ${playlist.artist_name}`
                            : `Open ${playlist.artist_name}'s profile`
                        }
                      >
                        {playlist.artist_name}
                      </button>
                    ) : (
                      <button
                        type="button"
                        className="hero-ref-author-link"
                        onClick={() => {
                          const prov = inferPlaylistProvider(playlist.tracks, playlist.source_url);
                          const targetName = playlist.artist_name!.trim().toLowerCase();
                          let matchedId: string | undefined;
                          for (const tr of playlist.tracks) {
                            const idx = tr.artists?.findIndex((a) => a.trim().toLowerCase() === targetName) ?? -1;
                            if (idx >= 0 && tr.artist_ids?.[idx]) {
                              matchedId = tr.artist_ids[idx] ?? undefined;
                              break;
                            }
                          }
                          navigateTo("artist", {
                            artist: playlist.artist_name!,
                            provider: prov && prov !== "local" ? prov : undefined,
                            artistId: matchedId,
                          });
                        }}
                        title={
                          lang === "ru"
                            ? `Открыть карточку ${playlist.artist_name}`
                            : `Open ${playlist.artist_name}`
                        }
                      >
                        {playlist.artist_name}
                      </button>
                    )}
                  </>
                )}
              </div>
              <div className="hero-ref-meta">
                {playlist._loading && playlist.tracks.length === 0 ? (
                  <span>{lang === "ru" ? "Загрузка треков…" : "Loading tracks…"}</span>
                ) : (
                  <>
                    <span>{playlist.tracks.length} {t(lang, "common.tracks")}</span>
                    <span>·</span>
                    <span>{formatDuration(totalMs)}</span>
                  </>
                )}
                {!isAlbum && isSaved && playlist.is_public && (
                  <>
                    <span>·</span>
                    <button
                      type="button"
                      className="playlist-meta-pill"
                      onClick={() => void handleTogglePublic()}
                      title={
                        lang === "ru"
                          ? "Публичный плейлист (участвует в Чартах). Нажмите, чтобы сделать приватным"
                          : "Public playlist (eligible for Charts). Click to make private"
                      }
                    >
                      <svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round">
                        <circle cx="12" cy="12" r="10" />
                        <line x1="2" y1="12" x2="22" y2="12" />
                        <path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z" />
                      </svg>
                      <span>{lang === "ru" ? "Публичный" : "Public"}</span>
                    </button>
                  </>
                )}
                {isExcludedFromTaste && (
                  <>
                    <span>·</span>
                    <button
                      type="button"
                      onClick={handleToggleTasteExclusion}
                      title={lang === "ru" ? "Нажмите, чтобы вернуть плейлист в рекомендации" : "Click to include back into recommendations"}
                      style={{
                        display: "inline-flex",
                        alignItems: "center",
                        gap: 5,
                        padding: "3px 9px",
                        borderRadius: "10px",
                        fontSize: 11,
                        fontWeight: 500,
                        background: "rgba(255, 100, 100, 0.12)",
                        color: "#ff7b72",
                        border: "none",
                        cursor: "pointer",
                      }}
                    >
                      <svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.5">
                        <circle cx="12" cy="12" r="10" />
                        <line x1="4.93" y1="4.93" x2="19.07" y2="19.07" />
                      </svg>
                      <span>{lang === "ru" ? "Исключён из вкуса" : "Excluded from taste"}</span>
                    </button>
                  </>
                )}
              </div>
              <div className="hero-ref-actions">
                <button className="btn-pill btn-pill-primary" onClick={playAll} disabled={Boolean(playlist._loading)}>
                  <svg width="12" height="12" viewBox="0 0 24 24" fill="currentColor"><polygon points="5 3 19 12 5 21 5 3"/></svg>
                  <span>{t(lang, "playlist.play")}</span>
                </button>
                {!isAlbum && (
                  <button className="btn-pill" onClick={shufflePlay} disabled={Boolean(playlist._loading)}>
                    <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round"><polyline points="16 3 21 3 21 8"/><line x1="4" y1="20" x2="21" y2="3"/><polyline points="21 16 21 21 16 21"/><line x1="15" y1="15" x2="21" y2="21"/><line x1="4" y1="4" x2="9" y2="9"/></svg>
                    <span>{t(lang, "favorites.shuffle")}</span>
                  </button>
                )}
                {!isSaved ? (
                  <button className="btn-pill" onClick={handleSaveToLibrary} disabled={savingPlaylist || Boolean(playlist._loading)}>
                    <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round">
                      <path d="M12 5v14M5 12h14" />
                    </svg>
                    <span>{savingPlaylist ? (lang === "ru" ? "Добавление…" : "Adding…") : isAlbum ? (lang === "ru" ? "Добавить в медиатеку" : "Add to library") : (lang === "ru" ? "Добавить в плейлисты" : "Save to library")}</span>
                  </button>
                ) : (
                  <button
                    className="btn-pill"
                    style={{
                      cursor: "default",
                      opacity: 0.9,
                      color: "var(--text)",
                    }}
                    title={isAlbum ? (lang === "ru" ? "Альбом уже в медиатеке" : "Album in library") : (lang === "ru" ? "Плейлист уже в медиатеке" : "Playlist in library")}
                  >
                    <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round">
                      <polyline points="20 6 9 17 4 12" />
                    </svg>
                    <span>{lang === "ru" ? "В медиатеке" : "In library"}</span>
                  </button>
                )}
                <button
                  className="btn-pill"
                  onClick={downloadAll}
                  disabled={Boolean(cacheProgress) || Boolean(playlist._loading)}
                >
                  <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="7 10 12 15 17 10"/><line x1="12" y1="15" x2="12" y2="3"/></svg>
                  <span>
                    {cacheProgress
                      ? (lang === "ru"
                          ? `Кэширование ${cacheProgress.completed}/${cacheProgress.total}…`
                          : `Caching ${cacheProgress.completed}/${cacheProgress.total}…`)
                      : t(lang, "playlist.cache")}
                  </span>
                </button>
                <div className="sort-dropdown-wrap" onClick={(e) => e.stopPropagation()}>
                  <button
                    className={`btn-pill ${sort !== "custom" ? "btn-pill-active" : ""}`}
                    onClick={() => setSortDropdownOpen((v) => !v)}
                  >
                    <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round"><path d="M7 15l5 5 5-5M7 9l5-5 5 5"/></svg>
                    <span>
                      {sort === "custom"
                        ? (lang === "ru" ? "Сортировка" : "Sort")
                        : (sortOptions.find((o) => o.mode === sort)?.label ?? "")}
                      {sort !== "custom" && (dir === "asc" ? " ↑" : " ↓")}
                    </span>
                    <span style={{ fontSize: 9, opacity: 0.7, marginLeft: 2 }}>▾</span>
                  </button>
                  {sortDropdownOpen && (
                    <div className="sort-dropdown-menu">
                      {sortOptions.map((opt) => (
                        <div
                          key={opt.mode}
                          className={`sort-dropdown-item ${sort === opt.mode ? "active" : ""}`}
                          onClick={() => {
                            toggleSort(opt.mode);
                            setSortDropdownOpen(false);
                          }}
                        >
                          <span>{opt.label}</span>
                          {sort === opt.mode && opt.mode !== "custom" && (
                            <span className="sort-dropdown-badge">
                              {dir === "asc" ? "↑" : "↓"}
                            </span>
                          )}
                        </div>
                      ))}
                    </div>
                  )}
                </div>
                {isSaved && (
                  <div className="sort-dropdown-wrap" onClick={(e) => e.stopPropagation()}>
                    <button
                      className="btn-pill btn-pill-ghost btn-pill-icon"
                      onClick={() => setMenuOpen((v) => !v)}
                      title={t(lang, "trackrow.more")}
                    >
                      <svg width="13" height="13" viewBox="0 0 24 24" fill="currentColor">
                        <circle cx="5" cy="12" r="2" />
                        <circle cx="12" cy="12" r="2" />
                        <circle cx="19" cy="12" r="2" />
                      </svg>
                    </button>
                    {menuOpen && (
                      <div className="sort-dropdown-menu" style={{ minWidth: 190 }}>
                        {!isAlbum && (
                          <>
                            <div
                              className="sort-dropdown-item"
                              onClick={() => { setMenuOpen(false); setRenameOpen(true); }}
                            >
                              {t(lang, "playlist.rename")}
                            </div>
                            <div
                              className="sort-dropdown-item"
                              onClick={() => { setMenuOpen(false); setDescOpen(true); }}
                            >
                              {lang === "ru" ? "Изменить описание" : "Edit description"}
                            </div>
                            <div
                              className="sort-dropdown-item"
                              onClick={() => { setMenuOpen(false); setCoverOpen(true); }}
                            >
                              {t(lang, "playlist.cover")}
                            </div>
                            <div
                              className="sort-dropdown-item"
                              onClick={() => void handleTogglePublic()}
                            >
                              {playlist.is_public
                                ? (lang === "ru" ? "✓ Публичный (в Чартах)" : "✓ Public (in Charts)")
                                : (lang === "ru" ? "Сделать публичным (Чарты)" : "Make public (Charts)")}
                            </div>
                          </>
                        )}
                        <div
                          className="sort-dropdown-item"
                          onClick={handleToggleTasteExclusion}
                        >
                          {isExcludedFromTaste
                            ? (lang === "ru" ? "✓ Учитывать во вкусе" : "✓ Include in recommendations")
                            : (lang === "ru" ? "Исключить из моего вкуса" : "Exclude from taste profile")}
                        </div>
                        <div
                          className="sort-dropdown-item"
                          style={{ color: "var(--red)" }}
                          onClick={() => { setMenuOpen(false); setDeleteOpen(true); }}
                        >
                          {isAlbum
                            ? (lang === "ru" ? "Удалить из библиотеки" : "Remove from library")
                            : t(lang, "playlist.delete")}
                        </div>
                      </div>
                    )}
                  </div>
                )}
              </div>
            </div>
          </div>
        </div>
        <div className="page-panel-body">
          {playlist._loading && playlist.tracks.length === 0 ? (
            <div className="tracklist">
              {Array.from({ length: 6 }).map((_, idx) => (
                <div key={idx} className="skel" style={{ height: 56, marginBottom: 6, borderRadius: 10 }} />
              ))}
            </div>
          ) : playlist.tracks.length === 0 ? (
            <div className="empty">
              <div className="t1">{t(lang, "playlist.empty1")}</div>
              <div className="t2">{t(lang, "playlist.empty2")}</div>
            </div>
          ) : (
            <VirtualTrackList
              items={visible}
              onMouseUp={onRowMouseUp}
              onMouseLeave={() => {
                dragRef.current = null;
                setDragOver(null);
              }}
              renderItem={(track, i) => {
                const origIdx = sort === "custom" ? i : playlist.tracks.indexOf(track);
                return (
                  <div
                    key={trackKey(track) + i}
                    onMouseDown={(e) => onRowMouseDown(e, i)}
                    onMouseEnter={() => onRowMouseEnter(i)}
                    style={{
                      ...(sort === "custom" && isSaved && !isAlbum ? { cursor: "grab", userSelect: "none" } : {}),
                      ...(dragOver === i && dragRef.current
                        ? { boxShadow: "inset 0 2px 0 0 var(--text)" }
                        : {}),
                    }}
                  >
                    <TrackRow
                      track={track}
                      index={i}
                      nowKey={nowKey}
                      onPlay={playOne}
                      onArtistClick={(name, provider, artistId) => navigateTo("artist", { artist: name, provider, artistId: artistId ?? undefined })}
                      onRemove={isSaved && !isAlbum && origIdx >= 0 ? () => removeAt(origIdx) : undefined}
                    />
                  </div>
                );
              }}
            />
          )}
        </div>
      </div>

      {renameOpen && !isAlbum && (
        <TextInputModal
          lang={lang}
          title={t(lang, "playlist.renamePrompt")}
          initial={playlist.title}
          confirmText={t(lang, "common.rename")}
          onSubmit={rename}
          onClose={() => setRenameOpen(false)}
        />
      )}

      {descOpen && !isAlbum && (
        <TextInputModal
          lang={lang}
          title={lang === "ru" ? "Описание плейлиста" : "Playlist description"}
          hint={lang === "ru" ? "Оставьте пустым, чтобы убрать описание" : "Leave empty to clear description"}
          placeholder={lang === "ru" ? "Например: вечерний чилл…" : "E.g. late night chill…"}
          initial={playlist.description ?? ""}
          confirmText={t(lang, "common.save")}
          onSubmit={changeDescription}
          onClose={() => setDescOpen(false)}
        />
      )}

      {coverOpen && !isAlbum && (
        <PlaylistCoverModal
          lang={lang}
          playlistTitle={playlist.title}
          tracks={playlist.tracks}
          initialUrl={playlist.cover_url}
          onSave={changeCover}
          onClose={() => setCoverOpen(false)}
        />
      )}

      {deleteOpen && (
        <ConfirmModal
          lang={lang}
          title={
            isAlbum
              ? lang === "ru"
                ? "Удалить альбом?"
                : "Remove album?"
              : lang === "ru"
                ? "Удалить плейлист?"
                : "Delete playlist?"
          }
          text={
            isAlbum
              ? lang === "ru"
                ? `Удалить альбом «${playlist.title}» из библиотеки?`
                : `Remove album "${playlist.title}" from library?`
              : lang === "ru"
                ? `Удалить плейлист «${playlist.title}»?`
                : `Delete playlist "${playlist.title}"?`
          }
          confirmText={t(lang, "common.delete")}
          onConfirm={deletePl}
          onClose={() => setDeleteOpen(false)}
        />
      )}
    </div>
  );
}