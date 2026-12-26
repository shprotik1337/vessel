import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";

import type {
  FullState,
  HistoryEntry,
  Playlist,
  ProviderStatus,
  TrackRef,
} from "../api/types";
import { STORAGE_KEYS } from "../lib/storageKeys";
import { normalizeLang } from "../i18n";
import {
  applyUserFont,
  notifyAccountChanged,
  trackKey,
  type AccountChangeReason,
} from "../lib/utils";
import type {
  LibraryStore,
  NavigationStore,
  PlaybackStateStore,
  RoomStore,
  SessionStore,
  ToastStore,
  WaveStore,
} from "./storeTypes";
import {
  FavoriteKeysContext,
  LibraryContext,
  NavigationContext,
  PlaybackActiveContext,
  PlaybackStateContext,
  PlayingTrackKeyContext,
  RoomContext,
  SessionContext,
  ToastActionsContext,
  ToastContext,
  WaveContext,
  type ToastActions,
} from "./storeContexts";
import { useToastState } from "./useToastState";
import { useNavigationState } from "./useNavigationState";
import { clearAccountLocalStorage, useAccountState } from "./useAccountState";
import { useAutoplayAndQueue } from "./useAutoplayAndQueue";
import { useListenAccumulator } from "./useListenAccumulator";
import { useCloudSettingsSync } from "./useCloudSettingsSync";
import { restoreAccountStorage } from "./accountStash";
import { useTauriStateBridge } from "./useTauriStateBridge";
import { AccountSubscriptionProvider } from "./AccountContext";
import { SearchProvider } from "./SearchContext";

const EMPTY_TRACKS: TrackRef[] = [];
const EMPTY_PLAYLISTS: Playlist[] = [];
const EMPTY_HISTORY: HistoryEntry[] = [];
const EMPTY_PROVIDERS: ProviderStatus[] = [];

export {
  useFavoriteKeys,
  useHasActivePlayback,
  useLibrary,
  useNavigation,
  usePlaybackState,
  usePlayingTrackKey,
  useRoom,
  useSession,
  useToast,
  useToastActions,
  useWave,
} from "./storeContexts";

