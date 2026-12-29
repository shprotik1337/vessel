import { useState, useEffect, useRef, useCallback, useMemo } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useLibrary, useNavigation, usePlaybackState, useSession, semanticTrackKey } from "../../store";
import { Artwork } from "../../components/Artwork";
import { MiniContextMenu, type MiniContextMenuState } from "../../components/MiniContextMenu";
import { ThemeSlot } from "../../themes/ThemeSlot";
import {
  trackKey,
  filterValidArtists,
  filterValidArtistsWithIds,
  parseActiveProviders,
  normalizeProvider,
  resolveArtworkUrl,
} from "../../lib/utils";
import type { TrackRef } from "../../api/types";
import { isCacheableHomeRecs } from "../../lib/homeCacheGuard";
import { onAppEvent } from "../../lib/appEvents";
import {
  HOME_RECS_STORAGE_KEY,
  getHomeCacheEpoch,
  queryKeys,
  vesselQueryClient,
} from "../../lib/queryClient";
import * as api from "../../api/commands";
import { ScrollableCardRow } from "./HomeHelpers";

const HOME_RECS_TTL_MS = 4 * 60 * 60 * 1000;

interface PersistedHomeRecsEntry {
  accountKey: string;
  providersKey: string;
  tracks: TrackRef[];
  ts: number;
}

let memHomeRecs: PersistedHomeRecsEntry | null | undefined = undefined;
let memHomeRecsEpoch = -1;

function readPersistedHomeRecs(
  accountKey: string,
  providersKey: string,
): { tracks: TrackRef[]; ts: number } | null {
  try {
    const epoch = getHomeCacheEpoch();
    if (memHomeRecs === undefined || memHomeRecsEpoch !== epoch) {
      const raw = localStorage.getItem(HOME_RECS_STORAGE_KEY);
      memHomeRecs = raw ? (JSON.parse(raw) as PersistedHomeRecsEntry) : null;
      memHomeRecsEpoch = epoch;
    }
    const parsed = memHomeRecs;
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
    return { tracks: parsed.tracks, ts: parsed.ts };
  } catch {
    memHomeRecs = null;
    return null;
  }
}

function writePersistedHomeRecs(accountKey: string, providersKey: string, tracks: TrackRef[]) {
  const entry: PersistedHomeRecsEntry = { accountKey, providersKey, tracks, ts: Date.now() };
  memHomeRecs = entry;
  memHomeRecsEpoch = getHomeCacheEpoch();
  try {
    localStorage.setItem(HOME_RECS_STORAGE_KEY, JSON.stringify(entry));
  } catch {}
}

export function clearHomeRecsCache() {
  memHomeRecs = null;
  try {
    localStorage.removeItem(HOME_RECS_STORAGE_KEY);
  } catch {}
  void vesselQueryClient.invalidateQueries({ queryKey: queryKeys.homeRecsAll() });
}

