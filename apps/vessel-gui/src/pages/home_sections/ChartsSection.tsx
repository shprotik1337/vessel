import { useEffect, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { useLibrary, useNavigation, usePlaybackState, useSession, useToastActions } from "../../store";
import { queryKeys } from "../../lib/queryClient";
import { Artwork } from "../../components/Artwork";
import { MiniContextMenu, type MiniContextMenuState } from "../../components/MiniContextMenu";
import { ThemeSlot } from "../../themes/ThemeSlot";
import {
  canPlay,
  filterValidArtists,
  resolveArtworkUrl,
  trackKey,
} from "../../lib/utils";
import type {
  PlatformChartAlbum,
  PlatformChartArtist,
  PlatformChartPlaylist,
  PlatformChartsResponse,
  PlatformChartTrack,
  Playlist,
  ProviderKind,
} from "../../api/types";
import type { Lang } from "../../i18n";
import * as api from "../../api/commands";
import { STORAGE_KEYS } from "../../lib/storageKeys";

const CHARTS_CACHE_KEY = STORAGE_KEYS.PLATFORM_CHARTS;
const CHARTS_TS_KEY = STORAGE_KEYS.PLATFORM_CHARTS_TS;
const CHARTS_TTL_MS = 5 * 60 * 1000;
// Размер рамки задаёт CSS (.vessel-chart-art), у тем он свой: обложка обязана её заполнять.
const CHART_ART_FILL: React.CSSProperties = { width: "100%", height: "100%" };
const PREVIEW_CACHE_TTL_MS = 5 * 60 * 1000;
const chartPreviewCache = new Map<string, { playlist: Playlist; expiresAt: number }>();
let activeChartOpenSeq = 0;

function getCachedChartPreview(key: string): Playlist | null {
  const entry = chartPreviewCache.get(key);
  if (!entry) return null;
  if (Date.now() > entry.expiresAt) {
    chartPreviewCache.delete(key);
    return null;
  }
  return entry.playlist;
}

function setCachedChartPreview(key: string, playlist: Playlist) {
  if (chartPreviewCache.size > 40) {
    const firstKey = chartPreviewCache.keys().next().value;
    if (firstKey) chartPreviewCache.delete(firstKey);
  }
  chartPreviewCache.set(key, {
    playlist,
    expiresAt: Date.now() + PREVIEW_CACHE_TTL_MS,
  });
}

function readCachedCharts(): PlatformChartsResponse | null {
  try {
    const raw = localStorage.getItem(CHARTS_CACHE_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as PlatformChartsResponse;
    if (!parsed || typeof parsed !== "object") return null;
    return {
      tracks: Array.isArray(parsed.tracks) ? parsed.tracks : [],
      playlists: Array.isArray(parsed.playlists) ? parsed.playlists : [],
      artists: Array.isArray(parsed.artists) ? parsed.artists : [],
      albums: Array.isArray(parsed.albums) ? parsed.albums : [],
      updated_at_ms: Number(parsed.updated_at_ms) || 0,
    };
  } catch {
    return null;
  }
}

function readChartsTimestamp(): number {
  try {
    return Number(localStorage.getItem(CHARTS_TS_KEY)) || 0;
  } catch {
    return 0;
  }
}

function writeCachedCharts(data: PlatformChartsResponse) {
  try {
    localStorage.setItem(CHARTS_CACHE_KEY, JSON.stringify(data));
    localStorage.setItem(CHARTS_TS_KEY, String(Date.now()));
  } catch {}
}

function pluralRu(n: number, one: string, few: string, many: string): string {
  const mod10 = n % 10;
  const mod100 = n % 100;
  if (mod10 === 1 && mod100 !== 11) return one;
  if (mod10 >= 2 && mod10 <= 4 && (mod100 < 12 || mod100 > 14)) return few;
  return many;
}

function formatCompactPlays(count: number, lang: Lang): string {
  const safe = Math.max(0, Math.floor(count));
  if (lang === "ru") {
    if (safe >= 1_000_000) {
      const m = (safe / 1_000_000).toFixed(1).replace(".", ",").replace(/,0$/, "");
      return `${m} млн прослушиваний`;
    }
    if (safe >= 1_000) {
      const k = (safe / 1_000).toFixed(1).replace(".", ",").replace(/,0$/, "");
      return `${k} тыс. прослушиваний`;
    }
    return `${safe} ${pluralRu(safe, "прослушивание", "прослушивания", "прослушиваний")}`;
  }
  if (safe >= 1_000_000) {
    return `${(safe / 1_000_000).toFixed(1).replace(/\.0$/, "")}M plays`;
  }
  if (safe >= 1_000) {
    return `${(safe / 1_000).toFixed(1).replace(/\.0$/, "")}K plays`;
  }
  return `${safe} ${safe === 1 ? "play" : "plays"}`;
}

function providerDisplayName(provider?: ProviderKind | null): string {
  switch (provider) {
    case "spotify":
      return "Spotify";
    case "deezer":
      return "Deezer";
    case "youtube_music":
    case "you_tube_music":
      return "YouTube Music";
    case "soundcloud":
      return "SoundCloud";
    case "yandex_music":
      return "Яндекс Музыка";
    case "vk_music":
      return "VK Музыка";
    default:
      return "Vessel";
  }
}

function ChartRankCell({ rank }: { rank: number }) {
  return (
    <div className="vessel-chart-rank-cell">
      <span className={`vessel-chart-rank-num${rank <= 3 ? " top" : ""}`}>{rank}</span>
    </div>
  );
}

function ChartArtistAvatar({ name, avatarUrl }: { name: string; avatarUrl?: string | null }) {
  const [failed, setFailed] = useState(false);
  const resolved = resolveArtworkUrl(avatarUrl);
  const letter = (name.trim().slice(0, 1) || "?").toUpperCase();

  useEffect(() => {
    setFailed(false);
  }, [resolved]);

  return (
    <div className="vessel-chart-art round">
      {resolved && !failed ? (
        <img
          src={resolved}
          alt={name}
          loading="lazy"
          decoding="async"
          onError={() => setFailed(true)}
        />
      ) : (
        <span className="vessel-chart-artist-initial">{letter}</span>
      )}
    </div>
  );
}

function ChartPlaylistThumb({
  title,
  coverUrl,
  mosaic,
}: {
  title: string;
  coverUrl?: string | null;
  mosaic?: string[];
}) {
  const validMosaic = (mosaic ?? []).filter(Boolean).slice(0, 4);

  if (coverUrl) {
    return (
      <div className="vessel-chart-art">
        <Artwork url={coverUrl} alt={title} size={40} seed={title.length} style={CHART_ART_FILL} />
      </div>
    );
  }
  if (validMosaic.length >= 2) {
    const tiles =
      validMosaic.length === 4
        ? validMosaic
        : [
            validMosaic[0],
            validMosaic[1],
            validMosaic[2] ?? validMosaic[1],
            validMosaic[3] ?? validMosaic[0],
          ];
    return (
      <div className="vessel-chart-art">
        <div className="vessel-chart-mosaic">
          {tiles.map((u, idx) => {
            const src = resolveArtworkUrl(u);
            return src ? (
              <img key={`${u}-${idx}`} src={src} alt="" loading="lazy" decoding="async" />
            ) : (
              <span key={idx} className="vessel-chart-mosaic-empty" />
            );
          })}
        </div>
      </div>
    );
  }
  if (validMosaic.length === 1) {
    return (
      <div className="vessel-chart-art">
        <Artwork url={validMosaic[0]} alt={title} size={40} seed={title.length} style={CHART_ART_FILL} />
      </div>
    );
  }
  return (
    <div className="vessel-chart-art vessel-chart-art-fallback">
      <svg
        width="16"
        height="16"
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
        aria-hidden="true"
      >
        <path d="M9 18V5l12-2v13" />
        <circle cx="6" cy="18" r="3" />
        <circle cx="18" cy="16" r="3" />
      </svg>
    </div>
  );
}

export function ChartsSection({
  nowKey,
  isLive,
  lang,
}: {
  nowKey: string | null;
  isLive: boolean;
  lang: Lang;
}) {
  const { serverOffline: isOffline } = useSession();
  const { playTracks } = usePlaybackState();
  const { navigateTo, goBack } = useNavigation();
  const { playlists, setExternalPlaylist } = useLibrary();
  const { showToast } = useToastActions();
  const [openingKey, setOpeningKey] = useState<string | null>(null);
  const [menu, setMenu] = useState<MiniContextMenuState | null>(null);

  // Возврат на Главную инвалидирует любые незавершённые оптимистичные открытия прошлых кликов
  useEffect(() => {
    activeChartOpenSeq += 1;
  }, []);

  const chartsQuery = useQuery<PlatformChartsResponse | null>({
    queryKey: queryKeys.charts(10),
    enabled: !isOffline,
    staleTime: CHARTS_TTL_MS,
    refetchInterval: isOffline ? false : CHARTS_TTL_MS,
    initialData: () => readCachedCharts() ?? undefined,
    initialDataUpdatedAt: () => readChartsTimestamp() || undefined,
    queryFn: async () => {
      const live = await api.getPlatformCharts(10);
      if (live) {
        writeCachedCharts(live);
        return live;
      }
      return readCachedCharts();
    },
  });

  const charts = chartsQuery.data ?? readCachedCharts();
  const loading = chartsQuery.isLoading && !charts;

  const hasAnyData = Boolean(
    charts &&
      (charts.tracks.length > 0 ||
        charts.playlists.length > 0 ||
        charts.artists.length > 0 ||
        charts.albums.length > 0),
  );

  if (loading && !hasAnyData) {
    return (
      <section className="vessel-charts-section">
        <ThemeSlot name="charts.masthead" updatedAtMs={0} />
        <div className="vessel-charts-head">
          <h2 className="sec-title vessel-charts-title">
            {lang === "ru" ? "Чарты" : "Charts"}
          </h2>
        </div>
        <div className="vessel-charts-wrap">
          <div className="vessel-charts-grid">
            {[0, 1, 2, 3].map((col) => (
              <div key={col} className="vessel-charts-col">
                <div className="vessel-charts-col-title-skel" />
                {Array.from({ length: 6 }).map((_, idx) => (
                  <div key={idx} className="vessel-chart-row-skel" />
                ))}
              </div>
            ))}
          </div>
        </div>
      </section>
    );
  }

  if (!charts || !hasAnyData) {
    if (isOffline) {
      return (
        <section className="vessel-charts-section">
          <ThemeSlot name="charts.masthead" updatedAtMs={0} />
          <div className="vessel-charts-head">
            <h2 className="sec-title vessel-charts-title">
              {lang === "ru" ? "Чарты" : "Charts"}
            </h2>
          </div>
          <div className="vessel-offline-banner">
            <div className="vessel-offline-banner-text">
              <div className="vessel-offline-banner-title">
                {lang === "ru" ? "Чарты недоступны в офлайн-режиме" : "Charts are unavailable offline"}
              </div>
              <div className="vessel-offline-banner-sub">
                {lang === "ru"
                  ? "Нет подключения к серверу Vessel. Чарты загрузятся автоматически при восстановлении связи."
                  : "No connection to Vessel Server. Charts will load automatically once reconnected."}
              </div>
            </div>
          </div>
        </section>
      );
    }
    return null;
  }

  const chartTrackList = charts.tracks.map((entry) => entry.track);

  const openChartPlaylist = async (item: PlatformChartPlaylist) => {
    if (isOffline) {
      showToast(lang === "ru" ? "Недоступно в офлайн-режиме" : "Unavailable offline", true);
      return;
    }
    // Если это личный плейлист пользователя Vessel и он уже есть в библиотеке — открываем мгновенно
    if (item.kind === "vessel") {
      const ownSaved = playlists.find((p) => p.id === item.id);
      if (ownSaved) {
        navigateTo("playlist", { playlistId: ownSaved.id });
        return;
      }
    }
    const seq = ++activeChartOpenSeq;
    const busyId = `pl:${item.kind}:${item.id}`;
    setOpeningKey(busyId);
    const abortPending = () => {
      setExternalPlaylist((prev) => {
        if (prev?._loadToken === seq) {
          queueMicrotask(() => goBack());
          return null;
        }
        return prev;
      });
    };
    try {
      if (item.kind === "external" && item.source_url) {
        const cacheKey = `ext:${item.source_url}`;
        const cached = getCachedChartPreview(cacheKey);
        if (cached) {
          setExternalPlaylist(cached);
          navigateTo("playlist", { playlistId: "external" });
          return;
        }
        // Мгновенный переход на экран плейлиста со скелетоном треков
        setExternalPlaylist({
          id: "external",
          title: item.title,
          description: "",
          cover_url: item.cover_url || item.mosaic_artworks?.[0] || null,
          source_url: item.source_url,
          artist_name: item.author_name || null,
          author_url: item.author_url || null,
          author_id: null,
          is_album: false,
          is_public: true,
          tracks: [],
          created_at_ms: 0,
          updated_at_ms: 0,
          _loading: true,
          _loadToken: seq,
        });
        navigateTo("playlist", { playlistId: "external" });

        const pl = await api.previewPlaylistUrl(item.source_url);
        const resolved: Playlist = {
          ...pl,
          is_album: false,
          is_public: true,
          artist_name: pl.artist_name || item.author_name || null,
          author_url: pl.author_url || item.author_url || null,
          author_id: null,
          _loading: false,
        };
        setCachedChartPreview(cacheKey, resolved);
        if (activeChartOpenSeq === seq) {
          setExternalPlaylist((prev) => (prev?._loadToken === seq ? resolved : prev));
        }
      } else if (item.kind === "vessel") {
        setExternalPlaylist({
          id: item.id,
          title: item.title,
          description: "",
          cover_url: item.cover_url || item.mosaic_artworks?.[0] || null,
          source_url: null,
          artist_name: item.author_name || null,
          author_url: null,
          author_id: item.author_id || null,
          is_album: false,
          is_public: true,
          tracks: [],
          created_at_ms: 0,
          updated_at_ms: 0,
          _loading: true,
          _loadToken: seq,
        });
        navigateTo("playlist", { playlistId: "external" });

        const resp = await api.getPublicPlaylist(item.id);
        if (activeChartOpenSeq === seq) {
          const resolved: Playlist = {
            ...resp.playlist,
            source_url: null,
            is_album: false,
            is_public: true,
            artist_name: resp.author_name || resp.playlist.artist_name || null,
            author_id: resp.author_id || item.author_id || null,
            author_url: null,
            _loading: false,
          };
          setExternalPlaylist((prev) => (prev?._loadToken === seq ? resolved : prev));
        }
      }
    } catch {
      if (activeChartOpenSeq === seq) {
        abortPending();
      }
      showToast(
        lang === "ru" ? "Не удалось открыть плейлист" : "Could not open playlist",
        true,
      );
    } finally {
      if (activeChartOpenSeq === seq) {
        setOpeningKey(null);
      }
    }
  };

  const openChartAlbum = async (item: PlatformChartAlbum) => {
    if (isOffline) {
      showToast(lang === "ru" ? "Недоступно в офлайн-режиме" : "Unavailable offline", true);
      return;
    }
    // 1. Проверяем, нет ли альбома уже в локальной библиотеке (0 мс)
    const savedAlbum = playlists.find((p) => {
      if (!p.is_album) return false;
      if (item.album_url && p.source_url === item.album_url) return true;
      return (
        p.title.trim().toLowerCase() === item.title.trim().toLowerCase() &&
        (p.artist_name || p.tracks?.[0]?.artists?.[0] || "").trim().toLowerCase() ===
          item.artist_name.trim().toLowerCase()
      );
    });
    if (savedAlbum) {
      navigateTo("playlist", { playlistId: savedAlbum.id });
      return;
    }

    // 2. Проверяем клиентский 5-мин кэш превью (0 мс)
    const cacheKey = item.album_url ? `alb:${item.album_url}` : `alb:${item.album_key}`;
    const cached = getCachedChartPreview(cacheKey);
    if (cached) {
      setExternalPlaylist(cached);
      navigateTo("playlist", { playlistId: "external" });
      return;
    }

    // 3. Мгновенный переход на страницу альбома с обложкой и скелетоном треков
    const seq = ++activeChartOpenSeq;
    const busyId = `alb:${item.album_key}`;
    setOpeningKey(busyId);
    const abortPending = () => {
      setExternalPlaylist((prev) => {
        if (prev?._loadToken === seq) {
          queueMicrotask(() => goBack());
          return null;
        }
        return prev;
      });
    };
    setExternalPlaylist({
      id: "external",
      title: item.title,
      description: "",
      cover_url: item.artwork_url || null,
      source_url: item.album_url || null,
      artist_name: item.artist_name || null,
      author_url: null,
      author_id: null,
      is_album: true,
      is_public: false,
      tracks: [],
      created_at_ms: 0,
      updated_at_ms: 0,
      _loading: true,
      _loadToken: seq,
    });
    navigateTo("playlist", { playlistId: "external" });

    try {
      let targetUrl = item.album_url || null;
      if (!targetUrl) {
        const query = `${item.title} ${item.artist_name}`.trim();
        const matches = await api.searchCollections(
          query,
          "albums",
          item.provider && item.provider !== "local" && item.provider !== "spotify"
            ? item.provider
            : undefined,
        );
        targetUrl = matches[0]?.web_url ?? null;
      }
      if (!targetUrl) {
        if (activeChartOpenSeq === seq) {
          abortPending();
        }
        showToast(
          lang === "ru" ? "Не удалось открыть альбом" : "Could not open album",
          true,
        );
        return;
      }
      const pl = await api.previewPlaylistUrl(targetUrl);
      const resolved: Playlist = {
        ...pl,
        is_album: true,
        artist_name: pl.artist_name || item.artist_name,
        _loading: false,
      };
      setCachedChartPreview(cacheKey, resolved);
      if (targetUrl) {
        setCachedChartPreview(`alb:${targetUrl}`, resolved);
      }
      if (activeChartOpenSeq === seq) {
        setExternalPlaylist((prev) => (prev?._loadToken === seq ? resolved : prev));
      }
    } catch {
      if (activeChartOpenSeq === seq) {
        abortPending();
      }
      showToast(
        lang === "ru" ? "Не удалось открыть альбом" : "Could not open album",
        true,
      );
    } finally {
      if (activeChartOpenSeq === seq) {
        setOpeningKey(null);
      }
    }
  };

  const openChartArtist = (item: PlatformChartArtist) => {
    const isSpotify = item.provider === "spotify";
    const safeProvider =
      item.provider && item.provider !== "local"
        ? item.provider
        : undefined;
    navigateTo("artist", {
      artist: item.name,
      provider: safeProvider,
      artistId: isSpotify ? undefined : (item.artist_id ?? undefined),
    });
  };

  const renderTrackRow = (entry: PlatformChartTrack, idx: number) => {
    const tr = entry.track;
    const key = trackKey(tr);
    const isCurrent = nowKey != null && nowKey === key;
    const playing = isCurrent && isLive;
    const playable = canPlay(tr.capability);
    const validArtists = filterValidArtists(tr.artists);

    const handleRowClick = () => {
      if (!playable) return;
      if (isCurrent) {
        void api.togglePlayback();
      } else {
        void playTracks(chartTrackList, idx, false, { context: "other" });
      }
    };

    const handleOpenMenu = (e: React.MouseEvent, fromButton: boolean) => {
      e.preventDefault();
      e.stopPropagation();
      const rect = e.currentTarget.getBoundingClientRect();
      const x = fromButton ? rect.right + 4 : e.clientX;
      const y = fromButton ? rect.top : e.clientY;
      setMenu({
        track: tr,
        x: Math.max(12, Math.min(x, window.innerWidth - 216)),
        y: Math.max(12, Math.min(y, window.innerHeight - 260)),
        index: idx,
      });
    };

    return (
      <div
        key={`${key}-${entry.rank}`}
        className={`vessel-chart-row${isCurrent ? " active" : ""}${playing ? " playing" : ""}`}
        onClick={handleRowClick}
        onContextMenu={(e) => handleOpenMenu(e, false)}
        role="button"
        tabIndex={0}
        onKeyDown={(e) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            handleRowClick();
          }
        }}
      >
        <ChartRankCell rank={entry.rank} />
        <div className="vessel-chart-art">
          <Artwork
            url={tr.artwork_url}
            alt={tr.title}
            size={40}
            seed={tr.id.length}
            isPlaying={playing}
            onPlayClick={() => handleRowClick()}
            style={CHART_ART_FILL}
          />
        </div>
        <div className="vessel-chart-meta">
          <div className="vessel-chart-primary" title={tr.title}>
            {tr.title}
          </div>
          <div className="vessel-chart-secondary" title={validArtists.join(", ")}>
            {validArtists.length > 0
              ? validArtists.map((artist, aIdx) => (
                  <span key={`${artist}-${aIdx}`}>
                    <span
                      className="vessel-chart-artist-link"
                      onClick={(e) => {
                        e.stopPropagation();
                        navigateTo("artist", {
                          artist,
                          provider: tr.provider,
                        });
                      }}
                    >
                      {artist}
                    </span>
                    {aIdx < validArtists.length - 1 ? ", " : ""}
                  </span>
                ))
              : "—"}
          </div>
          <ThemeSlot
            name="charts.entry"
            rank={entry.rank}
            rankDelta={entry.rank_delta}
            playCount={entry.play_count}
          />
        </div>
        <button
          type="button"
          className="vessel-chart-more-btn"
          onClick={(e) => handleOpenMenu(e, true)}
          title={lang === "ru" ? "Опции" : "More options"}
          aria-label="Options"
        >
          <svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor">
            <circle cx="12" cy="5" r="2.2" />
            <circle cx="12" cy="12" r="2.2" />
            <circle cx="12" cy="19" r="2.2" />
          </svg>
        </button>
      </div>
    );
  };

  return (
    <section className="vessel-charts-section">
      <ThemeSlot name="charts.masthead" updatedAtMs={charts.updated_at_ms} />
      <div className="vessel-charts-head">
        <h2 className="sec-title vessel-charts-title">
          {lang === "ru" ? "Чарты" : "Charts"}
        </h2>
      </div>

      <div className="vessel-charts-wrap">
        <div className="vessel-charts-grid">
          {/* 1. Треки */}
          <div className="vessel-charts-col">
            <div className="vessel-charts-col-title">
              {lang === "ru" ? "Треки" : "Tracks"}
            </div>
            {charts.tracks.length === 0 ? (
              <div className="vessel-charts-col-empty">
                {lang === "ru" ? "Пока нет данных" : "No tracks yet"}
              </div>
            ) : (
              <div className="vessel-charts-list">
                {charts.tracks.slice(0, 10).map((entry, idx) => renderTrackRow(entry, idx))}
              </div>
            )}
          </div>

          {/* 2. Плейлисты */}
          <div className="vessel-charts-col">
            <div className="vessel-charts-col-title">
              {lang === "ru" ? "Плейлисты" : "Playlists"}
            </div>
            {charts.playlists.length === 0 ? (
              <div className="vessel-charts-col-empty">
                {lang === "ru"
                  ? "Слушайте импортированные или публичные плейлисты, чтобы они попали в чарт"
                  : "Listen to imported or public playlists to populate this chart"}
              </div>
            ) : (
              <div className="vessel-charts-list">
                {charts.playlists.slice(0, 10).map((item) => {
                  const busy = openingKey === `pl:${item.kind}:${item.id}`;
                  const subtitle = item.author_name || providerDisplayName(item.provider);
                  const isGenericPlatform = (name: string | null | undefined) => {
                    if (!name) return true;
                    const norm = name.trim().toLowerCase();
                    return (
                      norm === "" ||
                      norm === "spotify" ||
                      norm === "soundcloud" ||
                      norm === "deezer" ||
                      norm === "youtube music" ||
                      norm === "vk музыка" ||
                      norm === "vk music" ||
                      norm === "яндекс музыка" ||
                      norm === "yandex music" ||
                      norm === "vessel"
                    );
                  };
                  const canOpenVesselAuthor = item.kind === "vessel" && Boolean(item.author_id);
                  const canOpenExternalAuthor =
                    item.kind === "external" && !isGenericPlatform(item.author_name);
                  const safeProvider =
                    item.provider && item.provider !== "local"
                      ? item.provider
                      : undefined;
                  const handleAuthorClick = (e: React.MouseEvent) => {
                    if (canOpenVesselAuthor && item.author_id) {
                      e.stopPropagation();
                      navigateTo("user-profile", { userId: item.author_id });
                    } else if (canOpenExternalAuthor && item.author_name) {
                      e.stopPropagation();
                      navigateTo("artist", {
                        artist: item.author_name,
                        provider: safeProvider,
                      });
                    }
                  };
                  return (
                    <div
                      key={`${item.kind}:${item.id}`}
                      className={`vessel-chart-row${busy ? " loading" : ""}`}
                      onClick={() => void openChartPlaylist(item)}
                      role="button"
                      tabIndex={0}
                      onKeyDown={(e) => {
                        if (e.key === "Enter" || e.key === " ") {
                          e.preventDefault();
                          void openChartPlaylist(item);
                        }
                      }}
                    >
                      <ChartRankCell rank={item.rank} />
                      <ChartPlaylistThumb
                        title={item.title}
                        coverUrl={item.cover_url}
                        mosaic={item.mosaic_artworks}
                      />
                      <div className="vessel-chart-meta">
                        <div className="vessel-chart-primary" title={item.title}>
                          {item.title}
                        </div>
                        <div className="vessel-chart-secondary" title={subtitle}>
                          {canOpenVesselAuthor || canOpenExternalAuthor ? (
                            <span
                              className="vessel-chart-artist-link"
                              onClick={handleAuthorClick}
                              title={
                                canOpenVesselAuthor
                                  ? lang === "ru"
                                    ? `Открыть профиль ${subtitle}`
                                    : `Open ${subtitle}'s profile`
                                  : lang === "ru"
                                    ? `Открыть карточку ${subtitle}`
                                    : `Open ${subtitle}`
                              }
                            >
                              {subtitle}
                            </span>
                          ) : (
                            subtitle
                          )}
                        </div>
                        <ThemeSlot
                          name="charts.entry"
                          rank={item.rank}
                          rankDelta={item.rank_delta}
                          playCount={item.play_count}
                        />
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </div>

          {/* 3. Исполнители */}
          <div className="vessel-charts-col">
            <div className="vessel-charts-col-title">
              {lang === "ru" ? "Исполнители" : "Artists"}
            </div>
            {charts.artists.length === 0 ? (
              <div className="vessel-charts-col-empty">
                {lang === "ru" ? "Пока нет данных" : "No artists yet"}
              </div>
            ) : (
              <div className="vessel-charts-list">
                {charts.artists.slice(0, 10).map((item) => {
                  const playsLabel = formatCompactPlays(item.play_count, lang);
                  return (
                    <div
                      key={item.artist_norm}
                      className="vessel-chart-row"
                      onClick={() => openChartArtist(item)}
                      role="button"
                      tabIndex={0}
                      onKeyDown={(e) => {
                        if (e.key === "Enter" || e.key === " ") {
                          e.preventDefault();
                          openChartArtist(item);
                        }
                      }}
                    >
                      <ChartRankCell rank={item.rank} />
                      <ChartArtistAvatar name={item.name} avatarUrl={item.avatar_url} />
                      <div className="vessel-chart-meta">
                        <div className="vessel-chart-primary" title={item.name}>
                          {item.name}
                        </div>
                        <div className="vessel-chart-secondary" title={playsLabel}>
                          {playsLabel}
                        </div>
                        <ThemeSlot
                          name="charts.entry"
                          rank={item.rank}
                          rankDelta={item.rank_delta}
                          playCount={item.play_count}
                        />
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </div>

          {/* 4. Альбомы */}
          <div className="vessel-charts-col">
            <div className="vessel-charts-col-title">
              {lang === "ru" ? "Альбомы" : "Albums"}
            </div>
            {charts.albums.length === 0 ? (
              <div className="vessel-charts-col-empty">
                {lang === "ru" ? "Пока нет данных" : "No albums yet"}
              </div>
            ) : (
              <div className="vessel-charts-list">
                {charts.albums.slice(0, 10).map((item) => {
                  const busy = openingKey === `alb:${item.album_key}`;
                  return (
                    <div
                      key={item.album_key}
                      className={`vessel-chart-row${busy ? " loading" : ""}`}
                      onClick={() => void openChartAlbum(item)}
                      role="button"
                      tabIndex={0}
                      onKeyDown={(e) => {
                        if (e.key === "Enter" || e.key === " ") {
                          e.preventDefault();
                          void openChartAlbum(item);
                        }
                      }}
                    >
                      <ChartRankCell rank={item.rank} />
                      <div className="vessel-chart-art">
                        <Artwork
                          url={item.artwork_url ?? null}
                          alt={item.title}
                          size={40}
                          seed={item.album_key.length}
                          style={CHART_ART_FILL}
                        />
                      </div>
                      <div className="vessel-chart-meta">
                        <div className="vessel-chart-primary" title={item.title}>
                          {item.title}
                        </div>
                        <div className="vessel-chart-secondary" title={item.artist_name}>
                          {item.artist_name || "—"}
                        </div>
                        <ThemeSlot
                          name="charts.entry"
                          rank={item.rank}
                          rankDelta={item.rank_delta}
                          playCount={item.play_count}
                        />
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </div>
        </div>
      </div>

      <MiniContextMenu
        menu={menu}
        onClose={() => setMenu(null)}
        lang={lang}
      />
    </section>
  );
}
