import { useEffect, useMemo, useRef, useState } from "react";
import { dedupe, resolveArtworkUrl } from "../../lib/utils";
import { t, type Lang } from "../../i18n";
import type { ArtistProfile, FullState, GeniusArtistInfo, TrackRef } from "../../api/types";
import * as api from "../../api/commands";
import {
  artistCache,
  type CachedArtistEntry,
  fetchArtistBioFallback,
  findInCache,
  getCacheKey,
  isSingleOrEp,
  sanitizeArtistTracks,
  saveArtistCacheEntry,
} from "./artistUtils";

export function useArtistData({
  artist,
  provider,
  artistId,
  mode,
  state,
  lang,
  showToast,
}: {
  artist: string;
  provider: string | null;
  artistId: string | null;
  mode: "profile" | "releases" | "singles" | "tracks";
  state: FullState | null;
  lang: Lang;
  showToast: (message: string, error?: boolean) => void;
}) {
  const initialCached = findInCache(artist, provider, artistId);
  const [profile, setProfile] = useState<ArtistProfile | null>(initialCached?.profile ?? null);
  const [geniusData, setGeniusData] = useState<GeniusArtistInfo | null>(initialCached?.geniusData ?? null);
  const [allTracks, setAllTracks] = useState<TrackRef[] | null>(initialCached?.allTracks ?? null);
  const [loading, setLoading] = useState(!initialCached);
  const [error, setError] = useState<string | null>(null);
  const [isFollowed, setIsFollowed] = useState(false);
  const [followLoading, setFollowLoading] = useState(false);
  const [isTasteExcluded, setIsTasteExcluded] = useState(false);
  const [tasteExcludeLoading, setTasteExcludeLoading] = useState(false);
  const [activeTargetState, setActiveTargetState] = useState<{ provider: string; id: string } | null>(
    initialCached?.activeTarget ?? null,
  );
  const requested = useRef<string | null>(null);
  const tracksRequested = useRef<string | null>(null);

  useEffect(() => {
    const key = `${provider ?? ""}|${artistId ?? ""}|${artist}`;
    const cacheKey = getCacheKey(artist, provider, artistId);
    const cached = findInCache(artist, provider, artistId);

    if (cached) {
      setProfile(cached.profile);
      setGeniusData(cached.geniusData);
      setAllTracks(cached.allTracks);
      setActiveTargetState(cached.activeTarget);
      setLoading(false);
      setError(null);

      const checkId = cached.activeTarget?.id || artistId || artist;
      void api
        .isArtistFollowed(checkId, cached.profile?.name || artist)
        .then(setIsFollowed)
        .catch(() => {});

      // If fresh within 3 minutes and already requested for this key, skip re-fetching
      if (Date.now() - cached.timestamp < 180_000 && requested.current === key) {
        return;
      }
    } else {
      setLoading(true);
      setError(null);
      setProfile(null);
      setGeniusData(null);
      setAllTracks(null);
      setActiveTargetState(null);
    }

    if (requested.current === key && cached && Date.now() - cached.timestamp < 180_000) return;
    requested.current = key;
    let cancelled = false;

    // Concurrently fetch rich artist details & HD visuals via official server
    void api.getArtistExtras(artist).then((gData) => {
      if (!cancelled && gData) {
        const parsed: GeniusArtistInfo = {
          name: gData.name,
          biography: gData.biography || null,
          biography_dom: gData.biography_dom || gData.biographyDom || null,
          biographyDom: gData.biography_dom || gData.biographyDom || null,
          social_links: gData.social_links || gData.socialLinks || [],
          socialLinks: gData.social_links || gData.socialLinks || [],
        };
        setGeniusData(parsed);
        const existing = artistCache.get(cacheKey) || findInCache(artist, provider, artistId);
        if (existing) {
          existing.geniusData = parsed;
        }
      }
    });

    void (async () => {
      try {
        let loadedProfile: ArtistProfile | null = null;
        let activeTarget: { provider: string; id: string } | null = null;

        // 1. If explicit provider and id were passed (and it's not Spotify), attempt loading it first
        const isSpotifyOrigin = provider === "spotify";
        const allowCrossPlatform = !provider || isSpotifyOrigin;
        const effectiveProvider = isSpotifyOrigin ? "youtube_music" : provider;
        const normalizeArtistName = (value: string): string =>
          value
            .toLowerCase()
            .replace(/\s*[-–—]\s*topic$/i, "")
            .replace(/\s+/g, " ")
            .trim();
        const isSoftArtistMatch = (candidateTitle: string, normQuery: string): boolean => {
          const normTitle = normalizeArtistName(candidateTitle);
          if (!normTitle || !normQuery) return false;
          if (normTitle === normQuery) return true;
          if (normQuery.length < 3) return false;
          return normTitle.includes(normQuery) || (normTitle.length >= 3 && normQuery.includes(normTitle));
        };
        const artistProviderRank = (candidateProvider: string): number => {
          if (effectiveProvider && candidateProvider === effectiveProvider) {
            return 100;
          }
          if (candidateProvider === "youtube_music") return 30;
          if (candidateProvider === "deezer") return 20;
          if (candidateProvider === "yandex_music") return 15;
          if (candidateProvider === "vk_music") return 12;
          if (candidateProvider === "soundcloud") return 5;
          return 1;
        };

        if (provider && artistId && !isSpotifyOrigin) {
          try {
            loadedProfile = await api.artistProfile(provider, artistId);
            activeTarget = { provider, id: artistId };
          } catch {
            loadedProfile = null;
          }
        }

        // 2a. For an explicit source provider (and Spotify -> YouTube Music first), search it directly
        if (!loadedProfile && effectiveProvider) {
          const directFound = await api.searchCollections(artist, "artists", effectiveProvider).catch(() => []);
          if (cancelled) return;
          const normQuery = normalizeArtistName(artist);
          const sameProvider = directFound.filter((c) => c.provider === effectiveProvider);
          const directExact = sameProvider.filter((c) => normalizeArtistName(c.title) === normQuery);
          const directSoft = !allowCrossPlatform
            ? sameProvider
                .filter((c) => normalizeArtistName(c.title) !== normQuery && isSoftArtistMatch(c.title, normQuery))
                .sort(
                  (a, b) =>
                    Math.abs(normalizeArtistName(a.title).length - normQuery.length) -
                    Math.abs(normalizeArtistName(b.title).length - normQuery.length),
                )
            : [];
          const directCandidates = [...directExact, ...directSoft];
          for (const cand of directCandidates) {
            if (cancelled) return;
            try {
              const p = await api.artistProfile(cand.provider, cand.id);
              if (p && (p.name || (p.popular_tracks && p.popular_tracks.length > 0))) {
                loadedProfile = p;
                activeTarget = { provider: cand.provider, id: cand.id };
                break;
              }
            } catch {}
          }
        }

        // 2b. Cross-platform lookup is ONLY allowed for Spotify (metadata-only) or provider-less navigation (stats/profile)
        if (!loadedProfile && allowCrossPlatform) {
          const found = await api.searchCollections(artist, "artists").catch(() => []);
          if (cancelled) return;
          const normQuery = normalizeArtistName(artist);

          const candidates = found
            .filter((c) => c.provider !== "spotify")
            .sort((a, b) => {
              const aExact = normalizeArtistName(a.title) === normQuery ? 1 : 0;
              const bExact = normalizeArtistName(b.title) === normQuery ? 1 : 0;
              if (aExact !== bExact) return bExact - aExact;
              const rankDiff = artistProviderRank(b.provider) - artistProviderRank(a.provider);
              if (rankDiff !== 0) return rankDiff;
              return 0;
            });

          for (const cand of candidates) {
            if (cancelled) return;
            try {
              const p = await api.artistProfile(cand.provider, cand.id);
              if (p && (p.name || (p.popular_tracks && p.popular_tracks.length > 0))) {
                loadedProfile = p;
                activeTarget = { provider: cand.provider, id: cand.id };
                break;
              }
            } catch {}
          }
        }

        // 3. Fallback: if no platform profile exists (e.g. underground SoundCloud, non-official VK uploads),
        // build a dynamic profile from search tracks (strictly on the same provider for non-Spotify).
        if (!loadedProfile) {
          try {
            const searchProv = isSpotifyOrigin ? "youtube_music" : (provider || undefined);
            let searchRes = await api.search(artist, searchProv).catch(() => null);
            if (allowCrossPlatform && (!searchRes || !searchRes.tracks || searchRes.tracks.length === 0)) {
              const secondProv = searchProv === "youtube_music" ? "deezer" : "youtube_music";
              searchRes = await api.search(artist, secondProv).catch(() => null);
            }
            if (allowCrossPlatform && (!searchRes || !searchRes.tracks || searchRes.tracks.length === 0)) {
              searchRes = await api.search(artist, undefined).catch(() => null);
            }
            if (cancelled) return;
            const qLower = artist.toLowerCase().trim();
            const rawSearchTracks = (!allowCrossPlatform && provider)
              ? (searchRes?.tracks || []).filter((tr) => tr.provider === provider)
              : (searchRes?.tracks || []);
            const matchedTracks = rawSearchTracks.filter((tr) => {
              const aLower = (tr.artists || []).map((a) => a.toLowerCase().trim());
              return aLower.some((a) => a.includes(qLower) || qLower.includes(a));
            });
            let fallbackTracks = matchedTracks.length > 0 ? matchedTracks : rawSearchTracks;

            // Check library & history if search was empty or sparse
            if (fallbackTracks.length < 5) {
              const localTracks = [
                ...(state?.library || []),
                ...(state?.history || []).map((h) => h.track).filter(Boolean),
              ].filter((tr) => {
                const aLower = (tr?.artists || []).map((a: string) => a.toLowerCase().trim());
                return aLower.some((a: string) => a.includes(qLower) || qLower.includes(a));
              }) as TrackRef[];
              fallbackTracks = dedupe([...fallbackTracks, ...localTracks]);
            }

            if (fallbackTracks.length > 0) {
              loadedProfile = {
                name: artist,
                avatar_url: fallbackTracks[0]?.artwork_url ?? null,
                popular_tracks: fallbackTracks.slice(0, 20),
                releases: [],
              };
              setAllTracks(fallbackTracks);
            }
          } catch {}
        }

        if (cancelled) return;

        if (!loadedProfile) {
          const localTracks = [
            ...(state?.library || []),
            ...(state?.history || []).map((h) => h.track).filter(Boolean),
          ].filter((tr) => {
            const aLower = (tr?.artists || []).map((a: string) => a.toLowerCase().trim());
            return aLower.some((a: string) => a.includes(artist.toLowerCase().trim()));
          }) as TrackRef[];
          if (localTracks.length > 0) {
            loadedProfile = {
              name: artist,
              avatar_url: localTracks[0]?.artwork_url ?? null,
              popular_tracks: localTracks,
              releases: [],
            };
            setAllTracks(localTracks);
          } else {
            setError(t(lang, "artist.notFound"));
            return;
          }
        }

        if (loadedProfile.popular_tracks) {
          sanitizeArtistTracks(
            loadedProfile.popular_tracks,
            loadedProfile.name,
            loadedProfile.releases,
            loadedProfile.avatar_url,
          );
        }
        setProfile(loadedProfile);
        setLoading(false);
        setActiveTargetState(activeTarget);

        // Update in-memory artist cache
        const toSave: CachedArtistEntry = {
          profile: loadedProfile,
          geniusData: artistCache.get(cacheKey)?.geniusData ?? geniusData,
          allTracks: artistCache.get(cacheKey)?.allTracks ?? null,
          activeTarget,
          timestamp: Date.now(),
        };
        saveArtistCacheEntry(cacheKey, artist, provider, artistId, toSave);

        if (loadedProfile?.name && loadedProfile.name.toLowerCase().trim() !== artist.toLowerCase().trim()) {
          void api.getArtistExtras(loadedProfile.name).then((gData) => {
            if (!cancelled && gData) {
              const parsed: GeniusArtistInfo = {
                name: gData.name,
                biography: gData.biography || null,
                biography_dom: gData.biography_dom || gData.biographyDom || null,
                biographyDom: gData.biography_dom || gData.biographyDom || null,
                social_links: gData.social_links || gData.socialLinks || [],
                socialLinks: gData.social_links || gData.socialLinks || [],
              };
              setGeniusData(parsed);
              const existing = artistCache.get(cacheKey) || findInCache(artist, provider, artistId);
              if (existing) {
                existing.geniusData = parsed;
              }
            }
          });
        }
        if (loadedProfile && !loadedProfile.biography) {
          const aName = loadedProfile.name;
          void fetchArtistBioFallback(aName, lang).then((bio) => {
            if (bio && !cancelled) {
              setProfile((prev) => {
                const next = prev && prev.name === aName ? { ...prev, biography: bio } : prev;
                if (next) {
                  const existing = artistCache.get(cacheKey) || findInCache(artist, provider, artistId);
                  if (existing) existing.profile = next;
                }
                return next;
              });
            }
          });
        }
        const checkId = activeTarget?.id || artistId || loadedProfile.name || artist;
        void api
          .isArtistFollowed(checkId, loadedProfile.name || artist)
          .then(setIsFollowed)
          .catch(() => {});

        // Background load all tracks if official provider supported
        if (activeTarget && (mode === "tracks" || mode === "profile")) {
          const tracksKey = `${activeTarget.provider}|${activeTarget.id}`;
          if (tracksRequested.current === tracksKey) return;
          tracksRequested.current = tracksKey;
          try {
            const tracks = await api.artistAllTracks(activeTarget.provider, activeTarget.id);
            if (!cancelled) {
              const safeTracks = Array.isArray(tracks) ? tracks : [];
              if (safeTracks.length > 0) {
                sanitizeArtistTracks(
                  safeTracks,
                  loadedProfile?.name,
                  loadedProfile?.releases,
                  loadedProfile?.avatar_url,
                );
              }
              setAllTracks(safeTracks);
              const existing = artistCache.get(cacheKey) || findInCache(artist, provider, artistId);
              if (existing) {
                existing.allTracks = safeTracks;
              }
            }
          } catch {
            if (!cancelled) {
              setAllTracks([]);
            }
          }
        }
      } catch (err) {
        if (!cancelled) setError(String(err));
      } finally {
        if (!cancelled) setLoading(false);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [artist, provider, artistId]);

  useEffect(() => {
    if (mode !== "tracks" || allTracks || !activeTargetState) return;
    let cancelled = false;
    const tracksKey = `${activeTargetState.provider}|${activeTargetState.id}`;
    if (tracksRequested.current === tracksKey) return;
    tracksRequested.current = tracksKey;
    void (async () => {
      try {
        const tracks = await api.artistAllTracks(activeTargetState.provider, activeTargetState.id);
        if (!cancelled) {
          const safeTracks = Array.isArray(tracks) ? tracks : [];
          if (safeTracks.length > 0) {
            sanitizeArtistTracks(safeTracks, profile?.name, profile?.releases, profile?.avatar_url);
          }
          setAllTracks(safeTracks);
        }
      } catch {
        if (!cancelled) {
          setAllTracks([]);
        }
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [mode, allTracks, activeTargetState, profile]);

  const releases = profile?.releases ?? [];

  const popular = useMemo(() => {
    const list = profile?.popular_tracks ?? [];
    return sanitizeArtistTracks([...list], profile?.name, releases, profile?.avatar_url);
  }, [profile?.popular_tracks, releases, profile?.avatar_url, profile?.name]);

  const displayedAllTracks = useMemo(() => {
    if (!allTracks) return null;
    return sanitizeArtistTracks([...allTracks], profile?.name, releases, profile?.avatar_url);
  }, [allTracks, releases, profile?.avatar_url, profile?.name]);

  const albums = useMemo(() => {
    return releases.filter((r) => !isSingleOrEp(r));
  }, [releases]);

  const singles = useMemo(() => {
    return releases.filter((r) => isSingleOrEp(r));
  }, [releases]);

  const currentArtistName = (profile?.name || artist || "").trim();

  useEffect(() => {
    if (!currentArtistName) return;
    let alive = true;
    const normTarget = currentArtistName.toLowerCase();
    const syncStatus = () => {
      void api
        .getUserTaste()
        .then((res) => {
          if (!alive) return;
          const list = res.excluded_artists ?? [];
          setIsTasteExcluded(
            list.some((n) => n.trim().toLowerCase() === normTarget),
          );
        })
        .catch(() => {});
    };
    syncStatus();
    window.addEventListener("vessel:taste-changed", syncStatus);
    return () => {
      alive = false;
      window.removeEventListener("vessel:taste-changed", syncStatus);
    };
  }, [currentArtistName]);

  const handleToggleTasteExclude = async () => {
    if (!currentArtistName || tasteExcludeLoading) return;
    const nextExcluded = !isTasteExcluded;
    setTasteExcludeLoading(true);
    try {
      await api.excludeArtistFromTaste(currentArtistName, nextExcluded);
      setIsTasteExcluded(nextExcluded);
      try {
        localStorage.removeItem("vessel_wave_cache_v1");
        localStorage.removeItem("vessel_home_recs_v1");
        localStorage.removeItem("vessel_home_explore_v1");
      } catch {}
      window.dispatchEvent(new CustomEvent("vessel:taste-changed"));
      showToast(
        nextExcluded
          ? lang === "ru"
            ? `${currentArtistName} исключён из вкуса`
            : `${currentArtistName} excluded from taste`
          : lang === "ru"
            ? `${currentArtistName} возвращён во вкус`
            : `${currentArtistName} restored to taste`,
      );
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setTasteExcludeLoading(false);
    }
  };

  const handleToggleFollow = async () => {
    if (!profile) return;
    const targetId = activeTargetState?.id || artistId || artist;
    const rawProv = activeTargetState?.provider || provider;
    const targetProv = !rawProv || rawProv === "spotify" ? "youtube_music" : rawProv;
    const artistName = profile.name || artist;
    setFollowLoading(true);
    try {
      if (isFollowed) {
        const unfollowId = artistId || targetId;
        const unfollowProv = artistId ? (provider || targetProv) : targetProv;
        await api.unfollowArtist(unfollowId, unfollowProv, artistName);
        setIsFollowed(false);
      } else {
        await api.followArtist({
          id: targetId,
          provider: targetProv as any,
          name: profile.name,
          avatar_url: profile.avatar_url,
          header_image_url: profile.header_image_url,
          monthly_listeners: profile.monthly_listeners ?? null,
          verified: Boolean(profile.verified),
          added_at_ms: Date.now(),
        });
        setIsFollowed(true);
      }
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setFollowLoading(false);
    }
  };

  const artistAmbientUrl = profile
    ? (resolveArtworkUrl(
        profile.header_image_url ||
        profile.avatar_url ||
        profile.popular_tracks?.[0]?.artwork_url ||
        profile.releases?.[0]?.artwork_url,
      ) ?? null)
    : null;

  return {
    profile,
    geniusData,
    loading,
    error,
    isFollowed,
    followLoading,
    isTasteExcluded,
    tasteExcludeLoading,
    activeTargetState,
    releases,
    popular,
    displayedAllTracks,
    albums,
    singles,
    artistAmbientUrl,
    handleToggleTasteExclude,
    handleToggleFollow,
  };
}
