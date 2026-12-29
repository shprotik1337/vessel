import { useMemo } from "react";
import { useQuery } from "@tanstack/react-query";
import { useLibrary, usePlaybackState, useSession, useToastActions } from "../../store";
import { Artwork } from "../../components/Artwork";
import { LoadError } from "../../components/LoadError";
import type { MixItem } from "../../api/types";
import { isCacheablePersonalMixes } from "../../lib/homeCacheGuard";
import {
  HOME_MIXES_STORAGE_KEY,
  getHomeCacheEpoch,
  queryKeys,
  vesselQueryClient,
} from "../../lib/queryClient";
import * as api from "../../api/commands";
import { ScrollableCardRow } from "./HomeHelpers";

const MIXES_TTL_MS = 4 * 60 * 60 * 1000;

interface PersistedPersonalMixesEntry {
  accountKey: string;
  providersKey: string;
  mixes: MixItem[];
  ts: number;
}

let memPersonalMixes: PersistedPersonalMixesEntry | null | undefined = undefined;
let memPersonalMixesEpoch = -1;

function readPersistedPersonalMixes(
  accountKey: string,
  providersKey: string,
): { mixes: MixItem[]; ts: number } | null {
  try {
    const epoch = getHomeCacheEpoch();
    if (memPersonalMixes === undefined || memPersonalMixesEpoch !== epoch) {
      const raw = localStorage.getItem(HOME_MIXES_STORAGE_KEY);
      memPersonalMixes = raw ? (JSON.parse(raw) as PersistedPersonalMixesEntry) : null;
      memPersonalMixesEpoch = epoch;
    }
    const parsed = memPersonalMixes;
    if (
      !parsed ||
      parsed.accountKey !== accountKey ||
      parsed.providersKey !== providersKey ||
      !Array.isArray(parsed.mixes) ||
      !isCacheablePersonalMixes(parsed.mixes, false) ||
      typeof parsed.ts !== "number" ||
      Date.now() - parsed.ts > MIXES_TTL_MS
    ) {
      return null;
    }
    return { mixes: parsed.mixes, ts: parsed.ts };
  } catch {
    memPersonalMixes = null;
    return null;
  }
}

function writePersistedPersonalMixes(
  accountKey: string,
  providersKey: string,
  mixes: MixItem[],
  expectedEpoch?: number,
) {
  const epoch = getHomeCacheEpoch();
  if (expectedEpoch !== undefined && epoch !== expectedEpoch) {
    return;
  }
  const entry: PersistedPersonalMixesEntry = { accountKey, providersKey, mixes, ts: Date.now() };
  memPersonalMixes = entry;
  memPersonalMixesEpoch = epoch;
  try {
    localStorage.setItem(HOME_MIXES_STORAGE_KEY, JSON.stringify(entry));
  } catch {}
}

export function clearPersonalMixesCache() {
  memPersonalMixes = null;
  try {
    localStorage.removeItem(HOME_MIXES_STORAGE_KEY);
  } catch {}
  void vesselQueryClient.invalidateQueries({ queryKey: queryKeys.personalMixesAll() });
}

