import { useCallback, useState } from "react";
import type { NavEntry } from "./storeTypes";

export function useNavigationState() {
  const [view, setView] = useState<string>("home");
  const [playlistId, setPlaylistId] = useState<string | null>(null);
  const [artist, setArtist] = useState<string | null>(null);
  const [artistProvider, setArtistProvider] = useState<string | null>(null);
  const [artistId, setArtistId] = useState<string | null>(null);
  const [targetUserId, setTargetUserId] = useState<string | null>(null);
  const [history, setHistory] = useState<NavEntry[]>([]);
  const [forwardHistory, setForwardHistory] = useState<NavEntry[]>([]);
  const canGoBack = history.length > 0;
  const canGoForward = forwardHistory.length > 0;

  const [sidebarCollapsed, setSidebarCollapsed] = useState<boolean>(() => {
    try {
      return localStorage.getItem("vessel_sidebar_collapsed") === "true";
    } catch {
      return false;
    }
  });

  const toggleSidebarCollapsed = useCallback(() => {
    setSidebarCollapsed((prev) => {
      const next = !prev;
      try {
        localStorage.setItem("vessel_sidebar_collapsed", String(next));
      } catch {}
      return next;
    });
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
      // Кастомизация живёт в настройках (группа «Оформление»): старые маршруты открывают «Темы».
      if (target === "customize" || target === "themes") {
        try {
          localStorage.setItem("vessel_settings_last_tab", "look_themes");
        } catch {}
        window.dispatchEvent(new CustomEvent("vessel:settings-tab", { detail: "look_themes" }));
        setIsSettingsOpen(true);
        return;
      }
      setHistory((h) => [
        ...h,
        { view, playlistId, artist, artistProvider, artistId, targetUserId },
      ]);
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
      setView(target);
    },
    [view, playlistId, artist, artistProvider, artistId, targetUserId],
  );

  const goBack = useCallback(() => {
    setHistory((h) => {
      const prev = h[h.length - 1];
      if (!prev) {
        setView("home");
        return h;
      }
      setForwardHistory((f) => [
        ...f,
        { view, playlistId, artist, artistProvider, artistId, targetUserId },
      ]);
      setView(prev.view);
      setPlaylistId(prev.playlistId);
      setArtist(prev.artist);
      setArtistProvider(prev.artistProvider);
      setArtistId(prev.artistId);
      setTargetUserId(prev.targetUserId);
      return h.slice(0, -1);
    });
  }, [view, playlistId, artist, artistProvider, artistId, targetUserId]);

  const goForward = useCallback(() => {
    setForwardHistory((f) => {
      const next = f[f.length - 1];
      if (!next) return f;
      setHistory((h) => [
        ...h,
        { view, playlistId, artist, artistProvider, artistId, targetUserId },
      ]);
      setView(next.view);
      setPlaylistId(next.playlistId);
      setArtist(next.artist);
      setArtistProvider(next.artistProvider);
      setArtistId(next.artistId);
      setTargetUserId(next.targetUserId);
      return f.slice(0, -1);
    });
  }, [view, playlistId, artist, artistProvider, artistId, targetUserId]);

  return {
    view,
    setView,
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
