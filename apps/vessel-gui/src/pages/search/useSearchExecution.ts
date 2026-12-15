import { useEffect, useRef, useState } from "react";
import type { CollectionItem, TrackRef } from "../../api/types";
import * as api from "../../api/commands";
import { t, type Lang } from "../../i18n";
import type { SearchCategory } from "./searchTypes";
import { mixSearchTracks, filterCollectionsByProvider } from "./searchUtils";

export function useSearchExecution(
  query: string,
  provider: string,
  category: SearchCategory,
  lang: Lang,
  isOffline = false
) {
  // Main results for mono-category
  const [results, setResults] = useState<TrackRef[]>([]);
  const [collections, setCollections] = useState<CollectionItem[]>([]);
  const [collectionsKind, setCollectionsKind] = useState<"playlists" | "albums" | "artists" | null>(
    null,
  );

  const [allKey, setAllKey] = useState<string>("");
  const currentKey = `${query.trim()}|${provider}`;

  // Composite results for "all"
  const [allTracks, setAllTracks] = useState<TrackRef[]>([]);
  const [allArtists, setAllArtists] = useState<CollectionItem[]>([]);
  const [allPlaylists, setAllPlaylists] = useState<CollectionItem[]>([]);
  const [allAlbums, setAllAlbums] = useState<CollectionItem[]>([]);

  const [loading, setLoading] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const debounce = useRef<number | undefined>(undefined);
  const searchSeqRef = useRef<number>(0);

  useEffect(() => {
    if (debounce.current) window.clearTimeout(debounce.current);
    const seq = ++searchSeqRef.current;
    const q = query.trim();
    if (!q || isOffline) {
      setResults([]);
      setCollections([]);
      setCollectionsKind(null);
      setAllKey("");
      setAllTracks([]);
      setAllArtists([]);
      setAllPlaylists([]);
      setAllAlbums([]);
      setMessage(null);
      setError(null);
      setLoading(false);
      return;
    }

    setLoading(true);
    setError(null);

    debounce.current = window.setTimeout(async () => {
      try {
        if (category === "all") {
          const [outcome, foundPlaylists, foundAlbums, foundArtists] = await Promise.all([
            api.search(q, provider).catch(() => ({ tracks: [], failures: [] })),
            api.searchCollections(q, "playlists", provider).catch(() => []),
            api.searchCollections(q, "albums", provider).catch(() => []),
            api.searchCollections(q, "artists", provider).catch(() => []),
          ]);
          if (searchSeqRef.current !== seq) return;
          const mixed = mixSearchTracks(outcome.tracks);
          setAllKey(`${q}|${provider}`);
          setAllTracks(mixed);
          setAllPlaylists(filterCollectionsByProvider(foundPlaylists, provider));
          setAllAlbums(filterCollectionsByProvider(foundAlbums, provider));
          setAllArtists(filterCollectionsByProvider(foundArtists, provider));
          if (
            mixed.length === 0 &&
            foundArtists.length === 0 &&
            foundPlaylists.length === 0 &&
            foundAlbums.length === 0
          ) {
            setMessage(t(lang, "search.noResults"));
          } else {
            setMessage(null);
          }
        } else if (category === "tracks") {
          const outcome = await api.search(q, provider);
          if (searchSeqRef.current !== seq) return;
          const mixed = mixSearchTracks(outcome.tracks);
          setResults(mixed);
          if (mixed.length === 0) {
            setMessage(
              outcome.failures.length > 0
                ? outcome.failures.join("; ")
                : t(lang, "search.noResults")
            );
          } else {
            setMessage(
              outcome.failures.length > 0
                ? `${t(lang, "common.found")} ${mixed.length}, ${t(lang, "search.someUnavailable")}`
                : null
            );
          }
        } else {
          const kind =
            category === "playlists"
              ? "playlists"
              : category === "albums"
              ? "albums"
              : "artists";
          const found = await api.searchCollections(q, kind, provider);
          if (searchSeqRef.current !== seq) return;
          const filtered = filterCollectionsByProvider(found, provider);
          setCollections(filtered);
          setCollectionsKind(kind);
          setMessage(filtered.length === 0 ? t(lang, "search.noResults") : null);
        }
      } catch (err) {
        if (searchSeqRef.current !== seq) return;
        setError(String(err));
        setResults([]);
        setCollections([]);
        setCollectionsKind(null);
        setAllKey("");
        setAllTracks([]);
        setAllArtists([]);
        setAllPlaylists([]);
        setAllAlbums([]);
      } finally {
        if (searchSeqRef.current === seq) {
          setLoading(false);
        }
      }
    }, 300);

    return () => {
      searchSeqRef.current += 1;
      if (debounce.current) window.clearTimeout(debounce.current);
    };
  }, [query, provider, category, lang, isOffline]);

  const sameAllSeed = allKey === currentKey;
  const matchedCollections =
    category === "playlists" || category === "albums" || category === "artists"
      ? collectionsKind === category
        ? collections
        : loading && sameAllSeed
          ? category === "playlists"
            ? allPlaylists
            : category === "albums"
              ? allAlbums
              : allArtists
          : []
      : collections;

  const matchedResults =
    category === "tracks"
      ? loading && results.length === 0 && sameAllSeed
        ? allTracks
        : results
      : results;

  return {
    results: matchedResults,
    collections: matchedCollections,
    allTracks,
    allArtists,
    allPlaylists,
    allAlbums,
    loading,
    message,
    error,
  };
}
