import { useQuery } from "@tanstack/react-query";
import type { AccountState, TrackRef } from "../../api/types";
import * as api from "../../api/commands";
import { trackKey, parseActiveProviders } from "../../lib/utils";
import { queryKeys } from "../../lib/queryClient";

export function useSearchRecommendations(
  query: string,
  opts: {
    accountState: AccountState | null;
    library: TrackRef[];
    playlistsCount: number;
    serverOffline: boolean;
  },
) {
  const { accountState, library, playlistsCount, serverOffline } = opts;
  const accountKey =
    accountState?.kind === "authenticated"
      ? accountState.user_id
      : accountState?.kind || "signed_out";

  const recsQuery = useQuery<TrackRef[]>({
    queryKey: queryKeys.searchRecs(accountKey, library.length, playlistsCount),
    enabled: !query.trim() && !serverOffline,
    staleTime: 5 * 60_000,
    queryFn: async () => {
      const providersStr = await api.getRecommendationProviders().catch(() => "all");
      const activeProviders = parseActiveProviders(providersStr);
      let result: TrackRef[] = [];

      // 1. Быстрый и качественный единый Recommendation Core
      try {
        const homeRecs = await api.getHomeRecommendations(24, false, providersStr);
        if (Array.isArray(homeRecs) && homeRecs.length > 0) {
          result = homeRecs;
        }
      } catch (e) {
        console.warn("Search home recs error:", e);
      }

      // 2. Если мало треков, пробуем рекомендации волны
      if (result.length < 6) {
        try {
          const waveRecs = await api.getWaveRecommendations("favorites", 20, null, providersStr);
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
        for (const p of activeProviders) {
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

      return result;
    },
  });

  return {
    recs: recsQuery.data ?? [],
    recsLoading: recsQuery.isLoading,
  };
}