export function AppProvider({ children }: { children: ReactNode }) {
  const [fullscreenOpen, setFullscreenOpenState] = useState<boolean>(false);
  const hasTriggeredAutoplayRef = useRef(false);

  const { toast, toastError, toastAction, showToast, dismissToast } = useToastState();
  const {
    view,
    entryId,
    navDirection,
    setView,
    resetToView,
    playlistId,
    artist,
    artistProvider,
    artistId,
    targetUserId,
    externalPlaylist,
    setExternalPlaylist,
    resolveExternalPlaylist,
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
  } = useNavigationState();

  const langRef = useRef<string>("ru");
  const syncCloudRef = useRef<(forceAuthenticated?: boolean) => Promise<void>>(async () => {});
  const syncCloudBridge = useCallback(
    (forceAuthenticated?: boolean) => syncCloudRef.current(forceAuthenticated),
    [],
  );
  const forcedSignOutRef = useRef<() => void>(() => {});
  const forcedSignOutBridge = useCallback(() => forcedSignOutRef.current(), []);

  const {
    playbackSlice,
    librarySlice,
    sessionSlice,
    latestSeqRef,
    hasEverPlayed,
    setHasEverPlayed,
    cacheProgress,
    activeRoom,
    setActiveRoom,
    refresh,
  } = useTauriStateBridge({
    langRef,
    showToast,
    setView,
    setIsSettingsOpen,
    syncCloudSettings: syncCloudBridge,
    onForcedSignOut: forcedSignOutBridge,
    hasTriggeredAutoplayRef,
  });

  // Без трека полноэкранному плееру нечего показать: не открываем его и закрываем, когда трек исчез
  const hasTrack = Boolean(playbackSlice?.now_playing);
  const hasTrackRef = useRef(hasTrack);
  hasTrackRef.current = hasTrack;
  const setFullscreenOpen = useCallback((open: boolean) => {
    setFullscreenOpenState(open && hasTrackRef.current);
  }, []);
  useEffect(() => {
    if (!hasTrack) setFullscreenOpenState(false);
  }, [hasTrack]);

  const isAuthenticated = sessionSlice?.account_state?.kind === "authenticated";
  const isServerOffline = Boolean(sessionSlice?.server_offline);
  const authenticatedUserId =
    sessionSlice?.account_state?.kind === "authenticated"
      ? sessionSlice.account_state.user_id
      : null;

  const lang = normalizeLang(sessionSlice?.language);
  langRef.current = lang;

  // Язык страницы нужен программам чтения с экрана и подписям, которые темы рисуют в CSS
  useEffect(() => {
    document.documentElement.lang = lang;
  }, [lang]);

  const { syncCloudSettings, resetCloudSettingsSync } = useCloudSettingsSync(isAuthenticated);
  syncCloudRef.current = syncCloudSettings;

  useEffect(() => {
    if (authenticatedUserId) void restoreAccountStorage(String(authenticatedUserId));
  }, [authenticatedUserId]);

  const { resetListenAccumulator } = useListenAccumulator({
    nowPlaying: playbackSlice?.now_playing ?? null,
    playerStatus: playbackSlice?.player?.status,
    serverOffline: isServerOffline,
  });

  const library = librarySlice?.library ?? EMPTY_TRACKS;
  const playlists = librarySlice?.playlists ?? EMPTY_PLAYLISTS;
  const history = librarySlice?.history ?? EMPTY_HISTORY;

  const favoriteKeysSet = useMemo(() => {
    const set = new Set<string>();
    for (const t of library) {
      set.add(`${t.provider}:${t.id}`);
    }
    return set;
  }, [library]);

  const combinedState = useMemo<FullState | null>(() => {
    if (!playbackSlice || !librarySlice || !sessionSlice) return null;
    return {
      seq: latestSeqRef.current,
      ...playbackSlice,
      ...librarySlice,
      ...sessionSlice,
    };
  }, [playbackSlice, librarySlice, sessionSlice, latestSeqRef]);

  const {
    waveTracks,
    setWaveTracks,
    isWaveActive,
    setIsWaveActive,
    waveLoading,
    waveOffline,
    waveMood,
    setWaveMood,
    waveLanguage,
    setWaveLanguage,
    waveStyleClusterId,
    waveNovelty,
    applyWaveTuning,
    regenerateWave,
    loadMoreWaveArc,
    startTrackStation,
    excludeTrackFromTaste,
    activeMixContext,
    setActiveMixContext,
    smartTrackKeys,
    smartShuffle,
    setSmartShuffle,
    expandQueueTracks,
    playNextTrack,
    toggleShuffle,
    toggleSmartShuffle,
    cycleShuffleMode,
    playTracks,
  } = useAutoplayAndQueue({
    state: combinedState,
    lang,
    refresh,
    showToast,
    setHasEverPlayed,
  });

  const resetSessionCaches = useCallback(
    (reason?: AccountChangeReason) => {
      setWaveTracks([]);
      setIsWaveActive(false);
      setActiveMixContext(null);
      setExternalPlaylist(null);
      setActiveRoom(null);
      setHasEverPlayed(false);
      setFullscreenOpen(false);
      hasTriggeredAutoplayRef.current = false;
      resetCloudSettingsSync();
      resetListenAccumulator();
      try {
        localStorage.removeItem(STORAGE_KEYS.WAVE_CACHE);
        localStorage.removeItem(STORAGE_KEYS.HOME_RECS);
        localStorage.removeItem(STORAGE_KEYS.HOME_EXPLORE);
      } catch {}
      notifyAccountChanged(reason);
    },
    [
      setWaveTracks,
      setIsWaveActive,
      setActiveMixContext,
      setExternalPlaylist,
      setActiveRoom,
      setHasEverPlayed,
      setFullscreenOpen,
      resetCloudSettingsSync,
      resetListenAccumulator,
    ],
  );

  forcedSignOutRef.current = () => {
    clearAccountLocalStorage();
    if (typeof document !== "undefined") {
      applyUserFont("Inter");
    }
    resetSessionCaches("logout");
    resetToView("auth");
  };

  const {
    isAuthModalOpen,
    setIsAuthModalOpen,
    openAuthModal,
    closeAuthModal,
    logoutAccount,
  } = useAccountState({
    setView,
    resetToView,
    setIsSettingsOpen,
    refresh,
    showToast,
    resetSessionCaches,
  });

  const toastActionsValue = useMemo<ToastActions>(
    () => ({ showToast, dismissToast }),
    [showToast, dismissToast],
  );

  const toastValue = useMemo<ToastStore>(
    () => ({ toast, toastError, toastAction, showToast, dismissToast }),
    [toast, toastError, toastAction, showToast, dismissToast],
  );

  const navigationValue = useMemo<NavigationStore>(
    () => ({
      view,
      entryId,
      navDirection,
      playlistId,
      artist,
      artistProvider,
      artistId,
      targetUserId,
      fullscreenOpen,
      setFullscreenOpen,
      setView,
      resetToView,
      navigateTo,
      canGoBack,
      goBack,
      canGoForward,
      goForward,
      sidebarCollapsed,
      setSidebarCollapsed,
      toggleSidebarCollapsed,
      isSettingsOpen,
      setIsSettingsOpen,
      openSettings,
      closeSettings,
    }),
    [
      view,
      entryId,
      navDirection,
      playlistId,
      artist,
      artistProvider,
      artistId,
      targetUserId,
      fullscreenOpen,
      setFullscreenOpen,
      setView,
      resetToView,
      navigateTo,
      canGoBack,
      goBack,
      canGoForward,
      goForward,
      sidebarCollapsed,
      setSidebarCollapsed,
      toggleSidebarCollapsed,
      isSettingsOpen,
      setIsSettingsOpen,
      openSettings,
      closeSettings,
    ],
  );

  const waveValue = useMemo<WaveStore>(
    () => ({
      waveTracks,
      setWaveTracks,
      isWaveActive,
      setIsWaveActive,
      waveLoading,
      waveOffline,
      waveMood,
      setWaveMood,
      waveLanguage,
      setWaveLanguage,
      waveStyleClusterId,
      waveNovelty,
      applyWaveTuning,
      regenerateWave,
      loadMoreWaveArc,
      startTrackStation,
      excludeTrackFromTaste,
    }),
    [
      waveTracks,
      setWaveTracks,
      isWaveActive,
      setIsWaveActive,
      waveLoading,
      waveOffline,
      waveMood,
      setWaveMood,
      waveLanguage,
      setWaveLanguage,
      waveStyleClusterId,
      waveNovelty,
      applyWaveTuning,
      regenerateWave,
      loadMoreWaveArc,
      startTrackStation,
      excludeTrackFromTaste,
    ],
  );

  const playbackStateValue = useMemo<PlaybackStateStore>(
    () => ({
      playbackLoaded: playbackSlice !== null,
      player: playbackSlice?.player ?? null,
      nowPlaying: playbackSlice?.now_playing ?? null,
      queue: playbackSlice?.queue ?? EMPTY_TRACKS,
      queueIndex: playbackSlice?.queue_index ?? null,
      volumePercent: playbackSlice?.volume_percent ?? 100,
      statusMessage: playbackSlice?.status_message ?? "",
      hasEverPlayed,
      setHasEverPlayed,
      activeMixContext,
      setActiveMixContext,
      smartShuffle,
      setSmartShuffle,
      smartTrackKeys,
      expandQueueTracks,
      playNextTrack,
      toggleShuffle,
      toggleSmartShuffle,
      cycleShuffleMode,
      playTracks,
    }),
    [
      playbackSlice,
      hasEverPlayed,
      setHasEverPlayed,
      activeMixContext,
      setActiveMixContext,
      smartShuffle,
      setSmartShuffle,
      smartTrackKeys,
      expandQueueTracks,
      playNextTrack,
      toggleShuffle,
      toggleSmartShuffle,
      cycleShuffleMode,
      playTracks,
    ],
  );

  const libraryValue = useMemo<LibraryStore>(
    () => ({
      libraryLoaded: librarySlice !== null,
      library,
      playlists,
      history,
      favoriteKeysSet,
      externalPlaylist,
      setExternalPlaylist,
      resolveExternalPlaylist,
      cacheProgress,
    }),
    [librarySlice, library, playlists, history, favoriteKeysSet, externalPlaylist, setExternalPlaylist, resolveExternalPlaylist, cacheProgress],
  );

  const sessionValue = useMemo<SessionStore>(
    () => ({
      sessionLoaded: sessionSlice !== null,
      lang,
      providers: sessionSlice?.providers ?? EMPTY_PROVIDERS,
      soundcloudEnabled: Boolean(sessionSlice?.soundcloud_enabled),
      yandexEnabled: Boolean(sessionSlice?.yandex_enabled),
      deezerEnabled: Boolean(sessionSlice?.deezer_enabled),
      spotifyEnabled: Boolean(sessionSlice?.spotify_enabled),
      youtubeMusicEnabled: Boolean(sessionSlice?.youtube_music_enabled),
      vkMusicEnabled: Boolean(sessionSlice?.vk_music_enabled),
      userProfile: sessionSlice?.user_profile ?? null,
      accountState: sessionSlice?.account_state ?? null,
      serverOffline: isServerOffline,
      needsUserSelection: Boolean(sessionSlice?.needs_user_selection),
      waveSource: sessionSlice?.wave_source ?? "favorites",
      imageProxy: sessionSlice?.image_proxy ?? null,
      discordRpc: Boolean(sessionSlice?.discord_rpc),
      refresh,
      isAuthModalOpen,
      setIsAuthModalOpen,
      openAuthModal,
      closeAuthModal,
      logoutAccount,
      resetSessionCaches,
      syncCloudSettings,
    }),
    [
      sessionSlice,
      lang,
      isServerOffline,
      refresh,
      isAuthModalOpen,
      setIsAuthModalOpen,
      openAuthModal,
      closeAuthModal,
      logoutAccount,
      resetSessionCaches,
      syncCloudSettings,
    ],
  );

  const roomValue = useMemo<RoomStore>(
    () => ({ activeRoom, setActiveRoom }),
    [activeRoom, setActiveRoom],
  );

  const hasActivePlayback = Boolean(playbackSlice?.now_playing);
  const playingTrackKey = useMemo(() => {
    const np = playbackSlice?.now_playing;
    const st = playbackSlice?.player?.status;
    if (!np || (st !== "playing" && st !== "buffering")) return null;
    return trackKey(np);
  }, [playbackSlice?.now_playing, playbackSlice?.player?.status]);

  return (
    <ToastActionsContext.Provider value={toastActionsValue}>
      <ToastContext.Provider value={toastValue}>
        <NavigationContext.Provider value={navigationValue}>
          <SessionContext.Provider value={sessionValue}>
            <FavoriteKeysContext.Provider value={libraryValue.favoriteKeysSet}>
              <LibraryContext.Provider value={libraryValue}>
                <RoomContext.Provider value={roomValue}>
                  <WaveContext.Provider value={waveValue}>
                    <PlaybackActiveContext.Provider value={hasActivePlayback}>
                      <PlayingTrackKeyContext.Provider value={playingTrackKey}>
                        <PlaybackStateContext.Provider value={playbackStateValue}>
                          <SearchProvider>
                            <AccountSubscriptionProvider
                              isAuthenticated={isAuthenticated}
                              serverOffline={isServerOffline}
                              userId={authenticatedUserId}
                            >
                              {children}
                            </AccountSubscriptionProvider>
                          </SearchProvider>
                        </PlaybackStateContext.Provider>
                      </PlayingTrackKeyContext.Provider>
                    </PlaybackActiveContext.Provider>
                  </WaveContext.Provider>
                </RoomContext.Provider>
              </LibraryContext.Provider>
            </FavoriteKeysContext.Provider>
          </SessionContext.Provider>
        </NavigationContext.Provider>
      </ToastContext.Provider>
    </ToastActionsContext.Provider>
  );
}