export function getFirstHomeRecArtwork(): string | null {
  const cachedQueries = vesselQueryClient.getQueriesData<TrackRef[]>({
    queryKey: queryKeys.homeRecsAll(),
  });
  for (const [, tracks] of cachedQueries) {
    if (tracks && tracks.length > 0) {
      const withArt = tracks.find((t) => Boolean(t?.artwork_url));
      if (withArt?.artwork_url) return resolveArtworkUrl(withArt.artwork_url) ?? null;
    }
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
  lang: import("../../i18n").Lang;
}) {
  const { serverOffline: isOffline, accountState } = useSession();
  const { library: favorites, playlists } = useLibrary();
  const { playTracks } = usePlaybackState();
  const { navigateTo } = useNavigation();
  const queryClient = useQueryClient();

  const [loadingMore, setLoadingMore] = useState(false);
  const [menu, setMenu] = useState<MiniContextMenuState | null>(null);
  const loadingMoreRef = useRef(false);

  const accountKey =
    accountState?.kind === "authenticated"
      ? accountState.user_id
      : accountState?.kind || "signed_out";

  const providersQuery = useQuery<string>({
    queryKey: queryKeys.recProviders(),
    staleTime: Infinity,
    gcTime: HOME_RECS_TTL_MS,
    queryFn: () => api.getRecommendationProviders().then((p) => p || "all").catch(() => "all"),
  });
  const providers = providersQuery.data ?? null;

  const excludedQuery = useQuery<string[]>({
    queryKey: queryKeys.excludedRecPlaylists(),
    staleTime: 5 * 60_000,
    queryFn: () => api.getExcludedRecommendationPlaylists().catch(() => []),
  });
  const excludedPlaylists = excludedQuery.data ?? [];

  const activeProviders = useMemo(
    () => (providers ? parseActiveProviders(providers) : []),
    [providers],
  );

  // O(1) проверка наличия вкуса без перебора 2000+ треков при каждом переключении на Главную
  const hasTaste = useMemo(() => {
    if (favorites.length > 0) return true;
    if (playlists.length === 0) return false;
    const excludedSet = new Set(excludedPlaylists);
    for (const pl of playlists) {
      if (!excludedSet.has(pl.id) && (pl.tracks?.length ?? 0) > 0) return true;
    }
    return false;
  }, [favorites.length, playlists, excludedPlaylists]);

  const collectFallbackTasteTracks = useCallback(
    (limit: number): TrackRef[] => {
      const excludedSet = new Set(excludedPlaylists);
      const seen = new Set<string>();
      const out: TrackRef[] = [];
      for (const t of favorites) {
        if (!activeProviders.includes(normalizeProvider(t.provider))) continue;
        const k = trackKey(t);
        if (!seen.has(k)) {
          seen.add(k);
          out.push(t);
          if (out.length >= limit) return out;
        }
      }
      for (const pl of playlists) {
        if (excludedSet.has(pl.id)) continue;
        for (const t of pl.tracks || []) {
          if (!activeProviders.includes(normalizeProvider(t.provider))) continue;
          const k = trackKey(t);
          if (!seen.has(k)) {
            seen.add(k);
            out.push(t);
            if (out.length >= limit) return out;
          }
        }
      }
      return out;
    },
    [favorites, playlists, excludedPlaylists, activeProviders],
  );

  const persisted = useMemo(() => {
    if (!providers) return null;
    const entry = readPersistedHomeRecs(accountKey, providers);
    if (!entry) return null;
    if (!entry.tracks.every((t) => activeProviders.includes(normalizeProvider(t.provider)))) {
      return null;
    }
    return entry;
  }, [accountKey, providers, activeProviders]);

  const homeRecsQueryKey = queryKeys.homeRecs(accountKey, providers ?? "all", hasTaste);

  const recsQuery = useQuery<TrackRef[]>({
    queryKey: homeRecsQueryKey,
    enabled: providers !== null && hasTaste && !isOffline,
    staleTime: HOME_RECS_TTL_MS,
    gcTime: HOME_RECS_TTL_MS,
    initialData: persisted?.tracks,
    initialDataUpdatedAt: persisted?.ts,
    queryFn: async () => {
      try {
        const tracks = await api.getHomeRecommendations(24, false, providers ?? "all");
        if (tracks.length > 0) {
          if (isCacheableHomeRecs(tracks, isOffline)) {
            writePersistedHomeRecs(accountKey, providers ?? "all", tracks);
          }
          const firstWithArt = tracks.find((t) => Boolean(t?.artwork_url));
          if (firstWithArt?.artwork_url) {
            window.dispatchEvent(
              new CustomEvent("vessel:home-recs-loaded", {
                detail: resolveArtworkUrl(firstWithArt.artwork_url),
              }),
            );
          }
          return tracks;
        }
      } catch {}
      return collectFallbackTasteTracks(12);
    },
  });

  useEffect(() => {
    return onAppEvent("vessel:track-excluded", (detail) => {
      if (!detail || !providers) return;
      queryClient.setQueryData<TrackRef[]>(homeRecsQueryKey, (prev) => {
        if (!prev) return prev;
        const next = prev.filter((t) => {
          if (detail.key && trackKey(t) === detail.key) return false;
          if (detail.semanticKey && semanticTrackKey(t) === detail.semanticKey) return false;
          if (detail.artistAutoSuppressed && detail.artistNorm) {
            const pNorm = (t.artists[0] || "").trim().toLowerCase();
            if (pNorm === detail.artistNorm) return false;
          }
          return true;
        });
        writePersistedHomeRecs(accountKey, providers, next);
        return next;
      });
    });
  }, [queryClient, homeRecsQueryKey, accountKey, providers]);

  const recTracks = recsQuery.data ?? persisted?.tracks ?? [];
  const loading =
    (providersQuery.isLoading || recsQuery.isLoading) && recTracks.length === 0 && !isOffline;

  const handlePlayTrack = (_track: TrackRef, index: number) => {
    if (trackKey(_track) === nowKey) {
      void api.togglePlayback();
      return;
    }
    const list = recTracks.length > 0 ? recTracks : collectFallbackTasteTracks(24);
    void playTracks(list, index);
  };

  const handleLoadMore = useCallback(async () => {
    if (
      isOffline ||
      loadingMoreRef.current ||
      !hasTaste ||
      recTracks.length >= 100 ||
      providers === null
    ) {
      return;
    }
    loadingMoreRef.current = true;
    setLoadingMore(true);
    try {
      const more = await api.getHomeRecommendations(
        Math.min(100, recTracks.length + 16),
        true,
        providers,
      );
      const existingKeys = new Set(recTracks.map(trackKey));
      const existingSemantics = new Set(recTracks.map(semanticTrackKey));
      const newTracks = more.filter(
        (t) => !existingKeys.has(trackKey(t)) && !existingSemantics.has(semanticTrackKey(t)),
      );
      if (newTracks.length > 0) {
        queryClient.setQueryData<TrackRef[]>(homeRecsQueryKey, (prev) => {
          const base = prev ?? recTracks;
          const merged = [...base, ...newTracks].slice(0, 100);
          writePersistedHomeRecs(accountKey, providers, merged);
          return merged;
        });
      }
    } catch (e) {
      console.warn("Load more recs failed:", e);
    } finally {
      loadingMoreRef.current = false;
      setLoadingMore(false);
    }
  }, [isOffline, hasTaste, recTracks, providers, accountKey, queryClient, homeRecsQueryKey]);

  if (!hasTaste) {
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
                      {filterValidArtistsWithIds(track).map((entry, aIdx, arr) => (
                        <span key={`${entry.name}-${aIdx}`}>
                          <span
                            className="pl-artist-link"
                            onClick={(e) => {
                              e.stopPropagation();
                              navigateTo("artist", {
                                artist: entry.name,
                                provider: track.provider,
                                artistId: entry.id ?? undefined,
                              });
                            }}
                          >
                            {entry.name}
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
