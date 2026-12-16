import { useState, useEffect, useRef } from "react";
import { useApp, type NavigationStore } from "../../store";
import { Artwork } from "../../components/Artwork";
import { buildCollectionPlaybackOptions, cleanAlbumTitle } from "../../lib/utils";
import { isCacheableExploreResult } from "../../lib/homeCacheGuard";
import * as api from "../../api/commands";
import type { CollectionItem, Playlist, TrackRef } from "../../api/types";
import type { Lang } from "../../i18n";
import { ScrollableCardRow, globalArtistAvatars } from "./HomeHelpers";

interface ExploreAlbumItem extends Partial<CollectionItem> {
  title: string;
  cover_url?: string | null;
  coverUrl?: string | null;
  artist?: string | null;
  artist_name?: string | null;
  author?: string | null;
  tracks?: TrackRef[];
  track?: TrackRef;
}

interface ExploreArtistItem {
  name: string;
  provider?: string;
  avatarUrl?: string | null;
  weight?: number;
}

const EXPLORE_STORAGE_KEY = "vessel_home_explore_v1";
const EXPLORE_TTL_MS = 4 * 60 * 60 * 1000;

let cachedExploreAlbums: ExploreAlbumItem[] | null = null;
let cachedExploreArtists: ExploreArtistItem[] | null = null;
let cachedExploreProvidersKey: string | null = null;
let cachedExploreAccountKey: string | null = null;

function readPersistedExplore(
  accountKey: string,
  providersKey: string,
): { albums: ExploreAlbumItem[]; artists: ExploreArtistItem[] } | null {
  try {
    const raw = localStorage.getItem(EXPLORE_STORAGE_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw);
    if (
      !parsed ||
      parsed.accountKey !== accountKey ||
      parsed.providersKey !== providersKey ||
      !Array.isArray(parsed.albums) ||
      !Array.isArray(parsed.artists) ||
      !isCacheableExploreResult(parsed.albums, parsed.artists, false) ||
      typeof parsed.ts !== "number" ||
      Date.now() - parsed.ts > EXPLORE_TTL_MS
    ) {
      return null;
    }
    return { albums: parsed.albums, artists: parsed.artists };
  } catch {
    return null;
  }
}

function writePersistedExplore(
  accountKey: string,
  providersKey: string,
  albums: ExploreAlbumItem[],
  artists: ExploreArtistItem[],
) {
  try {
    localStorage.setItem(
      EXPLORE_STORAGE_KEY,
      JSON.stringify({ accountKey, providersKey, albums, artists, ts: Date.now() })
    );
  } catch {}
}

export function clearExploreCache() {
  cachedExploreAlbums = null;
  cachedExploreArtists = null;
  cachedExploreProvidersKey = null;
  cachedExploreAccountKey = null;
  try {
    localStorage.removeItem(EXPLORE_STORAGE_KEY);
  } catch {}
}

