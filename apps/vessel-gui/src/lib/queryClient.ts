import { QueryClient } from "@tanstack/react-query";
import { onAppEvent } from "./appEvents.ts";
import { STORAGE_KEYS } from "./storageKeys.ts";

export const HOME_RECS_STORAGE_KEY = STORAGE_KEYS.HOME_RECS;
export const HOME_EXPLORE_STORAGE_KEY = STORAGE_KEYS.HOME_EXPLORE;
export const HOME_MIXES_STORAGE_KEY = STORAGE_KEYS.HOME_MIXES;
export const WAVE_CACHE_STORAGE_KEY = STORAGE_KEYS.WAVE_CACHE;

export const queryKeys = {
  recProviders: () => ["rec-providers"] as const,
  excludedRecPlaylists: () => ["excluded-rec-playlists"] as const,
  workshopAll: () => ["workshop"] as const,
  workshopList: (params: {
    kind: string;
    sort: string;
    q: string;
    isAuth: boolean;
  }) => ["workshop", params.kind, params.sort, params.q.toLowerCase(), params.isAuth] as const,
  artistAll: () => ["artist"] as const,
  artistProfile: (artist: string, provider: string | null, artistId: string | null) =>
    ["artist", "profile", (provider || "any").toLowerCase().trim(), artistId ?? "", artist.toLowerCase().trim()] as const,
  artistExtras: (name: string) => ["artist", "extras", name.toLowerCase().trim()] as const,
  artistAllTracks: (provider: string, id: string) => ["artist", "all-tracks", provider, id] as const,
  artistBioFallback: (name: string, lang: string) =>
    ["artist", "bio-fallback", lang, name.toLowerCase().trim()] as const,
  searchAll: () => ["search"] as const,
  searchQuery: (category: string, provider: string, q: string) =>
    ["search", "query", category, provider, q] as const,
  searchRecs: (accountKey: string, providers: string) =>
    ["search", "recs", accountKey, providers] as const,
  charts: (limit: number) => ["home", "charts", limit] as const,
  currentlyListening: () => ["home", "currently-listening"] as const,
  exploreAll: () => ["home", "explore"] as const,
  explore: (accountKey: string, providers: string) =>
    ["home", "explore", accountKey, providers] as const,
  personalMixesAll: () => ["home", "personal-mixes"] as const,
  personalMixes: (accountKey: string, providers: string, hasTaste: boolean) =>
    ["home", "personal-mixes", accountKey, providers, hasTaste] as const,
  homeRecsAll: () => ["home", "recs"] as const,
  homeRecs: (accountKey: string, providers: string, hasTaste: boolean) =>
    ["home", "recs", accountKey, providers, hasTaste] as const,
  communityOverviewAll: () => ["community", "overview"] as const,
  communityOverview: (userId: string | null) =>
    ["community", "overview", userId ?? "guest"] as const,
};

export function createVesselQueryClient(): QueryClient {
  return new QueryClient({
    defaultOptions: {
      queries: {
        retry: false,
        refetchOnWindowFocus: false,
        refetchOnReconnect: false,
        staleTime: 60_000,
        gcTime: 15 * 60_000,
      },
    },
  });
}

let homeCacheEpoch = 0;
export function getHomeCacheEpoch(): number {
  return homeCacheEpoch;
}

function clearPersistedHomeCaches(): void {
  homeCacheEpoch += 1;
  try {
    if (typeof localStorage !== "undefined") {
      localStorage.removeItem(HOME_RECS_STORAGE_KEY);
      localStorage.removeItem(HOME_EXPLORE_STORAGE_KEY);
      localStorage.removeItem(HOME_MIXES_STORAGE_KEY);
    }
  } catch {}
}

export function invalidateHomeRecommendationCaches(
  client: QueryClient = vesselQueryClient,
): void {
  clearPersistedHomeCaches();
  void client.invalidateQueries({ queryKey: queryKeys.recProviders() });
  void client.invalidateQueries({ queryKey: queryKeys.excludedRecPlaylists() });
  void client.invalidateQueries({ queryKey: queryKeys.homeRecsAll() });
  void client.invalidateQueries({ queryKey: queryKeys.exploreAll() });
  void client.invalidateQueries({ queryKey: queryKeys.personalMixesAll() });
  void client.invalidateQueries({ queryKey: ["search", "recs"] });
}

/**
 * Подключает единую инвалидацию/очистку QueryClient на глобальные события приложения:
 * - `vessel:account-changed` → полная очистка кэша (`client.clear()`), чтобы не утекли чужие данные;
 * - `vessel:server-reconnected` → инвалидация всех активных запросов;
 * - `vessel:providers-changed` / `vessel:taste-changed` → сброс рекомендательных кэшей.
 */
export function attachVesselQueryLifecycle(client: QueryClient): () => void {
  const offAccount = onAppEvent("vessel:account-changed", () => {
    clearPersistedHomeCaches();
    client.clear();
  });

  const offReconnected = onAppEvent("vessel:server-reconnected", () => {
    void client.invalidateQueries({
      predicate: (query) => {
        const root = query.queryKey[0];
        const sub = query.queryKey[1];
        const isLongLivedRec =
          (root === "home" && (sub === "recs" || sub === "explore" || sub === "personal-mixes")) ||
          (root === "search" && sub === "recs") ||
          root === "rec-providers";
        if (!isLongLivedRec) return true;
        if (query.state.status === "error") return true;
        const data = query.state.data;
        if (!data) return true;
        if (Array.isArray(data) && data.length === 0) return true;
        return false;
      },
    });
  });

  const offProviders = onAppEvent("vessel:providers-changed", (detail) => {
    if (typeof detail === "string" && detail.trim()) {
      client.setQueryData(queryKeys.recProviders(), detail);
    }
    invalidateHomeRecommendationCaches(client);
  });

  const offTaste = onAppEvent("vessel:taste-changed", () => {
    invalidateHomeRecommendationCaches(client);
  });

  return () => {
    offAccount();
    offReconnected();
    offProviders();
    offTaste();
  };
}

export const vesselQueryClient = createVesselQueryClient();

if (typeof window !== "undefined") {
  attachVesselQueryLifecycle(vesselQueryClient);
}
