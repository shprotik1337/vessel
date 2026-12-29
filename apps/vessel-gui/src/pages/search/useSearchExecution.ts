import { useEffect, useState } from "react";
import { keepPreviousData, useQuery, useQueryClient } from "@tanstack/react-query";
import type { CollectionItem, TrackRef } from "../../api/types";
import * as api from "../../api/commands";
import { t, type Lang } from "../../i18n";
import { queryKeys } from "../../lib/queryClient";
import { formatAudienceLabel, parseArtistShareUrl } from "../../lib/utils";
import type { SearchCategory } from "./searchTypes";
import { mixSearchTracks, filterCollectionsByProvider } from "./searchUtils";

interface SearchQueryResult {
  results: TrackRef[];
  collections: CollectionItem[];
  allTracks: TrackRef[];
  allArtists: CollectionItem[];
  allPlaylists: CollectionItem[];
  allAlbums: CollectionItem[];
  message: string | null;
}

const EMPTY_SEARCH: SearchQueryResult = {
  results: [],
  collections: [],
  allTracks: [],
  allArtists: [],
  allPlaylists: [],
  allAlbums: [],
  message: null,
};

function looksLikeDirectTrackUrl(raw: string): boolean {
  const s = raw.trim();
  if (!s || /\s/.test(s)) return false;
  if (/^vessel:\/\/track\//i.test(s) || /^spotify:track:[a-zA-Z0-9]+/i.test(s)) return true;
  if (!/^https?:\/\//i.test(s)) return false;
  try {
    const u = new URL(s);
    const host = u.hostname.toLowerCase();
    const path = u.pathname.toLowerCase();
    if (host === "vesselmusic.fun" || host === "www.vesselmusic.fun") {
      return path.startsWith("/t/");
    }
    if (host === "on.soundcloud.com" || host === "link.deezer.com" || host === "youtu.be") {
      return path.length > 1;
    }
    if (host === "soundcloud.com" || host.endsWith(".soundcloud.com")) {
      const segs = path.split("/").filter(Boolean);
      return segs.length === 2 && segs[0] !== "discover" && segs[1] !== "sets" && segs[1] !== "likes";
    }
    if (host === "deezer.com" || host.endsWith(".deezer.com")) {
      return path.includes("/track/");
    }
    if (host === "open.spotify.com" || host === "play.spotify.com") {
      return path.includes("/track/");
    }
    if (host === "youtube.com" || host.endsWith(".youtube.com")) {
      return u.searchParams.has("v") || path.startsWith("/shorts/");
    }
    if (host.startsWith("music.yandex.")) {
      return path.includes("/track/");
    }
    if (host === "vk.com" || host === "m.vk.com" || host === "vk.ru" || host === "m.vk.ru") {
      return /\/audio-?\d+_\d+/.test(path);
    }
  } catch {
    return false;
  }
  return false;
}

export function useSearchExecution(
  query: string,
  provider: string,
  category: SearchCategory,
  lang: Lang,
  isOffline = false,
) {
  const queryClient = useQueryClient();
  const trimmed = query.trim();
  const [debouncedQuery, setDebouncedQuery] = useState(trimmed);

  useEffect(() => {
    if (!trimmed) {
      setDebouncedQuery("");
      return;
    }
    const timer = window.setTimeout(() => {
      setDebouncedQuery(trimmed);
    }, 300);
    return () => window.clearTimeout(timer);
  }, [trimmed]);

  const enabled = Boolean(debouncedQuery) && !isOffline;

  const searchQuery = useQuery<SearchQueryResult>({
    queryKey: queryKeys.searchQuery(category, provider, debouncedQuery),
    enabled,
    staleTime: 60_000,
    placeholderData: keepPreviousData,
    queryFn: async () => {
      // Прямой резолв ссылки на артиста (https://vesselmusic.fun/a/{provider}/{id} или vessel://artist/{provider}/{id})
      if (category === "all" || category === "artists") {
        const parsedArtist = parseArtistShareUrl(debouncedQuery);
        if (parsedArtist) {
          try {
            const resolved = await api.resolveArtistProfile(
              parsedArtist.name || "",
              parsedArtist.provider,
              parsedArtist.id,
            );
            const targetProvider = (resolved.target?.provider || parsedArtist.provider) as CollectionItem["provider"];
            const targetId = resolved.target?.id || parsedArtist.id;
            const artistCard: CollectionItem = {
              provider: targetProvider,
              id: targetId,
              kind: "artist",
              title: resolved.profile.name || parsedArtist.name || targetId,
              subtitle:
                formatAudienceLabel(
                  resolved.profile.monthly_listeners,
                  resolved.profile.followers,
                  lang,
                ) ?? "",
              artwork_url: resolved.profile.avatar_url ?? null,
              web_url: `https://vesselmusic.fun/a/${encodeURIComponent(targetProvider)}/${encodeURIComponent(targetId)}`,
              track_count: resolved.profile.popular_tracks?.length ?? 0,
            };
            return {
              ...EMPTY_SEARCH,
              collections: category === "artists" ? [artistCard] : [],
              allArtists: category === "all" ? [artistCard] : [],
              message: null,
            };
          } catch {
            // Падаем в обычный поиск, если артист недоступен.
          }
        }
      }

      // Прямой резолв ссылки на трек с любой из 6 платформ (вкл. Spotify, SoundCloud, Deezer, YT, Яндекс, VK и vessel://)
      if ((category === "all" || category === "tracks") && looksLikeDirectTrackUrl(debouncedQuery)) {
        try {
          const resolved = await api.resolveTrackUrl(debouncedQuery);
          return {
            ...EMPTY_SEARCH,
            results: category === "tracks" ? [resolved] : [],
            allTracks: category === "all" ? [resolved] : [],
            message: null,
          };
        } catch {
          // Если ссылка не распознана как трек (например, короткая ссылка вела на плейлист) — падаем в обычный поиск.
        }
      }

      if (category === "all") {
        let failed = false;
        const orEmpty = <T,>(fallback: T) => () => {
          failed = true;
          return fallback;
        };
        const [outcome, foundPlaylists, foundAlbums, foundArtists] = await Promise.all([
          api.search(debouncedQuery, provider).catch(orEmpty({ tracks: [] as TrackRef[], failures: [] as string[] })),
          api.searchCollections(debouncedQuery, "playlists", provider).catch(orEmpty([] as CollectionItem[])),
          api.searchCollections(debouncedQuery, "albums", provider).catch(orEmpty([] as CollectionItem[])),
          api.searchCollections(debouncedQuery, "artists", provider).catch(orEmpty([] as CollectionItem[])),
        ]);
        const mixed = mixSearchTracks(outcome.tracks);
        const allPlaylists = filterCollectionsByProvider(foundPlaylists, provider);
        const allAlbums = filterCollectionsByProvider(foundAlbums, provider);
        const allArtists = filterCollectionsByProvider(foundArtists, provider);
        const empty =
          mixed.length === 0 &&
          allArtists.length === 0 &&
          allPlaylists.length === 0 &&
          allAlbums.length === 0;
        // «Ничего не найдено» честно только тогда, когда все запросы дошли.
        if (empty && (failed || outcome.failures.length > 0)) throw new Error("search failed");
        return {
          results: [],
          collections: [],
          allTracks: mixed,
          allArtists,
          allPlaylists,
          allAlbums,
          message: empty ? t(lang, "search.noResults") : null,
        };
      }

      if (category === "tracks") {
        const outcome = await api.search(debouncedQuery, provider);
        const mixed = mixSearchTracks(outcome.tracks);
        if (mixed.length === 0 && outcome.failures.length > 0) throw new Error(outcome.failures.join("; "));
        const message =
          mixed.length === 0
            ? t(lang, "search.noResults")
            : outcome.failures.length > 0
              ? `${t(lang, "common.found")} ${mixed.length}, ${t(lang, "search.someUnavailable")}`
              : null;
        return {
          ...EMPTY_SEARCH,
          results: mixed,
          message,
        };
      }

      const kind =
        category === "playlists"
          ? "playlists"
          : category === "albums"
            ? "albums"
            : "artists";
      const found = await api.searchCollections(debouncedQuery, kind, provider);
      const filtered = filterCollectionsByProvider(found, provider);
      return {
        ...EMPTY_SEARCH,
        collections: filtered,
        message: filtered.length === 0 ? t(lang, "search.noResults") : null,
      };
    },
  });

  if (!trimmed || isOffline) {
    return {
      ...EMPTY_SEARCH,
      loading: false,
      error: null,
      retry: () => {},
    };
  }

  const isDebouncing = trimmed !== debouncedQuery;
  const loading = isDebouncing || searchQuery.isFetching;
  const data = searchQuery.data;

  // При переключении с вкладки "all" на конкретную категорию мгновенно показываем seed из кэша "all"
  const cachedAll =
    category !== "all"
      ? queryClient.getQueryData<SearchQueryResult>(
          queryKeys.searchQuery("all", provider, debouncedQuery),
        )
      : undefined;

  const results =
    category === "tracks"
      ? data && data.results.length > 0
        ? data.results
        : loading && cachedAll
          ? cachedAll.allTracks
          : data?.results ?? []
      : [];

  const collections =
    category === "playlists" || category === "albums" || category === "artists"
      ? data && data.collections.length > 0
        ? data.collections
        : loading && cachedAll
          ? category === "playlists"
            ? cachedAll.allPlaylists
            : category === "albums"
              ? cachedAll.allAlbums
              : cachedAll.allArtists
          : data?.collections ?? []
      : [];

  return {
    results,
    collections,
    allTracks: category === "all" ? data?.allTracks ?? [] : cachedAll?.allTracks ?? [],
    allArtists: category === "all" ? data?.allArtists ?? [] : cachedAll?.allArtists ?? [],
    allPlaylists: category === "all" ? data?.allPlaylists ?? [] : cachedAll?.allPlaylists ?? [],
    allAlbums: category === "all" ? data?.allAlbums ?? [] : cachedAll?.allAlbums ?? [],
    loading,
    message: searchQuery.isError ? null : data?.message ?? null,
    error: searchQuery.isError ? String(searchQuery.error) : null,
    retry: () => void searchQuery.refetch(),
  };
}