export function ExploreBlockContent({
  nowKey: _nowKey,
  isLive: _isLive,
  navigateTo,
  lang,
}: {
  nowKey: string | null;
  isLive: boolean;
  navigateTo: NavigationStore["navigateTo"];
  lang: Lang;
}) {
  const { state, playTracks, showToast, setExternalPlaylist } = useApp();
  const isOffline = Boolean(state?.server_offline);
  const [realAlbums, setRealAlbums] = useState<ExploreAlbumItem[]>(() => cachedExploreAlbums || []);
  const [artistsQuadrant, setArtistsQuadrant] = useState<ExploreArtistItem[]>(() => cachedExploreArtists || []);
  const [artistAvatars] = useState<Record<string, string>>(() => ({ ...globalArtistAvatars }));
  const [loadingExplore, setLoadingExplore] = useState(() => !cachedExploreAlbums && !cachedExploreArtists);
  const [providers, setProviders] = useState<string | null>(() => cachedExploreProvidersKey);
  const [reloadTick, setReloadTick] = useState(0);
  const inFlightRef = useRef(false);
  const accountKey =
    state?.account_state?.kind === "authenticated"
      ? state.account_state.user_id
      : state?.account_state?.kind || "signed_out";

  useEffect(() => {
    let cancelled = false;
    void api
      .getRecommendationProviders()
      .then((p) => {
        if (!cancelled) setProviders(p || "all");
      })
      .catch(() => {
        if (!cancelled) setProviders("all");
      });

    const onProvidersChanged = (e: Event) => {
      const detail = (e as CustomEvent<string | undefined>).detail;
      clearExploreCache();
      setRealAlbums([]);
      setArtistsQuadrant([]);
      setLoadingExplore(true);
      setProviders(detail || "all");
    };
    const onAccountChanged = () => {
      clearExploreCache();
      setRealAlbums([]);
      setArtistsQuadrant([]);
      setLoadingExplore(false);
    };
    const onServerReconnected = () => {
      clearExploreCache();
      setRealAlbums([]);
      setArtistsQuadrant([]);
      setLoadingExplore(true);
      setReloadTick((t) => t + 1);
    };
    window.addEventListener("vessel:providers-changed", onProvidersChanged);
    window.addEventListener("vessel:account-changed", onAccountChanged);
    window.addEventListener("vessel:server-reconnected", onServerReconnected);

    return () => {
      cancelled = true;
      window.removeEventListener("vessel:providers-changed", onProvidersChanged);
      window.removeEventListener("vessel:account-changed", onAccountChanged);
      window.removeEventListener("vessel:server-reconnected", onServerReconnected);
    };
  }, []);

  useEffect(() => {
    if (providers === null) return;
    let cancelled = false;
    const providersChanged = cachedExploreProvidersKey !== null && cachedExploreProvidersKey !== providers;
    const accountChanged = cachedExploreAccountKey !== null && cachedExploreAccountKey !== accountKey;
    if (providersChanged || accountChanged) {
      cachedExploreAlbums = null;
      cachedExploreArtists = null;
      cachedExploreProvidersKey = null;
      cachedExploreAccountKey = null;
    }
    if (cachedExploreAlbums && cachedExploreArtists && !providersChanged && !accountChanged) {
      setRealAlbums(cachedExploreAlbums);
      setArtistsQuadrant(cachedExploreArtists);
      setLoadingExplore(false);
      return;
    }

    const persisted = readPersistedExplore(accountKey, providers);
    if (persisted) {
      cachedExploreAlbums = persisted.albums;
      cachedExploreArtists = persisted.artists;
      cachedExploreProvidersKey = providers;
      cachedExploreAccountKey = accountKey;
      setRealAlbums(persisted.albums);
      setArtistsQuadrant(persisted.artists);
      setLoadingExplore(false);
      return;
    }

    if (isOffline) {
      setLoadingExplore(false);
      return;
    }

    if (inFlightRef.current) return;

    inFlightRef.current = true;
    setLoadingExplore(true);

    void (async () => {
      try {
        const content = await api.getExploreContent(providersChanged, providers || undefined);
        if (!cancelled) {
          const nextAlbums = content.albums && content.albums.length > 0 ? content.albums : [];
          const nextArtists =
            content.artists && content.artists.length > 0
              ? content.artists.map((item) => ({
                  name: item.title,
                  provider: item.provider,
                  avatarUrl: item.artwork_url,
                  weight: 1,
                }))
              : [];
          setRealAlbums(nextAlbums);
          setArtistsQuadrant(nextArtists);
          if (isCacheableExploreResult(nextAlbums, nextArtists, isOffline)) {
            cachedExploreAlbums = nextAlbums;
            cachedExploreArtists = nextArtists;
            cachedExploreProvidersKey = providers;
            cachedExploreAccountKey = accountKey;
            writePersistedExplore(accountKey, providers, nextAlbums, nextArtists);
          }
        }
      } catch (e) {
        console.warn("Explore content error:", e);
      } finally {
        inFlightRef.current = false;
        if (!cancelled) {
          setLoadingExplore(false);
        }
      }
    })();

    return () => {
      cancelled = true;
      inFlightRef.current = false;
    };
  }, [providers, accountKey, isOffline, reloadTick]);

  const handlePlayRealAlbum = async (alb: ExploreAlbumItem) => {
    try {
      const albumCover = alb.cover_url || alb.artwork_url || alb.coverUrl || null;
      const albumAuthor = alb.artist || alb.artist_name || null;
      if (alb.tracks && alb.tracks.length > 0) {
        const opts = buildCollectionPlaybackOptions(
          {
            title: alb.title || "",
            source_url: alb.web_url || null,
            cover_url: albumCover,
            artist_name: albumAuthor,
            tracks: alb.tracks,
            is_album: true,
          },
          { forceIsAlbum: true },
        );
        await playTracks(alb.tracks, 0, true, opts);
        return;
      }
      if (alb.web_url) {
        showToast(lang === "ru" ? "Загрузка…" : "Loading…", false, 1500);
        let pl = null;
        try {
          pl = await api.previewPlaylistUrl(alb.web_url);
        } catch {
          await new Promise((r) => setTimeout(r, 700));
          try {
            pl = await api.previewPlaylistUrl(alb.web_url);
          } catch {}
        }
        if (pl && pl.tracks && pl.tracks.length > 0) {
          const opts = buildCollectionPlaybackOptions(
            {
              ...pl,
              cover_url: pl.cover_url || albumCover,
              artist_name: pl.artist_name || albumAuthor,
              is_album: true,
            },
            { forceIsAlbum: true },
          );
          await playTracks(pl.tracks, 0, true, opts);
          return;
        }
      }
      if (alb.track) {
        const opts = buildCollectionPlaybackOptions(
          {
            title: alb.title || alb.track.album_title || "",
            source_url: alb.web_url || null,
            cover_url: albumCover || alb.track.artwork_url || null,
            artist_name: albumAuthor,
            tracks: [alb.track],
            is_album: true,
          },
          { forceIsAlbum: true },
        );
        await playTracks([alb.track], 0, true, opts);
        return;
      }
      showToast(lang === "ru" ? "Альбом пуст" : "Album is empty", true);
    } catch (e) {
      showToast(String(e), true);
    }
  };

  const makeExternalAlbumPlaylist = (
    alb: ExploreAlbumItem,
    tracks: TrackRef[],
    coverUrl: string | null,
    sourceUrl: string | null,
  ): Playlist => {
    const now = Date.now();
    const isUuid = typeof alb.id === "string" && /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(alb.id);
    const id = isUuid && alb.id
      ? alb.id
      : (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
          ? crypto.randomUUID()
          : "00000000-0000-4000-8000-000000000000");
    return {
      id,
      title: alb.title || "",
      description: "",
      tracks,
      created_at_ms: now,
      updated_at_ms: now,
      cover_url: coverUrl,
      source_url: sourceUrl,
      is_album: true,
      artist_name: alb.artist || alb.artist_name || tracks[0]?.artists?.[0] || null,
    };
  };

  const handleOpenRealAlbum = async (alb: ExploreAlbumItem) => {
    try {
      if (alb.tracks && alb.tracks.length > 0) {
        const pl = makeExternalAlbumPlaylist(
          alb,
          alb.tracks,
          alb.cover_url || alb.artwork_url || alb.coverUrl || null,
          alb.web_url || null,
        );
        setExternalPlaylist(pl);
        navigateTo("playlist", { playlistId: "external" });
        return;
      }
      if (alb.web_url) {
        showToast(lang === "ru" ? "Загрузка альбома…" : "Loading album…", false, 2000);
        let pl = null;
        try {
          pl = await api.previewPlaylistUrl(alb.web_url);
        } catch {
          await new Promise((r) => setTimeout(r, 700));
          try {
            pl = await api.previewPlaylistUrl(alb.web_url);
          } catch {}
        }
        if (pl) {
          setExternalPlaylist({
            ...pl,
            is_album: true,
            artist_name: pl.artist_name || alb.artist || pl.tracks?.[0]?.artists?.[0] || null,
          });
          navigateTo("playlist", { playlistId: "external" });
          return;
        }
      }
      // Dynamic fallback for album tracks
      try {
        const searchRes = await api.search(`${alb.title}`, undefined);
        const tracks = (searchRes?.tracks || []).filter((t: TrackRef) =>
          alb.provider ? t.provider === alb.provider : true
        );
        if (tracks.length > 0) {
          const pl = makeExternalAlbumPlaylist(
            alb,
            tracks.slice(0, 30),
            alb.cover_url || alb.artwork_url || alb.coverUrl || tracks[0]?.artwork_url || null,
            alb.web_url || null,
          );
          setExternalPlaylist(pl);
          navigateTo("playlist", { playlistId: "external" });
          return;
        }
      } catch {}

      if (alb.track) {
        const pl = makeExternalAlbumPlaylist(
          alb,
          [alb.track],
          alb.cover_url || alb.artwork_url || alb.coverUrl || null,
          null,
        );
        setExternalPlaylist(pl);
        navigateTo("playlist", { playlistId: "external" });
        return;
      }
      showToast(lang === "ru" ? "Не удалось открыть альбом" : "Failed to open album", true);
    } catch (e) {
      showToast(String(e), true);
    }
  };

  const totalPlaylistTracks = state?.playlists?.reduce((acc, p) => acc + (p.tracks?.length || 0), 0) ?? 0;
  const hasTasteProfile = (state?.library?.length ?? 0) > 0 || totalPlaylistTracks > 0;

  if (!hasTasteProfile) {
    return (
      <div className="section home-explore-section">
        <div className="home-section-head">
          <div className="home-section-title-wrap">
            <span className="home-section-title">{lang === "ru" ? "Возможно, вам понравится" : "You Might Like"}</span>
          </div>
        </div>
        <div className="home-rec-empty">
          <div className="home-rec-empty-title">
            {lang === "ru"
              ? "Добавьте треки в Избранное или создайте плейлист, чтобы мы могли подобрать рекомендации"
              : "Add tracks to Favorites or create a playlist so we can generate recommendations"}
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="section home-explore-section">
      <div className="home-section-head">
        <div className="home-section-title-wrap">
          <span className="home-section-title">{lang === "ru" ? "Возможно, вам понравится" : "You Might Like"}</span>
        </div>
      </div>

      {!loadingExplore && isOffline && artistsQuadrant.length === 0 && realAlbums.length === 0 ? (
        <div className="vessel-offline-banner">
          <div className="vessel-offline-banner-text">
            <div className="vessel-offline-banner-title">
              {lang === "ru"
                ? "Подборка «Возможно, вам понравится» недоступна офлайн"
                : "You Might Like is unavailable offline"}
            </div>
            <div className="vessel-offline-banner-sub">
              {lang === "ru"
                ? "Нет подключения к серверу Vessel — исполнители и альбомы появятся после восстановления связи."
                : "No connection to Vessel Server — artists and albums will load once reconnected."}
            </div>
          </div>
        </div>
      ) : (
        <div className="home-explore-grid">
          {/* ROW 1: ИСПОЛНИТЕЛИ (ровно 12, во всю ширину страницы) */}
          <div className="home-explore-quadrant">
            <div className="home-explore-qtitle">{lang === "ru" ? "Исполнители" : "Artists"}</div>
            <ScrollableCardRow className="home-explore-row" hasMore={false}>
              {loadingExplore && artistsQuadrant.length === 0 ? (
                Array.from({ length: 6 }).map((_, i) => (
                  <div key={`skel-art-${i}`} className="home-explore-skeleton-card">
                    <div className="home-explore-skeleton-cover circle" />
                    <div className="home-skeleton-title" style={{ margin: "6px auto 0", width: "65%" }} />
                  </div>
                ))
              ) : artistsQuadrant.length === 0 ? (
                <div className="home-empty-notice" style={{ padding: "16px 0", color: "var(--text3)", fontSize: "13px" }}>
                  {isOffline
                    ? (lang === "ru" ? "Недоступно в офлайн-режиме" : "Unavailable offline")
                    : (lang === "ru" ? "Добавьте больше исполнителей в медиатеку" : "Add more artists to your library")}
                </div>
              ) : (
                artistsQuadrant.map((art, i) => (
                  <div
                    key={art.name + i}
                    className="home-artist-card"
                    onClick={() => navigateTo("artist", { artist: art.name, provider: art.provider })}
                  >
                    <div className="home-artist-avatar-wrap">
                      <Artwork
                        url={artistAvatars[art.name.toLowerCase().trim()] || globalArtistAvatars[art.name.toLowerCase().trim()] || art.avatarUrl}
                        alt={art.name}
                        seed={i + 10}
                        className="home-artist-avatar-img"
                      />
                    </div>
                    <div className="home-artist-name">{art.name}</div>
                    <div className="home-artist-sub">{lang === "ru" ? "Исполнитель" : "Artist"}</div>
                  </div>
                ))
              )}
            </ScrollableCardRow>
          </div>

          {/* ROW 2: АЛЬБОМЫ (ровно 12, во всю ширину страницы) */}
          <div className="home-explore-quadrant">
            <div className="home-explore-qtitle">{lang === "ru" ? "Альбомы" : "Albums"}</div>
            <ScrollableCardRow className="home-explore-row" hasMore={false}>
              {loadingExplore && realAlbums.length === 0 ? (
                Array.from({ length: 6 }).map((_, i) => (
                  <div key={`skel-alb-${i}`} className="home-explore-skeleton-card">
                    <div className="home-explore-skeleton-cover" />
                    <div className="home-skeleton-title" />
                    <div className="home-skeleton-sub" />
                  </div>
                ))
              ) : realAlbums.length === 0 ? (
                <div className="home-empty-notice" style={{ padding: "16px 0", color: "var(--text3)", fontSize: "13px" }}>
                  {isOffline
                    ? (lang === "ru" ? "Недоступно в офлайн-режиме" : "Unavailable offline")
                    : (lang === "ru" ? "Добавьте альбомы в медиатеку" : "Add albums to your library")}
                </div>
              ) : (
                realAlbums.slice(0, 12).map((alb, i) => {
                  const author = alb.subtitle || alb.author || alb.artist || (lang === "ru" ? "Альбом" : "Album");
                  const title = cleanAlbumTitle(alb.title, author);
                  return (
                    <div
                      key={alb.id || alb.web_url || i}
                      className="home-explore-card"
                      onClick={() => handleOpenRealAlbum(alb)}
                      title={`${title} — ${author}`}
                    >
                      <div className="home-explore-card-cover">
                        <Artwork url={alb.cover_url || alb.artwork_url || alb.coverUrl} alt={title} seed={i + 20} className="home-explore-card-img" />
                        <div className="home-rec-play-overlay">
                          <button
                            type="button"
                            className="home-rec-play-btn"
                            onClick={(e) => {
                              e.stopPropagation();
                              handlePlayRealAlbum(alb);
                            }}
                          >
                            <svg width="18" height="18" viewBox="0 0 24 24" fill="#000000" style={{ marginLeft: "2px" }}>
                              <polygon points="6,4 20,12 6,20" />
                            </svg>
                          </button>
                        </div>
                      </div>
                      <div className="home-explore-card-title">{title}</div>
                      <div className="home-explore-card-sub">{author}</div>
                    </div>
                  );
                })
              )}
            </ScrollableCardRow>
          </div>
        </div>
      )}
    </div>
  );
}
