import { useMemo } from "react";
import { useQuery } from "@tanstack/react-query";
import type { AccountState, TrackRef } from "../../api/types";
import * as api from "../../api/commands";
import { trackKey, parseActiveProviders, normalizeProvider } from "../../lib/utils";
import { isCacheableHomeRecs } from "../../lib/homeCacheGuard";
import {
  getHomeCacheEpoch,
  queryKeys,
  readSharedPersistedHomeRecs,
  writeSharedPersistedHomeRecs,
} from "../../lib/queryClient";

const SEARCH_RECS_TTL_MS = 4 * 60 * 60 * 1000;

function readPersistedSearchRecs(
  accountKey: string,
  providersKey: string,
  activeProviders: string[],
): { tracks: TrackRef[]; ts: number } | null {
  return readSharedPersistedHomeRecs<TrackRef>(
    accountKey,
    providersKey,
    SEARCH_RECS_TTL_MS,
    (tracks) =>
      isCacheableHomeRecs(tracks, false) &&
      (activeProviders.length === 0 ||
        tracks.every((t) => activeProviders.includes(normalizeProvider(t.provider)))),
  );
}

function writePersistedSearchRecs(
  accountKey: string,
  providersKey: string,
  tracks: TrackRef[],
  expectedEpoch?: number,
) {
  writeSharedPersistedHomeRecs(accountKey, providersKey, tracks, expectedEpoch);
}

export function useSearchRecommendations(
  query: string,
  opts: {
    accountState: AccountState | null;
    library: TrackRef[];
    playlistsCount?: number;
    serverOffline: boolean;
  },
) {
  const { accountState, library, serverOffline } = opts;
  const accountKey =
    accountState?.kind === "authenticated"
      ? accountState.user_id
      : accountState?.kind || "signed_out";

  const providersQuery = useQuery<string>({
    queryKey: queryKeys.recProviders(),
    staleTime: Infinity,
    gcTime: SEARCH_RECS_TTL_MS,
    queryFn: () => api.getRecommendationProviders().then((p) => p || "all").catch(() => "all"),
  });
  const providersStr = providersQuery.data ?? null;
  const activeProviders = useMemo(
    () => (providersStr ? parseActiveProviders(providersStr) : []),
    [providersStr],
  );

  const cacheEpoch = getHomeCacheEpoch();
  const persisted = useMemo(() => {
    if (!providersStr) return null;
    return readPersistedSearchRecs(accountKey, providersStr, activeProviders);
  }, [accountKey, providersStr, activeProviders, cacheEpoch]);

  const recsQuery = useQuery<TrackRef[]>({
    queryKey: queryKeys.searchRecs(accountKey, providersStr ?? "all"),
    enabled: !query.trim() && !serverOffline && providersStr !== null,
    staleTime: SEARCH_RECS_TTL_MS,
    gcTime: SEARCH_RECS_TTL_MS,
    initialData: persisted?.tracks,
    initialDataUpdatedAt: persisted?.ts,
    queryFn: async () => {
      const startEpoch = getHomeCacheEpoch();
      const effectiveProviders = providersStr || "all";
      const parsedProviders = parseActiveProviders(effectiveProviders);
      let result: TrackRef[] = [];

      // 1. Быстрый и качественный единый Recommendation Core (с 4ч кэшем на клиенте и сервере)
      try {
        const homeRecs = await api.getHomeRecommendations(24, false, effectiveProviders);
        if (Array.isArray(homeRecs) && homeRecs.length > 0) {
          result = homeRecs;
        }
      } catch (e) {
        console.warn("Search home recs error:", e);
      }

      // 2. Если мало треков, пробуем рекомендации волны
      if (result.length < 6) {
        try {
          const waveRecs = await api.getWaveRecommendations("favorites", 20, null, effectiveProviders);
          if (Array.isArray(waveRecs) && waveRecs.length > 0) {
            for (const t of waveRecs) {
              if (t && !result.some((r) => trackKey(r) === trackKey(t))) {
                result.push(t);
              }
            }
          }
        } catch {}
      }

      // 3. Если всё ещё мало, пробуем getRelated от недавних любимых треков
      if (result.length < 6 && library.length > 0) {
        const seeds = library.slice(0, 4);
        for (const s of seeds) {
          if (result.length >= 18) break;
          try {
            const rel = await api.getRelated(s, 6);
            if (Array.isArray(rel)) {
              for (const t of rel) {
                if (t && !result.some((r) => trackKey(r) === trackKey(t))) {
                  result.push(t);
                }
              }
            }
          } catch {}
        }
      }

      // 4. Если всё ещё пусто, ищем популярные хиты по активным сервисам
      if (result.length < 6) {
        for (const p of parsedProviders) {
          if (result.length >= 18) break;
          try {
            const chartSearch = await api.search("Top Hits", p);
            if (chartSearch?.tracks && chartSearch.tracks.length > 0) {
              for (const t of chartSearch.tracks) {
                if (result.length >= 18) break;
                if (!result.some((r) => trackKey(r) === trackKey(t))) {
                  result.push(t);
                }
              }
            }
          } catch {}
        }
      }

      if (isCacheableHomeRecs(result, serverOffline)) {
        writePersistedSearchRecs(accountKey, effectiveProviders, result, startEpoch);
      }

      return result;
    },
  });

  return {
    recs: recsQuery.data ?? persisted?.tracks ?? [],
    recsLoading: (providersQuery.isLoading || recsQuery.isLoading) && !(recsQuery.data ?? persisted?.tracks)?.length,
  };
}
