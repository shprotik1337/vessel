import { useCallback, useRef, useState, type SetStateAction } from "react";
import type { Playlist } from "../api/types";
import type { NavDirection, NavEntry } from "./storeTypes";
import { STORAGE_KEYS } from "../lib/storageKeys";

const MAX_NAV_HISTORY = 100;
const EXTERNAL_PLAYLIST_ID = "external";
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
  "tierlist",
  "queue",
]);

interface NavState {
  current: NavEntry;
  history: NavEntry[];
  forward: NavEntry[];
  direction: NavDirection;
}

let nextEntryId = 1;

function createEntry(view: string): NavEntry {
  return {
    id: nextEntryId++,
    view,
    playlistId: null,
    artist: null,
    artistProvider: null,
    artistId: null,
    targetUserId: null,
    externalPlaylist: null,
  };
}

function isSameExternal(a: Playlist | null, b: Playlist | null): boolean {
  if (a === b) return true;
  if (!a || !b) return false;
  if (a.source_url || b.source_url) return a.source_url === b.source_url;
  return a.id !== EXTERNAL_PLAYLIST_ID && a.id === b.id;
}

function isSamePlace(a: NavEntry, b: NavEntry): boolean {
  return (
    a.view === b.view &&
    a.playlistId === b.playlistId &&
    a.artist === b.artist &&
    a.artistProvider === b.artistProvider &&
    a.artistId === b.artistId &&
    a.targetUserId === b.targetUserId &&
    isSameExternal(a.externalPlaylist, b.externalPlaylist)
  );
}

export function useNavigationState() {
  const [nav, setNav] = useState<NavState>(() => ({
    current: createEntry("home"),
    history: [],
    forward: [],
    direction: "tab",
  }));
  // Обновляется вместе с состоянием, а не при рендере: два перехода подряд не теряют друг друга
  const navRef = useRef(nav);
  const commit = useCallback((next: NavState) => {
    navRef.current = next;
    setNav(next);
  }, []);

  const setView = useCallback(
    (action: SetStateAction<string>) => {
      const cur = navRef.current;
      const view = typeof action === "function" ? action(cur.current.view) : action;
      if (view === cur.current.view) return;
      commit({ ...cur, current: { ...cur.current, view } });
    },
    [commit],
  );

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

  // Внешний альбом принадлежит записи истории: здесь он только ждёт navigateTo("playlist", { playlistId: "external" })
  const stagedExternalRef = useRef<Playlist | null>(null);
  const setExternalPlaylist = useCallback((playlist: Playlist | null) => {
    stagedExternalRef.current = playlist;
  }, []);

  const navigateTo = useCallback(
    (
      target: string,
      params?: {
        playlistId?: string;
        artist?: string;
        provider?: string;
        artistId?: string;
        userId?: string;
        replace?: boolean;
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
      const next: NavEntry = { ...cur.current, view: target };
      if (target !== "playlist") {
        next.playlistId = null;
        next.externalPlaylist = null;
      } else if (params?.playlistId) {
        next.playlistId = params.playlistId;
        next.externalPlaylist =
          params.playlistId === EXTERNAL_PLAYLIST_ID ? stagedExternalRef.current : null;
      }
      if (target === "artist") {
        next.artist = params?.artist ?? null;
        next.artistProvider = params?.provider ?? null;
        next.artistId = params?.artistId ?? null;
      }
      if (target === "user-profile") {
        next.targetUserId = params?.userId ?? null;
      }
      if (isSamePlace(cur.current, next)) {
        // Повторный клик по тому же разделу: в историю не пишем, но данные альбома могли обновиться
        if (cur.current.externalPlaylist !== next.externalPlaylist) {
          commit({ ...cur, current: next });
        }
        return;
      }
      next.id = nextEntryId++;
      const skipCurrent = params?.replace || cur.current.view === "auth";
      commit({
        current: next,
        history: skipCurrent
          ? cur.history
          : [...cur.history, cur.current].slice(-MAX_NAV_HISTORY),
        forward: [],
        direction: TOP_LEVEL_VIEWS.has(target) ? "tab" : "push",
      });
    },
    [commit],
  );

  const goBack = useCallback(() => {
    const cur = navRef.current;
    if (cur.current.view === "auth") return;
    const prev = cur.history[cur.history.length - 1];
    if (!prev) {
      if (cur.current.view !== "home") {
        commit({ ...cur, current: createEntry("home"), direction: "back" });
      }
      return;
    }
    commit({
      current: prev,
      history: cur.history.slice(0, -1),
      forward: [...cur.forward, cur.current].slice(-MAX_NAV_HISTORY),
      direction: "back",
    });
  }, [commit]);

  const goForward = useCallback(() => {
    const cur = navRef.current;
    const next = cur.forward[cur.forward.length - 1];
    if (!next || cur.current.view === "auth") return;
    commit({
      current: next,
      history: [...cur.history, cur.current].slice(-MAX_NAV_HISTORY),
      forward: cur.forward.slice(0, -1),
      direction: "forward",
    });
  }, [commit]);

  /**
   * Завершает загрузку внешнего альбома, открытого со скелетоном, где бы его запись ни была:
   * на экране или уже в истории. `null` — загрузка не удалась, запись убирается.
   */
  const resolveExternalPlaylist = useCallback(
    (loadToken: number, playlist: Playlist | null) => {
      const cur = navRef.current;
      const isTarget = (entry: NavEntry) => entry.externalPlaylist?._loadToken === loadToken;
      if (playlist) {
        const fill = (entry: NavEntry) =>
          isTarget(entry) ? { ...entry, externalPlaylist: playlist } : entry;
        commit({
          ...cur,
          current: fill(cur.current),
          history: cur.history.map(fill),
          forward: cur.forward.map(fill),
        });
        return;
      }
      const history = cur.history.filter((entry) => !isTarget(entry));
      const forward = cur.forward.filter((entry) => !isTarget(entry));
      if (isTarget(cur.current)) {
        commit({
          current: history.pop() ?? createEntry("home"),
          history,
          forward,
          direction: "back",
        });
      } else {
        commit({ ...cur, history, forward });
      }
    },
    [commit],
  );

  const resetToView = useCallback(
    (target: string) => {
      stagedExternalRef.current = null;
      setIsSettingsOpen(false);
      commit({ current: createEntry(target), history: [], forward: [], direction: "tab" });
    },
    [commit],
  );

  const { current } = nav;
  return {
    view: current.view,
    entryId: current.id,
    navDirection: nav.direction,
    setView,
    resetToView,
    playlistId: current.playlistId,
    artist: current.artist,
    artistProvider: current.artistProvider,
    artistId: current.artistId,
    targetUserId: current.targetUserId,
    externalPlaylist: current.externalPlaylist,
    setExternalPlaylist,
    resolveExternalPlaylist,
    history: nav.history,
    canGoBack: nav.history.length > 0,
    canGoForward: nav.forward.length > 0,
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
