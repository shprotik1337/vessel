import { useCallback, useRef, useState } from "react";
import type { NavDirection, NavEntry } from "./storeTypes";
import { STORAGE_KEYS } from "../lib/storageKeys";

const MAX_NAV_HISTORY = 100;
const TOP_LEVEL_VIEWS = new Set([
  "home",
  "search",
  "player",
  "wave",
  "library",
  "favorites",
  "playlists",
  "recent",
  "downloads",
  "local",
  "community",
  "workshop",
  "queue",
]);

export function useNavigationState() {
  const [view, setView] = useState<string>("home");
  const [navDirection, setNavDirection] = useState<NavDirection>("tab");
  const [playlistId, setPlaylistId] = useState<string | null>(null);
  const [artist, setArtist] = useState<string | null>(null);
  const [artistProvider, setArtistProvider] = useState<string | null>(null);
  const [artistId, setArtistId] = useState<string | null>(null);
  const [targetUserId, setTargetUserId] = useState<string | null>(null);
  const [history, setHistory] = useState<NavEntry[]>([]);
  const [forwardHistory, setForwardHistory] = useState<NavEntry[]>([]);
  const canGoBack = history.length > 0;
  const canGoForward = forwardHistory.length > 0;

  const navRef = useRef({
    view,
    playlistId,
    artist,
    artistProvider,
    artistId,
    targetUserId,
    history,
    forwardHistory,
  });
  navRef.current = {
    view,
    playlistId,
    artist,
    artistProvider,
    artistId,
    targetUserId,
    history,
    forwardHistory,
  };

  const [sidebarCollapsed, setSidebarCollapsed] = useState<boolean>(() => {
    try {
      return localStorage.getItem(STORAGE_KEYS.SIDEBAR_COLLAPSED) === "true";
    } catch {
      return false;
    }
  });
  const sidebarCollapsedRef = useRef(sidebarCollapsed);
  sidebarCollapsedRef.current = sidebarCollapsed;

  const toggleSidebarCollapsed = useCallback(() => {
    const next = !sidebarCollapsedRef.current;
    sidebarCollapsedRef.current = next;
    setSidebarCollapsed(next);
    try {
      localStorage.setItem(STORAGE_KEYS.SIDEBAR_COLLAPSED, String(next));
    } catch {}
  }, []);

  const [isSettingsOpen, setIsSettingsOpen] = useState(false);
  const openSettings = useCallback(() => setIsSettingsOpen(true), []);
  const closeSettings = useCallback(() => setIsSettingsOpen(false), []);

  const navigateTo = useCallback(
    (
      target: string,
      params?: {
        playlistId?: string;
        artist?: string;
        provider?: string;
        artistId?: string;
        userId?: string;
      },
    ) => {
      if (target === "settings") {
        setIsSettingsOpen(true);
        return;
      }
      // Темы живут в настройках: старые маршруты открывают «Темы».
      if (target === "customize" || target === "themes") {
        try {
          localStorage.setItem(STORAGE_KEYS.SETTINGS_LAST_TAB, "themes");
        } catch {}
        window.dispatchEvent(new CustomEvent("vessel:settings-tab", { detail: "themes" }));
        setIsSettingsOpen(true);
        return;
      }
      const cur = navRef.current;
      const entry: NavEntry = {
        view: cur.view,
        playlistId: cur.playlistId,
        artist: cur.artist,
        artistProvider: cur.artistProvider,
        artistId: cur.artistId,
        targetUserId: cur.targetUserId,
      };
      const nextHistory = [...cur.history, entry].slice(-MAX_NAV_HISTORY);
      setHistory(nextHistory);
      setForwardHistory([]);
      if (target === "playlist" && params?.playlistId) {
        setPlaylistId(params.playlistId);
      }
      if (target === "artist") {
        setArtist(params?.artist ?? null);
        setArtistProvider(params?.provider ?? null);
        setArtistId(params?.artistId ?? null);
      }
      if (target === "user-profile") {
        setTargetUserId(params?.userId ?? null);
      }
      setNavDirection(TOP_LEVEL_VIEWS.has(target) ? "tab" : "push");
      setView(target);
    },
    [],
  );

  const goBack = useCallback(() => {
    const cur = navRef.current;
    const prev = cur.history[cur.history.length - 1];
    if (!prev) {
      setNavDirection("back");
      setView("home");
      return;
    }
    const currentEntry: NavEntry = {
      view: cur.view,
      playlistId: cur.playlistId,
      artist: cur.artist,
      artistProvider: cur.artistProvider,
      artistId: cur.artistId,
      targetUserId: cur.targetUserId,
    };
    setHistory(cur.history.slice(0, -1));
    setForwardHistory([...cur.forwardHistory, currentEntry].slice(-MAX_NAV_HISTORY));
    setNavDirection("back");
    setView(prev.view);
    setPlaylistId(prev.playlistId);
    setArtist(prev.artist);
    setArtistProvider(prev.artistProvider);
    setArtistId(prev.artistId);
    setTargetUserId(prev.targetUserId);
  }, []);

  const goForward = useCallback(() => {
    const cur = navRef.current;
    const next = cur.forwardHistory[cur.forwardHistory.length - 1];
    if (!next) return;
    const currentEntry: NavEntry = {
      view: cur.view,
      playlistId: cur.playlistId,
      artist: cur.artist,
      artistProvider: cur.artistProvider,
      artistId: cur.artistId,
      targetUserId: cur.targetUserId,
    };
    setForwardHistory(cur.forwardHistory.slice(0, -1));
    setHistory([...cur.history, currentEntry].slice(-MAX_NAV_HISTORY));
    setNavDirection("forward");
    setView(next.view);
    setPlaylistId(next.playlistId);
    setArtist(next.artist);
    setArtistProvider(next.artistProvider);
    setArtistId(next.artistId);
    setTargetUserId(next.targetUserId);
  }, []);

  const resetToView = useCallback((target: string) => {
    setHistory([]);
    setForwardHistory([]);
    setPlaylistId(null);
    setArtist(null);
    setArtistProvider(null);
    setArtistId(null);
    setTargetUserId(null);
    setIsSettingsOpen(false);
    setNavDirection("tab");
    setView(target);
  }, []);

  return {
    view,
    navDirection,
    setView,
    resetToView,
    playlistId,
    setPlaylistId,
    artist,
    setArtist,
    artistProvider,
    setArtistProvider,
    artistId,
    setArtistId,
    targetUserId,
    setTargetUserId,
    history,
    canGoBack,
    canGoForward,
    sidebarCollapsed,
    setSidebarCollapsed,
    toggleSidebarCollapsed,
    isSettingsOpen,
    setIsSettingsOpen,
    openSettings,
    closeSettings,
    navigateTo,
    goBack,
    goForward,
  };
}
