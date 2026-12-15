import { useState, useEffect, useRef, useCallback } from "react";
import { useApp, semanticTrackKey } from "../../store";
import { Artwork } from "../../components/Artwork";
import { MiniContextMenu, type MiniContextMenuState } from "../../components/MiniContextMenu";
import { ThemeSlot } from "../../themes/ThemeSlot";
import {
  trackKey,
  filterValidArtists,
  parseActiveProviders,
  normalizeProvider,
  resolveArtworkUrl,
} from "../../lib/utils";
import type { TrackRef } from "../../api/types";
import { isCacheableHomeRecs } from "../../lib/homeCacheGuard";
import * as api from "../../api/commands";
import { ScrollableCardRow } from "./HomeHelpers";

const HOME_RECS_STORAGE_KEY = "vessel_home_recs_v1";
const HOME_RECS_TTL_MS = 4 * 60 * 60 * 1000;

let cachedHomeRecs: TrackRef[] | null = null;
let cachedHomeRecsProvidersKey: string | null = null;
let cachedHomeRecsAccountKey: string | null = null;

function readPersistedHomeRecs(accountKey: string, providersKey: string): TrackRef[] | null {
  try {
    const raw = localStorage.getItem(HOME_RECS_STORAGE_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw);
    if (
      !parsed ||
      parsed.accountKey !== accountKey ||
      parsed.providersKey !== providersKey ||
      !Array.isArray(parsed.tracks) ||
      !isCacheableHomeRecs(parsed.tracks, false) ||
      typeof parsed.ts !== "number" ||
      Date.now() - parsed.ts > HOME_RECS_TTL_MS
    ) {
      return null;
    }
    return parsed.tracks;
  } catch {
    return null;
  }
}

function writePersistedHomeRecs(accountKey: string, providersKey: string, tracks: TrackRef[]) {
  try {
    localStorage.setItem(
      HOME_RECS_STORAGE_KEY,
      JSON.stringify({ accountKey, providersKey, tracks, ts: Date.now() })
    );
  } catch {}
}

export function clearHomeRecsCache() {
  cachedHomeRecs = null;
  cachedHomeRecsProvidersKey = null;
  cachedHomeRecsAccountKey = null;
  try {
    localStorage.removeItem(HOME_RECS_STORAGE_KEY);
  } catch {}
}

export function getFirstHomeRecArtwork(): string | null {
  if (cachedHomeRecs && cachedHomeRecs.length > 0) {
    const withArt = cachedHomeRecs.find((t) => Boolean(t?.artwork_url));
    if (withArt?.artwork_url) return resolveArtworkUrl(withArt.artwork_url) ?? null;
  }
  return null;
}