export function MixesBlockContent({
  lang,
  onOpenMix,
}: {
  lang: import("../../i18n").Lang;
  onOpenMix: (mix: MixItem) => void;
}) {
  const { serverOffline: isOffline, accountState } = useSession();
  const { library, playlists } = useLibrary();
  const { playTracks, setActiveMixContext } = usePlaybackState();
  const { showToast } = useToastActions();
  const accountKey =
    accountState?.kind === "authenticated"
      ? accountState.user_id
      : accountState?.kind || "signed_out";

  const totalPlaylistTracks = playlists.reduce((acc, p) => acc + (p.tracks?.length || 0), 0);
  const hasTasteProfile = library.length > 0 || totalPlaylistTracks > 0;

  const providersQuery = useQuery<string>({
    queryKey: queryKeys.recProviders(),
    staleTime: Infinity,
    gcTime: MIXES_TTL_MS,
    queryFn: () => api.getRecommendationProviders().then((p) => p || "all").catch(() => "all"),
  });
  const recProviders = providersQuery.data ?? null;

  const cacheEpoch = getHomeCacheEpoch();
  const persisted = useMemo(() => {
    if (!recProviders) return null;
    return readPersistedPersonalMixes(accountKey, recProviders);
  }, [accountKey, recProviders, cacheEpoch]);

  const mixesQuery = useQuery<MixItem[]>({
    queryKey: queryKeys.personalMixes(accountKey, recProviders ?? "all", hasTasteProfile),
    enabled: recProviders !== null && hasTasteProfile && !isOffline,
    staleTime: MIXES_TTL_MS,
    gcTime: MIXES_TTL_MS,
    initialData: persisted?.mixes,
    initialDataUpdatedAt: persisted?.ts,
    queryFn: async () => {
      const startEpoch = getHomeCacheEpoch();
      const res = await api.getPersonalMixes(false, recProviders || undefined);
      if (isCacheablePersonalMixes(res, isOffline)) {
        writePersistedPersonalMixes(accountKey, recProviders ?? "all", res, startEpoch);
      }
      return res;
    },
  });

  const mixes = mixesQuery.data ?? persisted?.mixes ?? [];
  const loadingMixes =
    (providersQuery.isLoading || mixesQuery.isLoading) && mixes.length === 0 && !isOffline;

  const handlePlayMix = (mix: MixItem) => {
    if (mix.tracks.length === 0) {
      showToast(lang === "ru" ? "Микс пуст" : "Mix is empty", true);
      return;
    }
    setActiveMixContext({ title: mix.title, artists: mix.relatedArtists, tracks: mix.tracks });
    void playTracks(mix.tracks, 0, false, { preserveMix: true });
  };

  const handleOpenMixItem = (mix: MixItem) => {
    onOpenMix?.(mix);
  };

  if (!hasTasteProfile) {
    return (
      <div className="section">
        <div className="home-section-head" style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
          <div className="home-section-title-wrap">
            <span className="home-section-title">{lang === "ru" ? "Персональные миксы" : "Personal Mixes"}</span>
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
          <span className="home-section-title">{lang === "ru" ? "Персональные миксы" : "Personal Mixes"}</span>
          <span className="home-section-sub">
            {lang === "ru"
              ? "Собраны на основе любимых артистов"
              : "Assembled based on your top artists"}
          </span>
        </div>
      </div>

      {!loadingMixes && mixes.length === 0 && isOffline ? (
        <div className="vessel-offline-banner">
          <div className="vessel-offline-banner-text">
            <div className="vessel-offline-banner-title">
              {lang === "ru" ? "Персональные миксы недоступны в офлайн-режиме" : "Personal mixes are unavailable offline"}
            </div>
            <div className="vessel-offline-banner-sub">
              {lang === "ru"
                ? "Нет подключения к серверу Vessel — миксы появятся автоматически при подключении."
                : "No connection to Vessel Server — mixes will load automatically once reconnected."}
            </div>
          </div>
        </div>
      ) : mixesQuery.isError && mixes.length === 0 ? (
        <LoadError lang={lang} onRetry={() => void mixesQuery.refetch()} />
      ) : (
        <ScrollableCardRow hasMore={false}>
          {loadingMixes && mixes.length === 0 ? (
            Array.from({ length: 12 }).map((_, i) => (
              <div key={`mix-skel-${i}`} className="home-mix-skeleton-card">
                <div className="home-mix-skeleton-cover">
                  <div className="home-mix-skeleton-pill" />
                </div>
                <div className="home-mix-skeleton-artists" />
              </div>
            ))
          ) : mixes.length === 0 ? (
            <div className="home-empty-notice" style={{ padding: "24px 0", color: "var(--text3)", fontSize: "13px" }}>
              {lang === "ru" ? "Добавьте больше треков в медиатеку для составления миксов" : "Add more tracks to your library to generate mixes"}
            </div>
          ) : (
            mixes.map((mix) => (
              <div
                key={mix.id}
                className="home-mix-card"
                onClick={() => handleOpenMixItem(mix)}
                title={`MIX ${mix.id} — ${mix.relatedArtists.join(", ")}`}
                style={{ "--mix-color": mix.pillColor, "--mix-text": mix.pillTextColor } as React.CSSProperties}
              >
                <div className="home-mix-cover-wrap">
                  <Artwork url={mix.coverUrl} alt={mix.title} seed={mix.id} className="home-mix-cover-img" />
                  <div
                    className="home-mix-pill"
                    style={{ backgroundColor: mix.pillColor, color: mix.pillTextColor }}
                  >
                    <span>{mix.title}</span>
                  </div>
                  <div className="home-rec-play-overlay">
                    <button
                      type="button"
                      className="home-rec-play-btn"
                      onClick={(e) => {
                        e.stopPropagation();
                        handlePlayMix(mix);
                      }}
                      title={lang === "ru" ? "Слушать микс" : "Play mix"}
                    >
                      <svg width="18" height="18" viewBox="0 0 24 24" fill="#000000" style={{ marginLeft: "2px" }}>
                        <polygon points="6,4 20,12 6,20" />
                      </svg>
                    </button>
                  </div>
                </div>
                <div className="home-mix-artists">{mix.relatedArtists.join(", ")}</div>
              </div>
            ))
          )}
        </ScrollableCardRow>
      )}
    </div>
  );
}
