import { useEffect, useMemo, useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { useNavigation, usePlaybackState, useSession } from "../../store";
import { queryKeys } from "../../lib/queryClient";
import { Artwork } from "../../components/Artwork";
import { MiniContextMenu, type MiniContextMenuState } from "../../components/MiniContextMenu";
import {
  trackKey,
  filterValidArtists,
  filterValidArtistsWithIds,
  canPlay,
} from "../../lib/utils";
import type { TrackRef } from "../../api/types";
import * as api from "../../api/commands";
import { STORAGE_KEYS } from "../../lib/storageKeys";
import { ScrollableCardRow } from "./HomeHelpers";

const CUR_LISTEN_CACHE_KEY = STORAGE_KEYS.CUR_LISTEN_CACHE;
const CUR_LISTEN_TIMESTAMP_KEY = STORAGE_KEYS.CUR_LISTEN_TS;
const WEEK_MS = 7 * 24 * 60 * 60 * 1000;
const WEEKLY_CHECK_MS = 6 * 60 * 60 * 1000;

let memWeeklyTracks: TrackRef[] | undefined = undefined;
let memWeeklyTs: number | undefined = undefined;

function currentWeekKey(nowMs = Date.now()): number {
  return Math.floor((nowMs + 3 * 24 * 60 * 60 * 1000) / WEEK_MS);
}

function getCachedListeningTracks(): TrackRef[] {
  if (memWeeklyTracks !== undefined) return memWeeklyTracks;
  try {
    const raw = localStorage.getItem(CUR_LISTEN_CACHE_KEY);
    if (!raw) {
      memWeeklyTracks = [];
      return memWeeklyTracks;
    }
    const parsed = JSON.parse(raw);
    memWeeklyTracks = Array.isArray(parsed) ? parsed : [];
    return memWeeklyTracks;
  } catch {
    memWeeklyTracks = [];
    return memWeeklyTracks;
  }
}

function getLastFetchTime(): number {
  if (memWeeklyTs !== undefined) return memWeeklyTs;
  try {
    const raw = localStorage.getItem(CUR_LISTEN_TIMESTAMP_KEY);
    memWeeklyTs = raw ? Number(raw) || 0 : 0;
    return memWeeklyTs;
  } catch {
    memWeeklyTs = 0;
    return 0;
  }
}

function isCacheFromCurrentWeek(): boolean {
  const ts = getLastFetchTime();
  return ts > 0 && currentWeekKey(ts) === currentWeekKey();
}

function saveCachedListeningTracks(list: TrackRef[]) {
  const now = Date.now();
  memWeeklyTracks = list;
  memWeeklyTs = now;
  try {
    localStorage.setItem(CUR_LISTEN_CACHE_KEY, JSON.stringify(list));
    localStorage.setItem(CUR_LISTEN_TIMESTAMP_KEY, String(now));
  } catch {}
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

  const cachedInitial = useMemo(() => getCachedListeningTracks(), []);
  const cacheFreshThisWeek = useMemo(() => isCacheFromCurrentWeek(), []);

  const listeningQuery = useQuery<TrackRef[]>({
    queryKey: queryKeys.currentlyListening(),
    enabled: !isOffline,
    staleTime: cacheFreshThisWeek ? WEEKLY_CHECK_MS : 0,
    gcTime: WEEK_MS,
    refetchInterval: isOffline ? false : WEEKLY_CHECK_MS,
    initialData: cachedInitial.length > 0 ? cachedInitial : undefined,
    initialDataUpdatedAt: cacheFreshThisWeek ? getLastFetchTime() || undefined : 0,
    queryFn: async () => {
      const live = await api.getPlatformNowPlaying();
      if (live && live.length > 0) {
        const list = live.slice(0, 10);
        saveCachedListeningTracks(list);
        return list;
      }
      return [];
    },
  });

  const liveTracks = listeningQuery.data ?? cachedInitial;
  const [displayedTracks, setDisplayedTracks] = useState<TrackRef[]>(liveTracks);
  const [fading, setFading] = useState(false);
  const liveSignature = useMemo(() => liveTracks.map((tr) => trackKey(tr)).join("|"), [liveTracks]);
  const displayedSigRef = useRef(displayedTracks.map((tr) => trackKey(tr)).join("|"));

  // Плавное затухание и проявление при еженедельной смене подборки треков
  useEffect(() => {
    if (liveSignature === displayedSigRef.current) return;
    if (!displayedSigRef.current || !liveSignature) {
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
  const loading = listeningQuery.isLoading && tracks.length === 0 && !isOffline;

  if (!loading && tracks.length === 0) return null;

  const handlePlayTrack = (track: TrackRef, index: number) => {
    if (!canPlay(track.capability)) return;
    if (nowKey != null && trackKey(track) === nowKey) {
      void api.togglePlayback();
      return;
    }
    void playTracks(tracks, index);
  };

  return (
    <div className="section">
      <div className="home-section-head">
        <div className="home-section-title-wrap">
          <span className="home-section-title">
            {lang === "ru" ? "Сейчас слушают в Vessel" : "Listening now in Vessel"}
          </span>
          <span className="home-section-sub">
            {lang === "ru" ? "Популярные треки за эту неделю" : "Top tracks this week"}
          </span>
        </div>
      </div>

      <ScrollableCardRow
        className={`home-cards-scroll-row home-weekly-row${fading ? " is-fading" : ""}`}
        hasMore={false}
      >
        {loading
          ? Array.from({ length: 10 }).map((_, i) => (
              <div key={`weekly-skel-${i}`} className="home-mix-skeleton-card">
                <div className="home-mix-skeleton-cover" />
                <div className="home-skeleton-title" />
                <div className="home-skeleton-sub" />
              </div>
            ))
          : tracks.map((track, i) => {
              const isTrackPlaying = nowKey != null && trackKey(track) === nowKey && isLive;
              return (
                <div
                  key={`${trackKey(track)}-${i}`}
                  className="home-weekly-card"
                  onClick={() => handlePlayTrack(track, i)}
                  onContextMenu={(e) => {
                    e.preventDefault();
                    e.stopPropagation();
                    setMenu({ track, x: e.clientX, y: e.clientY, index: i });
                  }}
                  title={`${track.title} — ${filterValidArtists(track.artists).join(", ")}`}
                >
                  <div className="home-weekly-cover-wrap">
                    <Artwork
                      url={track.artwork_url}
                      alt={track.title}
                      size={174}
                      seed={i + 30}
                      className="home-rec-cover-img"
                    />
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
      </ScrollableCardRow>

      <MiniContextMenu
        menu={menu}
        onClose={() => setMenu(null)}
        lang={lang}
      />
    </div>
  );
}
