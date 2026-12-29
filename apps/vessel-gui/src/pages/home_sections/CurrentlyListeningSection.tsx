import { useEffect, useMemo, useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { useNavigation, usePlaybackState, useSession } from "../../store";
import { queryKeys } from "../../lib/queryClient";
import { Artwork } from "../../components/Artwork";
import { MiniContextMenu, type MiniContextMenuState } from "../../components/MiniContextMenu";
import {
  trackKey,
  filterValidArtistsWithIds,
  formatDuration,
  canPlay,
} from "../../lib/utils";
import type { TrackRef } from "../../api/types";
import * as api from "../../api/commands";
import { STORAGE_KEYS } from "../../lib/storageKeys";

const CUR_LISTEN_CACHE_KEY = STORAGE_KEYS.CUR_LISTEN_CACHE;
const CUR_LISTEN_TIMESTAMP_KEY = STORAGE_KEYS.CUR_LISTEN_TS;
const WEEK_MS = 7 * 24 * 60 * 60 * 1000;
const WEEKLY_CHECK_MS = 6 * 60 * 60 * 1000; // сверка недельного среза раз в 6 часов (сам срез меняется раз в неделю)

function currentWeekKey(nowMs = Date.now()): number {
  // Смещение на 3 дня (UTC четверг -> понедельник 00:00 UTC)
  return Math.floor((nowMs + 3 * 24 * 60 * 60 * 1000) / WEEK_MS);
}

function getCachedListeningTracks(): TrackRef[] {
  try {
    const raw = localStorage.getItem(CUR_LISTEN_CACHE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return [];
  }
}

function getLastFetchTime(): number {
  try {
    const raw = localStorage.getItem(CUR_LISTEN_TIMESTAMP_KEY);
    return raw ? Number(raw) || 0 : 0;
  } catch {
    return 0;
  }
}

function isCacheFromCurrentWeek(): boolean {
  const ts = getLastFetchTime();
  return ts > 0 && currentWeekKey(ts) === currentWeekKey();
}

function saveCachedListeningTracks(list: TrackRef[]) {
  try {
    localStorage.setItem(CUR_LISTEN_CACHE_KEY, JSON.stringify(list));
    localStorage.setItem(CUR_LISTEN_TIMESTAMP_KEY, String(Date.now()));
  } catch {}
}

function IconFire() {
  return (
    <svg
      width="20"
      height="20"
      viewBox="0 0 24 24"
      fill="currentColor"
      style={{
        flexShrink: 0,
        color: "var(--text, #ffffff)",
        display: "block",
      }}
      aria-hidden="true"
    >
      <path d="M12.8324 21.8013C15.9583 21.1747 20 18.926 20 13.1112C20 7.8196 16.1267 4.29593 13.3415 2.67685C12.7235 2.31757 12 2.79006 12 3.50492V5.3334C12 6.77526 11.3938 9.40711 9.70932 10.5018C8.84932 11.0607 7.92052 10.2242 7.816 9.20388L7.73017 8.36604C7.6304 7.39203 6.63841 6.80075 5.85996 7.3946C4.46147 8.46144 3 10.3296 3 13.1112C3 20.2223 8.28889 22.0001 10.9333 22.0001C11.0871 22.0001 11.2488 21.9955 11.4171 21.9858C10.1113 21.8742 8 21.064 8 18.4442C8 16.3949 9.49507 15.0085 10.631 14.3346C10.9365 14.1533 11.2941 14.3887 11.2941 14.7439V15.3331C11.2941 15.784 11.4685 16.4889 11.8836 16.9714C12.3534 17.5174 13.0429 16.9454 13.0985 16.2273C13.1161 16.0008 13.3439 15.8564 13.5401 15.9711C14.1814 16.3459 15 17.1465 15 18.4442C15 20.4922 13.871 21.4343 12.8324 21.8013Z" />
    </svg>
  );
}

export function CurrentlyListeningSection({
  nowKey,
  isLive,
  lang,
}: {
  nowKey: string | null;
  isLive: boolean;
  lang: import("../../i18n").Lang;
}) {
  const { playTracks } = usePlaybackState();
  const { navigateTo } = useNavigation();
  const { serverOffline: isOffline } = useSession();
  const [menu, setMenu] = useState<MiniContextMenuState | null>(null);

  const listeningQuery = useQuery<TrackRef[]>({
    queryKey: queryKeys.currentlyListening(),
    enabled: !isOffline,
    staleTime: isCacheFromCurrentWeek() ? WEEKLY_CHECK_MS : 0,
    gcTime: WEEK_MS,
    refetchInterval: isOffline ? false : WEEKLY_CHECK_MS,
    initialData: () => {
      const cached = getCachedListeningTracks();
      return cached.length > 0 ? cached : undefined;
    },
    initialDataUpdatedAt: () => (isCacheFromCurrentWeek() ? getLastFetchTime() || undefined : 0),
    queryFn: async () => {
      const live = await api.getPlatformNowPlaying();
      if (live && live.length > 0) {
        const list = live.slice(0, 10);
        saveCachedListeningTracks(list);
        return list;
      }
      return getCachedListeningTracks();
    },
  });

  const liveTracks = listeningQuery.data ?? getCachedListeningTracks();
  const [displayedTracks, setDisplayedTracks] = useState<TrackRef[]>(liveTracks);
  const [fading, setFading] = useState(false);
  const liveSignature = useMemo(() => liveTracks.map((tr) => trackKey(tr)).join("|"), [liveTracks]);
  const displayedSigRef = useRef(displayedTracks.map((tr) => trackKey(tr)).join("|"));

  // Плавное затухание и проявление при еженедельной смене списка треков
  useEffect(() => {
    if (!liveSignature || liveSignature === displayedSigRef.current) return;
    if (!displayedSigRef.current) {
      displayedSigRef.current = liveSignature;
      setDisplayedTracks(liveTracks);
      return;
    }
    const reduced =
      typeof window !== "undefined" &&
      window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
    if (reduced) {
      displayedSigRef.current = liveSignature;
      setDisplayedTracks(liveTracks);
      return;
    }
    setFading(true);
    const swapTimer = window.setTimeout(() => {
      displayedSigRef.current = liveSignature;
      setDisplayedTracks(liveTracks);
      setFading(false);
    }, 240);
    return () => window.clearTimeout(swapTimer);
  }, [liveSignature, liveTracks]);

  const tracks = displayedTracks;
  const loading = listeningQuery.isLoading && tracks.length === 0;

  if (loading && tracks.length === 0) {
    return (
      <div className="cur-listen-block">
        <div className="cur-listen-head">
          <IconFire />
          <h2 className="cur-listen-title">
            {lang === "ru" ? "Сейчас слушают в Vessel" : "Listening now in Vessel"}
          </h2>
          <span className="cur-listen-badge">
            {lang === "ru" ? "За неделю" : "This week"}
          </span>
        </div>
        <div className="cur-listen-card">
          <div className="cur-listen-cols">
            <div className="cur-listen-col">
              {Array.from({ length: 5 }).map((_, i) => (
                <div key={i} className="cur-listen-skel" style={{ height: 56, borderRadius: 8 }} />
              ))}
            </div>
            <div className="cur-listen-col">
              {Array.from({ length: 5 }).map((_, i) => (
                <div key={i} className="cur-listen-skel" style={{ height: 56, borderRadius: 8 }} />
              ))}
            </div>
          </div>
        </div>
      </div>
    );
  }

  if (tracks.length === 0) return null;

  const leftCol = tracks.slice(0, Math.ceil(tracks.length / 2));
  const rightCol = tracks.slice(Math.ceil(tracks.length / 2));

  const renderTrackItem = (t: TrackRef, index: number) => {
    const k = trackKey(t);
    const isCurrent = nowKey != null && nowKey === k;
    const playing = isCurrent && isLive;
    const playable = canPlay(t.capability);
    const artistEntries = filterValidArtistsWithIds(t);

    const onRowClick = () => {
      if (!playable) return;
      if (isCurrent) {
        void api.togglePlayback();
      } else {
        void playTracks(tracks, index);
      }
    };

    const onMoreClick = (e: React.MouseEvent) => {
      e.stopPropagation();
      e.preventDefault();
      const rect = e.currentTarget.getBoundingClientRect();
      const x = Math.min(rect.right + 4, window.innerWidth - 210);
      const y = Math.min(rect.top, window.innerHeight - 260);
      setMenu({ track: t, x: Math.max(10, x), y: Math.max(10, y), index });
    };

    const onContextMenu = (e: React.MouseEvent) => {
      e.preventDefault();
      e.stopPropagation();
      const x = Math.min(e.clientX, window.innerWidth - 210);
      const y = Math.min(e.clientY, window.innerHeight - 260);
      setMenu({ track: t, x: Math.max(10, x), y: Math.max(10, y), index });
    };

    return (
      <div
        key={`${k}-${index}`}
        className={`cur-listen-row ${playing ? "now" : ""}`}
        onClick={onRowClick}
        onContextMenu={onContextMenu}
      >
        <span className={`cur-listen-rank ${index < 3 ? "top" : ""}`}>
          {index + 1}
        </span>
        <div
          className="cur-listen-art-wrap"
          title={playing ? (lang === "ru" ? "Пауза" : "Pause") : (lang === "ru" ? "Слушать" : "Play")}
        >
          <Artwork
            url={t.artwork_url}
            alt={t.title}
            size={48}
            seed={t.id.length}
            className="cur-listen-art"
            isPlaying={playing}
            onPlayClick={async () => {
              if (isCurrent) {
                try { await api.togglePlayback(); } catch {}
              } else {
                void playTracks(tracks, index);
              }
            }}
          />
        </div>

        <div className="cur-listen-info">
          <span className="cur-listen-track-name" title={t.title}>
            {t.title}
          </span>
          <span className="cur-listen-artist-name">
            {artistEntries.length > 0
              ? artistEntries.map((entry, idx) => (
                  <span
                    key={`${entry.name}-${idx}`}
                    className="cur-listen-artist-link"
                    onClick={(e) => {
                      e.stopPropagation();
                      navigateTo("artist", {
                        artist: entry.name,
                        provider: t.provider,
                        artistId: entry.id ?? undefined,
                      });
                    }}
                  >
                    {entry.name}
                    {idx < artistEntries.length - 1 ? ", " : ""}
                  </span>
                ))
              : "—"}
          </span>
        </div>

        <div className="cur-listen-end">
          <span className="cur-listen-time">{formatDuration(t.duration_ms)}</span>
          <button
            type="button"
            className="cur-listen-more-btn"
            onClick={onMoreClick}
            title={lang === "ru" ? "Опции" : "More options"}
            aria-label="Options"
          >
            <svg width="15" height="15" viewBox="0 0 24 24" fill="currentColor">
              <circle cx="12" cy="5" r="2.2" />
              <circle cx="12" cy="12" r="2.2" />
              <circle cx="12" cy="19" r="2.2" />
            </svg>
          </button>
        </div>
      </div>
    );
  };

  return (
    <div className="cur-listen-block">
      <div className="cur-listen-head">
        <IconFire />
        <h2 className="cur-listen-title">
          {lang === "ru" ? "Сейчас слушают в Vessel" : "Listening now in Vessel"}
        </h2>
        <span className="cur-listen-badge">
          {lang === "ru" ? "За неделю" : "This week"}
        </span>
      </div>

      <div className="cur-listen-card">
        <div className={`cur-listen-cols${fading ? " is-fading" : ""}`}>
          <div className="cur-listen-col">
            {leftCol.map((t, i) => renderTrackItem(t, i))}
          </div>
          <div className="cur-listen-col">
            {rightCol.map((t, i) => renderTrackItem(t, i + leftCol.length))}
          </div>
        </div>
      </div>

      <MiniContextMenu
        menu={menu}
        onClose={() => setMenu(null)}
        lang={lang}
      />
    </div>
  );
}