export function RecommendationsBlockContent({
  nowKey,
  isLive,
  lang,
}: {
  nowKey: string | null;
  isLive: boolean;
  lang: any;
}) {
  const { state, playTracks, navigateTo } = useApp();
  const isOffline = Boolean(state?.server_offline);
  const [reloadTick, setReloadTick] = useState(0);
  const [recTracks, setRecTracks] = useState<TrackRef[]>(() => cachedHomeRecs ?? []);
  const [loading, setLoading] = useState(() => !cachedHomeRecs || cachedHomeRecs.length === 0);
  const [loadingMore, setLoadingMore] = useState(false);
  const [menu, setMenu] = useState<MiniContextMenuState | null>(null);
  const loadingRef = useRef(false);
  const reqIdRef = useRef(0);
  const [providers, setProviders] = useState<string | null>(() => cachedHomeRecsProvidersKey);
  const [excludedPlaylists, setExcludedPlaylists] = useState<string[]>([]);

  useEffect(() => {
    const onReconnected = () => {
      clearHomeRecsCache();
      setRecTracks([]);
      setLoading(true);
      loadingRef.current = false;
      setReloadTick((t) => t + 1);
    };
    window.addEventListener("vessel:server-reconnected", onReconnected);
    return () => {
      window.removeEventListener("vessel:server-reconnected", onReconnected);
    };
  }, []);
  const favorites = state?.library ?? [];
  const playlists = state?.playlists ?? [];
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
    void api
      .getExcludedRecommendationPlaylists()
      .then((list) => {
        if (!cancelled) setExcludedPlaylists(list);
      })
      .catch(() => {});

    const onProvidersChanged = (e: any) => {
      clearHomeRecsCache();
      setRecTracks([]);
      setLoading(true);
      setProviders(e.detail || "all");
    };
    const onAccountChanged = () => {
      clearHomeRecsCache();
      setRecTracks([]);
      setLoading(false);
      loadingRef.current = false;
    };
    window.addEventListener("vessel:providers-changed", onProvidersChanged);
    window.addEventListener("vessel:account-changed", onAccountChanged);

    const onExcluded = (e: Event) => {
      const detail = (e as CustomEvent<{
        key?: string;
        semanticKey?: string;
        artistNorm?: string;
        artistAutoSuppressed?: boolean;
      }>).detail;
      if (!detail) return;
      setRecTracks((prev) => {
        const next = prev.filter((t) => {
          if (detail.key && trackKey(t) === detail.key) return false;
          if (detail.semanticKey && semanticTrackKey(t) === detail.semanticKey) return false;
          if (detail.artistAutoSuppressed && detail.artistNorm) {
            const pNorm = (t.artists[0] || "").trim().toLowerCase();
            if (pNorm === detail.artistNorm) return false;
          }
          return true;
        });
        cachedHomeRecs = next;
        if (providers) writePersistedHomeRecs(accountKey, providers, next);
        return next;
      });
    };
    window.addEventListener("vessel:track-excluded", onExcluded);

    return () => {
      cancelled = true;
      window.removeEventListener("vessel:providers-changed", onProvidersChanged);
      window.removeEventListener("vessel:account-changed", onAccountChanged);
      window.removeEventListener("vessel:track-excluded", onExcluded);
    };
  }, []);

  // Собираем все треки вкуса: лайки + не исключённые плейлисты
  const playlistTracks: TrackRef[] = [];
  const seenPlaylistTrackKeys = new Set<string>();
  for (const pl of playlists) {
    if (excludedPlaylists.includes(pl.id)) continue;
    for (const t of pl.tracks || []) {
      const k = trackKey(t);
      if (!seenPlaylistTrackKeys.has(k)) {
        seenPlaylistTrackKeys.add(k);
        playlistTracks.push(t);
      }
    }
  }
  const tasteTracks: TrackRef[] = [...favorites];
  for (const pt of playlistTracks) {
    if (!tasteTracks.some((t) => trackKey(t) === trackKey(pt))) {
      tasteTracks.push(pt);
    }
  }

  const hasTaste = tasteTracks.length > 0;

  useEffect(() => {
    if (providers === null) return;
    let cancelled = false;
    const providersChanged =
      cachedHomeRecsProvidersKey !== null && cachedHomeRecsProvidersKey !== providers;
    const accountChanged =
      cachedHomeRecsAccountKey !== null && cachedHomeRecsAccountKey !== accountKey;
    if (providersChanged || accountChanged) {
      cachedHomeRecs = null;
      cachedHomeRecsProvidersKey = null;
      cachedHomeRecsAccountKey = null;
    }

    const activeProviders = parseActiveProviders(providers);
    if (
      cachedHomeRecs &&
      cachedHomeRecs.length > 0 &&
      !providersChanged &&
      !accountChanged &&
      cachedHomeRecs.every((t) => activeProviders.includes(normalizeProvider(t.provider)))
    ) {
      setRecTracks(cachedHomeRecs);
      setLoading(false);
      loadingRef.current = false;
      return;
    }

    const persisted = readPersistedHomeRecs(accountKey, providers);
    if (
      persisted &&
      persisted.every((t) => activeProviders.includes(normalizeProvider(t.provider)))
    ) {
      cachedHomeRecs = persisted;
      cachedHomeRecsProvidersKey = providers;
      cachedHomeRecsAccountKey = accountKey;
      setRecTracks(persisted);
      setLoading(false);
      loadingRef.current = false;
      return;
    }

    if (tasteTracks.length === 0) {
      setRecTracks([]);
      setLoading(false);
      loadingRef.current = false;
      return;
    }

    if (isOffline) {
      setRecTracks([]);
      setLoading(false);
      loadingRef.current = false;
      return;
    }

    const curReqId = ++reqIdRef.current;
    loadingRef.current = true;
    setLoading(true);

    void (async () => {
      try {
        const tracks = await api.getHomeRecommendations(24, false, providers);
        if (curReqId === reqIdRef.current && !cancelled) {
          if (tracks.length > 0) {
            if (isCacheableHomeRecs(tracks, isOffline)) {
              cachedHomeRecs = tracks;
              cachedHomeRecsProvidersKey = providers;
              cachedHomeRecsAccountKey = accountKey;
              writePersistedHomeRecs(accountKey, providers, tracks);
            }
            setRecTracks(tracks);
            const firstWithArt = tracks.find((t) => Boolean(t?.artwork_url));
            if (firstWithArt?.artwork_url) {
              window.dispatchEvent(
                new CustomEvent("vessel:home-recs-loaded", {
                  detail: resolveArtworkUrl(firstWithArt.artwork_url),
                })
              );
            }
          } else {
            const fallbackFavs = tasteTracks
              .filter((t) => activeProviders.includes(normalizeProvider(t.provider)))
              .slice(0, 12);
            setRecTracks(fallbackFavs);
          }
        }
      } catch {
        if (curReqId === reqIdRef.current && !cancelled) {
          const fallbackFavs = tasteTracks
            .filter((t) => activeProviders.includes(normalizeProvider(t.provider)))
            .slice(0, 12);
          setRecTracks(fallbackFavs);
        }
      } finally {
        if (curReqId === reqIdRef.current && !cancelled) {
          loadingRef.current = false;
          setLoading(false);
        }
      }
    })();

    return () => {
      cancelled = true;
    };
  }, [providers, accountKey, hasTaste, isOffline, reloadTick]);

  const handlePlayTrack = (_track: TrackRef, index: number) => {
    if (trackKey(_track) === nowKey) {
      void api.togglePlayback();
      return;
    }
    const list = recTracks.length > 0 ? recTracks : tasteTracks;
    void playTracks(list, index);
  };

  const handleLoadMore = useCallback(async () => {
    if (isOffline || loadingRef.current || tasteTracks.length === 0 || recTracks.length >= 100 || providers === null) return;
    loadingRef.current = true;
    setLoadingMore(true);
    try {
      const more = await api.getHomeRecommendations(Math.min(100, recTracks.length + 16), true, providers);
      const existingKeys = new Set(recTracks.map(trackKey));
      const existingSemantics = new Set(recTracks.map(semanticTrackKey));
      const newTracks = more.filter(
        (t) => !existingKeys.has(trackKey(t)) && !existingSemantics.has(semanticTrackKey(t))
      );
      if (newTracks.length > 0) {
        setRecTracks((prev) => {
          const merged = [...prev, ...newTracks].slice(0, 100);
          cachedHomeRecs = merged;
          cachedHomeRecsProvidersKey = providers;
          cachedHomeRecsAccountKey = accountKey;
          if (providers) writePersistedHomeRecs(accountKey, providers, merged);
          return merged;
        });
      }
    } catch (e) {
      console.warn("Load more recs failed:", e);
    } finally {
      loadingRef.current = false;
      setLoadingMore(false);
    }
  }, [tasteTracks.length, recTracks, providers, accountKey]);

  if (tasteTracks.length === 0) {
    return (
      <div className="section">
        <div className="home-section-head">
          <div className="home-section-title-wrap">
            <span className="home-section-title">{lang === "ru" ? "Рекомендации" : "Recommendations"}</span>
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
    <div className="section">
      <div className="home-section-head">
        <div className="home-section-title-wrap">
          <span className="home-section-title">{lang === "ru" ? "Рекомендации" : "Recommendations"}</span>
          <span className="home-section-sub">
            {lang === "ru" ? "Подобрано на основе вашего вкуса и плейлистов" : "Picked based on your taste and playlists"}
          </span>
        </div>
      </div>

      {!loading && recTracks.length === 0 && isOffline ? (
        <div className="vessel-offline-banner">
          <div className="vessel-offline-banner-text">
            <div className="vessel-offline-banner-title">
              {lang === "ru" ? "Рекомендации недоступны в офлайн-режиме" : "Recommendations are unavailable offline"}
            </div>
            <div className="vessel-offline-banner-sub">
              {lang === "ru"
                ? "Нет подключения к серверу Vessel — подборка обновится автоматически после подключения."
                : "No connection to Vessel Server — picks will load automatically once reconnected."}
            </div>
          </div>
        </div>
      ) : (
        <ScrollableCardRow onNearEnd={handleLoadMore} hasMore={recTracks.length < 100}>
          {loading && recTracks.length === 0 ? (
            Array.from({ length: 12 }).map((_, i) => (
              <div key={`skel-init-${i}`} className="home-skeleton-card">
                <div className="home-skeleton-cover" />
                <div className="home-skeleton-title" />
                <div className="home-skeleton-sub" />
              </div>
            ))
          ) : (
            <>
              {recTracks.map((track, i) => {
                const isTrackPlaying = trackKey(track) === nowKey && isLive;
                return (
                  <div
                    key={trackKey(track) + i}
                    className="home-rec-card"
                    onClick={() => handlePlayTrack(track, i)}
                    onContextMenu={(e) => {
                      e.preventDefault();
                      e.stopPropagation();
                      setMenu({ track, x: e.clientX, y: e.clientY });
                    }}
                    title={`${track.title} — ${filterValidArtists(track.artists).join(", ")}`}
                  >
                    <div className="home-rec-cover-wrap">
                      <Artwork url={track.artwork_url} alt={track.title} seed={i} className="home-rec-cover-img" />
                      <div className={`home-rec-play-overlay ${isTrackPlaying ? "playing" : ""}`}>
                        <button
                          type="button"
                          className="home-rec-play-btn"
                          onClick={(e) => {
                            e.stopPropagation();
                            handlePlayTrack(track, i);
                          }}
                        >
                          {isTrackPlaying ? (
                            <svg width="18" height="18" viewBox="0 0 24 24" fill="#000000">
                              <rect x="6" y="4" width="4" height="16" rx="1" />
                              <rect x="14" y="4" width="4" height="16" rx="1" />
                            </svg>
                          ) : (
                            <svg width="18" height="18" viewBox="0 0 24 24" fill="#000000" style={{ marginLeft: "2px" }}>
                              <polygon points="6,4 20,12 6,20" />
                            </svg>
                          )}
                        </button>
                      </div>
                    </div>
                    <ThemeSlot name="home.recommendation" track={track} index={i} tracks={recTracks} />
                    <div className="home-rec-title">{track.title}</div>
                    <div className="home-rec-artist">
                      {filterValidArtists(track.artists).map((artist, aIdx, arr) => (
                        <span key={`${artist}-${aIdx}`}>
                          <span
                            className="pl-artist-link"
                            onClick={(e) => {
                              e.stopPropagation();
                              navigateTo("artist", { artist, provider: track.provider });
                            }}
                          >
                            {artist}
                          </span>
                          {aIdx < arr.length - 1 ? ", " : ""}
                        </span>
                      ))}
                    </div>
                  </div>
                );
              })}
              {loadingMore && (
                Array.from({ length: 4 }).map((_, idx) => (
                  <div key={`skel-more-${idx}`} className="home-skeleton-card">
                    <div className="home-skeleton-cover" />
                    <div className="home-skeleton-title" />
                    <div className="home-skeleton-sub" />
                  </div>
                ))
              )}
            </>
          )}
        </ScrollableCardRow>
      )}
      <MiniContextMenu
        menu={menu}
        onClose={() => setMenu(null)}
        lang={lang}
      />
    </div>
  );
}
