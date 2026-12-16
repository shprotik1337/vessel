import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { listen } from "@tauri-apps/api/event";

import type {
  FullState,
  Playlist,
  RoomDetail,
} from "../api/types";
import { normalizeLang } from "../i18n";
import { notifyAccountChanged, setActiveImageProxy, type AccountChangeReason } from "../lib/utils";
import { emitAppEvent, emitServerReconnectedCoordinated, onAppEvent } from "../lib/appEvents";
import * as api from "../api/commands";
import type {
  AppStore,
  CacheCompletePayload,
  CacheProgressPayload,
  NavigationStore,
  PlayerCoreStore,
  ToastStore,
  WaveStore,
} from "./storeTypes";
import { useToastState } from "./useToastState";
import { useNavigationState } from "./useNavigationState";
import { useAccountState } from "./useAccountState";
import { useAutoplayAndQueue } from "./useAutoplayAndQueue";
import { AccountSubscriptionProvider } from "./AccountContext";
import { SearchProvider } from "./SearchContext";
import { loadStoredEqualizer } from "../components/player/equalizerData";
import { syncEqualizer } from "../components/player/equalizerSync";

const EMPTY_PLAYLISTS: Playlist[] = [];

interface ToastActions {
  showToast: ToastStore["showToast"];
  dismissToast: ToastStore["dismissToast"];
}

const ToastContext = createContext<ToastStore | null>(null);
const ToastActionsContext = createContext<ToastActions | null>(null);
const NavigationContext = createContext<NavigationStore | null>(null);
const WaveContext = createContext<WaveStore | null>(null);
const PlayerCoreContext = createContext<PlayerCoreStore | null>(null);

export function AppProvider({ children }: { children: ReactNode }) {
  const [state, setState] = useState<FullState | null>(null);
  const [hasEverPlayed, setHasEverPlayed] = useState<boolean>(false);
  const [cacheProgress, setCacheProgress] = useState<CacheProgressPayload | null>(null);
  const [fullscreenOpen, setFullscreenOpen] = useState<boolean>(false);
  const [activeRoom, setActiveRoom] = useState<RoomDetail | null>(null);

  const playlists = useMemo(() => state?.playlists ?? EMPTY_PLAYLISTS, [state?.playlists]);

  const hasCheckedAuthOnStartupRef = useRef(false);
  const hasTriggeredAutoplayRef = useRef(false);
  const lastAutoCachedTrackKeyRef = useRef<string | null>(null);
  const listenAccumulatorRef = useRef<{
    key: string | null;
    accumulatedMs: number;
    reported: boolean;
    lastTick: number | null;
  }>({
    key: null,
    accumulatedMs: 0,
    reported: false,
    lastTick: null,
  });
  const lastErrorRef = useRef<string | null>(null);
  const lastNoticeRef = useRef<string | null>(null);
  const cloudSettingsVersionRef = useRef<number>(0);
  const cloudSaveTimerRef = useRef<number | null>(null);
  const refreshInFlightRef = useRef<Promise<void> | null>(null);
  const refreshTrailingRef = useRef<Promise<void> | null>(null);
  const isAuthenticatedRef = useRef<boolean>(false);
  isAuthenticatedRef.current = state?.account_state?.kind === "authenticated";
  const isServerOfflineRef = useRef<boolean>(false);
  isServerOfflineRef.current = Boolean(state?.server_offline);

  const { toast, toastError, toastAction, showToast, dismissToast } = useToastState();

  const {
    view,
    setView,
    playlistId,
    artist,
    artistProvider,
    artistId,
    targetUserId,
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

  const favoriteKeysSet = useMemo(() => {
    const set = new Set<string>();
    if (state?.library) {
      for (const t of state.library) {
        set.add(`${t.provider}:${t.id}`);
      }
    }
    return set;
  }, [state?.library]);

  const lang = normalizeLang(state?.language);
  const langRef = useRef(lang);
  langRef.current = lang;

  const triggerAutoplayLast = useCallback((fresh: FullState) => {
    if (hasTriggeredAutoplayRef.current) return;
    const autoplay = localStorage.getItem("vessel_autoplay_last") === "true";
    if (
      autoplay &&
      fresh.now_playing &&
      fresh.player?.status !== "playing" &&
      fresh.player?.status !== "buffering"
    ) {
      hasTriggeredAutoplayRef.current = true;
      const idx = fresh.queue_index ?? 0;
      if (fresh.queue && fresh.queue.length > 0) {
        void api.playTracks(fresh.queue, idx);
      } else {
        void api.play(fresh.now_playing);
      }
    }
  }, []);

  const buildLocalSettingsSnapshot = useCallback((): api.SyncedUserSettings => {
    const customRaw = localStorage.getItem("vessel_customization_v2");
    let customParsed: any = null;
    if (customRaw) {
      try { customParsed = JSON.parse(customRaw); } catch {}
    }
    const presetsRaw = localStorage.getItem("vessel_customization_user_presets_v2");
    let presetsParsed: any = null;
    if (presetsRaw) {
      try { presetsParsed = JSON.parse(presetsRaw); } catch {}
    }
    const rawCrossfade = Number(localStorage.getItem("vessel_crossfade_sec") || 5);
    const crossfadeSec = Number.isFinite(rawCrossfade) ? Math.max(0, Math.round(rawCrossfade)) : 5;
    return {
      schema_version: 2,
      customization: customParsed,
      user_presets: presetsParsed,
      font: localStorage.getItem("vessel_font") || undefined,
      auto_similar: localStorage.getItem("vessel_auto_similar") !== "false",
      audio_agc: localStorage.getItem("vessel_audio_agc") === "true",
      autoplay_last: localStorage.getItem("vessel_autoplay_last") === "true",
      crossfade_enabled: localStorage.getItem("vessel_crossfade_enabled") === "true",
      crossfade_sec: crossfadeSec,
    };
  }, []);

  const pushCloudSettings = useCallback(async () => {
    if (!isAuthenticatedRef.current) return;
    const settings = buildLocalSettingsSnapshot();
    try {
      const saved = await api.authSaveUserSettings({
        settings,
        expected_version: cloudSettingsVersionRef.current,
      });
      if (saved && typeof saved.version === "number") {
        cloudSettingsVersionRef.current = saved.version;
      }
    } catch {
      // При конфликте версий подтягиваем актуальную версию сервера и повторяем запись один раз
      try {
        const latest = await api.authGetUserSettings();
        cloudSettingsVersionRef.current = latest.version ?? cloudSettingsVersionRef.current;
        const retried = await api.authSaveUserSettings({
          settings,
          expected_version: cloudSettingsVersionRef.current,
        });
        if (retried && typeof retried.version === "number") {
          cloudSettingsVersionRef.current = retried.version;
        }
      } catch (retryErr) {
        console.warn("[vessel] cloud settings save skipped:", retryErr);
      }
    }
  }, [buildLocalSettingsSnapshot]);

  useEffect(() => {
    const onDirty = () => {
      if (!isAuthenticatedRef.current) return;
      if (cloudSaveTimerRef.current !== null) {
        window.clearTimeout(cloudSaveTimerRef.current);
      }
      cloudSaveTimerRef.current = window.setTimeout(() => {
        cloudSaveTimerRef.current = null;
        void pushCloudSettings();
      }, 1200);
    };
    const offDirty = onAppEvent("vessel:settings-dirty", onDirty);
    return () => {
      offDirty();
      if (cloudSaveTimerRef.current !== null) {
        window.clearTimeout(cloudSaveTimerRef.current);
        cloudSaveTimerRef.current = null;
      }
    };
  }, [pushCloudSettings]);

  const syncCloudSettings = useCallback(async () => {
    try {
      const local = buildLocalSettingsSnapshot();
      const resp = await api.authSyncSettings(local);
      if (resp && typeof resp.version === "number") {
        cloudSettingsVersionRef.current = resp.version;
      }
      if (resp && resp.settings) {
        emitAppEvent("vessel:cloud-settings-synced", resp.settings);
        if (typeof resp.settings.auto_similar === "boolean") {
          localStorage.setItem("vessel_auto_similar", String(resp.settings.auto_similar));
        }
        if (typeof resp.settings.audio_agc === "boolean") {
          localStorage.setItem("vessel_audio_agc", String(resp.settings.audio_agc));
          void api.setAudioAgc(resp.settings.audio_agc);
        }
        if (typeof resp.settings.autoplay_last === "boolean") {
          localStorage.setItem("vessel_autoplay_last", String(resp.settings.autoplay_last));
        }
        if (typeof resp.settings.crossfade_enabled === "boolean") {
          localStorage.setItem("vessel_crossfade_enabled", String(resp.settings.crossfade_enabled));
          if (!resp.settings.crossfade_enabled) {
            void api.setCrossfade(0);
          }
        }
        if (typeof resp.settings.crossfade_sec === "number") {
          localStorage.setItem("vessel_crossfade_sec", String(resp.settings.crossfade_sec));
          if (resp.settings.crossfade_enabled) {
            void api.setCrossfade(resp.settings.crossfade_sec * 1000);
          }
        }
      }
    } catch (e) {
      console.warn("[vessel] settings sync warning:", e);
    }
  }, [buildLocalSettingsSnapshot]);

  const refresh = useCallback(async () => {
    const runFetch = () => {
      let run: Promise<void> | null = null;
      run = (async () => {
        try {
          const fresh = await api.getState();
          setActiveImageProxy(fresh.image_proxy);
          setState(fresh);
          if (
            fresh.player?.status === "playing" ||
            fresh.player?.status === "buffering"
          ) {
            setHasEverPlayed(true);
          }
          if (!hasCheckedAuthOnStartupRef.current) {
            hasCheckedAuthOnStartupRef.current = true;
            if (!fresh.account_state || fresh.account_state.kind === "signed_out") {
              setView("auth");
            } else {
              triggerAutoplayLast(fresh);
              void syncCloudSettings();
            }
          }
        } catch (error) {
          console.error("get_state failed", error);
          showToast("Не удалось получить состояние", true);
        } finally {
          if (refreshInFlightRef.current === run) {
            refreshInFlightRef.current = null;
          }
        }
      })();
      refreshInFlightRef.current = run;
      return run;
    };

    if (refreshInFlightRef.current) {
      if (!refreshTrailingRef.current) {
        const trailing = refreshInFlightRef.current.then(
          () => {
            refreshTrailingRef.current = null;
            return runFetch();
          },
          () => {
            refreshTrailingRef.current = null;
            return runFetch();
          },
        );
        refreshTrailingRef.current = trailing;
      }
      return refreshTrailingRef.current;
    }

    return runFetch();
  }, [showToast, triggerAutoplayLast, setView, syncCloudSettings]);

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
    externalPlaylist,
    setExternalPlaylist,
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
    state,
    lang,
    refresh,
    showToast,
    setHasEverPlayed,
  });

  const resetSessionCaches = useCallback((reason?: AccountChangeReason) => {
    setWaveTracks([]);
    setIsWaveActive(false);
    setActiveMixContext(null);
    setExternalPlaylist(null);
    setActiveRoom(null);
    setHasEverPlayed(false);
    hasTriggeredAutoplayRef.current = false;
    lastAutoCachedTrackKeyRef.current = null;
    cloudSettingsVersionRef.current = 0;
    if (cloudSaveTimerRef.current !== null) {
      window.clearTimeout(cloudSaveTimerRef.current);
      cloudSaveTimerRef.current = null;
    }
    listenAccumulatorRef.current = {
      key: null,
      accumulatedMs: 0,
      reported: false,
      lastTick: null,
    };
    try {
      localStorage.removeItem("vessel_wave_cache_v1");
      localStorage.removeItem("vessel_home_recs_v1");
      localStorage.removeItem("vessel_home_explore_v1");
    } catch {}
    notifyAccountChanged(reason);
  }, [setWaveTracks, setIsWaveActive, setActiveMixContext, setExternalPlaylist]);

  const {
    isAuthModalOpen,
    setIsAuthModalOpen,
    isMigrationModalOpen,
    setIsMigrationModalOpen,
    openAuthModal,
    closeAuthModal,
    logoutAccount,
  } = useAccountState({
    setView,
    setIsSettingsOpen,
    refresh,
    showToast,
    resetSessionCaches,
  });

  // Синхронизация Crossfade, AGC, автокэша и DSP (EQ / preamp / speed) при старте приложения
  useEffect(() => {
    const cfEnabled = localStorage.getItem("vessel_crossfade_enabled") === "true";
    const cfSec = Number(localStorage.getItem("vessel_crossfade_sec") || 5);
    void api.setCrossfade(cfEnabled ? cfSec * 1000 : 0);
    void api.setAudioAgc(localStorage.getItem("vessel_audio_agc") === "true");
    const autoCacheEnabled = localStorage.getItem("vessel_auto_cache") !== "false";
    void api.setAutoCache(autoCacheEnabled);
    const initialEq = loadStoredEqualizer();
    syncEqualizer(initialEq.enabled, initialEq.bands);
    void api.setAudioPreamp(initialEq.preampDb).catch(() => {});
    void api.setPlaybackSpeed(initialEq.playbackRate).catch(() => {});
  }, []);

  // Кэширование воспроизводимого трека
  useEffect(() => {
    const track = state?.now_playing;
    if (!track || state?.server_offline) return;
    const autoCacheEnabled = localStorage.getItem("vessel_auto_cache") !== "false";
    if (!autoCacheEnabled) return;
    const key = `${track.provider}:${track.id}`;
    if (lastAutoCachedTrackKeyRef.current === key) return;
    lastAutoCachedTrackKeyRef.current = key;
    void api.downloadTrackToCache(track).catch(() => {});
  }, [state?.now_playing, state?.server_offline]);

  const nowPlayingRef = useRef(state?.now_playing ?? null);
  nowPlayingRef.current = state?.now_playing ?? null;
  const playerPosMsRef = useRef(state?.player?.position_ms ?? 0);
  playerPosMsRef.current = state?.player?.position_ms ?? 0;

  const currentTrackKey = state?.now_playing
    ? `${state.now_playing.provider}:${state.now_playing.id}`
    : null;
  const playerStatus = state?.player?.status;

  // Live-лента платформы «Сейчас популярно в Vessel» (15-секундный порог чистого воспроизведения)
  useEffect(() => {
    const track = nowPlayingRef.current;
    const isPlaying = playerStatus === "playing" || playerStatus === "buffering";

    if (!track || !currentTrackKey) {
      listenAccumulatorRef.current = {
        key: null,
        accumulatedMs: 0,
        reported: false,
        lastTick: null,
      };
      return;
    }

    // Смена трека: полный сброс аккумулятора
    if (listenAccumulatorRef.current.key !== currentTrackKey) {
      listenAccumulatorRef.current = {
        key: currentTrackKey,
        accumulatedMs: 0,
        reported: false,
        lastTick: isPlaying ? Date.now() : null,
      };
    }

    if (!isPlaying) {
      // Пауза: замораживаем таймер
      listenAccumulatorRef.current.lastTick = null;
      return;
    }

    // Воспроизведение: аккумулируем время звука
    if (listenAccumulatorRef.current.lastTick === null) {
      listenAccumulatorRef.current.lastTick = Date.now();
    }

    const interval = setInterval(() => {
      const activeTrack = nowPlayingRef.current;
      if (!activeTrack) return;
      const now = Date.now();

      // Повтор / Loop / перемотка в начало: сбрасываем флаг, чтобы учесть повторное прослушивание
      if (listenAccumulatorRef.current.reported) {
        if (playerPosMsRef.current < 2000) {
          listenAccumulatorRef.current.accumulatedMs = 0;
          listenAccumulatorRef.current.reported = false;
          listenAccumulatorRef.current.lastTick = now;
        }
        return;
      }

      const last = listenAccumulatorRef.current.lastTick ?? now;
      listenAccumulatorRef.current.lastTick = now;
      const delta = now - last;
      if (delta > 0 && delta < 2000) {
        listenAccumulatorRef.current.accumulatedMs += delta;
      }

      // 15 секунд (или 50% длительности очень короткого трека)
      const targetMs =
        activeTrack.duration_ms && activeTrack.duration_ms < 30_000
          ? Math.min(15_000, activeTrack.duration_ms * 0.5)
          : 15_000;

      if (listenAccumulatorRef.current.accumulatedMs >= targetMs && !isServerOfflineRef.current) {
        listenAccumulatorRef.current.reported = true;
        void api.reportNowPlaying(activeTrack).catch(() => {});
      }
    }, 500);

    return () => {
      clearInterval(interval);
    };
  }, [currentTrackKey, playerStatus]);

  useEffect(() => {
    setActiveImageProxy(state?.image_proxy);
  }, [state?.image_proxy]);

  useEffect(() => {
    let cancelled = false;
    void refresh();

    const registerUnlisten = (promise: Promise<() => void>) => {
      void promise.then((fn) => {
        if (cancelled) fn();
      });
      return promise;
    };

    const unlistenState = registerUnlisten(
      listen<FullState>("state", (event) => {
        setState(event.payload);
        if (event.payload.account_state?.kind === "signed_out") {
          setIsSettingsOpen(false);
          setView("auth");
        }
        if (
          event.payload.player?.status === "playing" ||
          event.payload.player?.status === "buffering"
        ) {
          setHasEverPlayed(true);
        }
      }),
    );
    const unlistenReconnected = registerUnlisten(
      listen("server-reconnected", () => {
        void refresh();
        void syncCloudSettings();
        emitServerReconnectedCoordinated();
        showToast(
          langRef.current === "ru"
            ? "Подключение к серверу восстановлено"
            : "Server connection restored",
        );
      }),
    );
    const unlistenCacheProgress = registerUnlisten(
      listen<CacheProgressPayload>("cache-progress", (event) => {
        setCacheProgress(event.payload);
      }),
    );
    const unlistenCacheComplete = registerUnlisten(
      listen<CacheCompletePayload>("cache-complete", (event) => {
        setCacheProgress(null);
        void refresh();
        const res = event.payload;
        if (res.downloaded === 0 && res.failed === 0) {
          showToast(
            langRef.current === "ru"
              ? `Все треки уже в кэше (${res.skipped})`
              : `All tracks are already cached (${res.skipped})`,
            false,
            5000,
          );
        } else {
          const parts: string[] = [];
          if (res.downloaded > 0) {
            parts.push(
              langRef.current === "ru"
                ? `Скачано в кэш: ${res.downloaded}`
                : `Downloaded: ${res.downloaded}`,
            );
          }
          if (res.skipped > 0) {
            parts.push(
              langRef.current === "ru"
                ? `уже в кэше: ${res.skipped}`
                : `already cached: ${res.skipped}`,
            );
          }
          if (res.failed > 0) {
            parts.push(langRef.current === "ru" ? `сбоев: ${res.failed}` : `failed: ${res.failed}`);
          }
          showToast(parts.join(" · "), res.failed > 0 && res.downloaded === 0, 5500);
        }
      }),
    );

    const onVisibilityChange = () => {
      if (document.visibilityState === "visible") {
        void refresh();
      }
    };
    document.addEventListener("visibilitychange", onVisibilityChange);

    return () => {
      cancelled = true;
      document.removeEventListener("visibilitychange", onVisibilityChange);
      void unlistenState.then((fn) => fn());
      void unlistenReconnected.then((fn) => fn());
      void unlistenCacheProgress.then((fn) => fn());
      void unlistenCacheComplete.then((fn) => fn());
    };
  }, [refresh, showToast, syncCloudSettings, setView, setIsSettingsOpen]);

  useEffect(() => {
    let cancelled = false;
    void api.communityRoomCurrent().then((res) => {
      if (!cancelled && res.room) setActiveRoom(res.room);
    }).catch(() => {});

    const registerUnlisten = (promise: Promise<() => void>) => {
      void promise.then((fn) => {
        if (cancelled) fn();
      });
      return promise;
    };

    const unlistenRoomUpdated = registerUnlisten(
      listen<RoomDetail | null>("vessel:room-updated", (event) => {
        setActiveRoom(event.payload ?? null);
      }),
    );
    const unlistenRoomClosed = registerUnlisten(
      listen<{ room_id: string; reason: string }>("vessel:room-closed", (event) => {
        setActiveRoom(null);
        if (event.payload?.reason) {
          showToast(event.payload.reason, false);
        }
        setView((cur) => (cur === "room" ? "community" : cur));
      }),
    );
    const unlistenRoomKicked = registerUnlisten(
      listen<{ room_id: string; reason: string }>("vessel:room-kicked", (event) => {
        setActiveRoom(null);
        showToast(event.payload?.reason || "Вас исключили из комнаты", true);
        setView((cur) => (cur === "room" ? "community" : cur));
      }),
    );
    const unlistenRoomError = registerUnlisten(
      listen<string>("vessel:room-error", (event) => {
        if (event.payload) {
          showToast(event.payload, true);
        }
      }),
    );
    return () => {
      cancelled = true;
      void unlistenRoomUpdated.then((fn) => fn());
      void unlistenRoomClosed.then((fn) => fn());
      void unlistenRoomKicked.then((fn) => fn());
      void unlistenRoomError.then((fn) => fn());
    };
  }, [setView, showToast]);

  useEffect(() => {
    if (state?.player.status === "error" && state?.status_message) {
      if (lastErrorRef.current !== state.status_message) {
        lastErrorRef.current = state.status_message;
        const msg = state.status_message.toLowerCase();
        const isFileCacheErr =
          msg.includes("os error 2") ||
          msg.includes("не удается найти указанный файл") ||
          msg.includes("no such file or directory") ||
          msg.includes("кэш-файл") ||
          msg.includes("локальный кэш");
        if (!isFileCacheErr) {
          showToast(state.status_message, true);
        }
      }
    } else if (state?.player.status !== "error") {
      lastErrorRef.current = null;
      if (state?.status_message) {
        const msg = state.status_message;
        if (
          msg.includes("пробуем найти") ||
          msg.includes("Воспроизведение через") ||
          msg.includes("Играю клип-версию")
        ) {
          if (lastNoticeRef.current !== msg) {
            lastNoticeRef.current = msg;
            showToast(msg, false);
          }
        }
      }
    }
  }, [state?.player.status, state?.status_message, showToast]);

  const isAuthenticated = state?.account_state?.kind === "authenticated";
  const isServerOffline = Boolean(state?.server_offline);
  const authenticatedUserId =
    state?.account_state?.kind === "authenticated" ? state.account_state.user_id : null;

  const toastActionsValue = useMemo<ToastActions>(
    () => ({ showToast, dismissToast }),
    [showToast, dismissToast],
  );

  const toastValue = useMemo<ToastStore>(
    () => ({
      toast,
      toastError,
      toastAction,
      showToast,
      dismissToast,
    }),
    [toast, toastError, toastAction, showToast, dismissToast],
  );

  const navigationValue = useMemo<NavigationStore>(
    () => ({
      view,
      playlistId,
      artist,
      artistProvider,
      artistId,
      targetUserId,
      fullscreenOpen,
      setFullscreenOpen,
      setView,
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
      playlistId,
      artist,
      artistProvider,
      artistId,
      targetUserId,
      fullscreenOpen,
      setView,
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

  const playerCoreValue = useMemo<PlayerCoreStore>(
    () => ({
      state,
      favoriteKeysSet,
      cacheProgress,
      playlists,
      lang,
      activeMixContext,
      setActiveMixContext,
      externalPlaylist,
      setExternalPlaylist,
      expandQueueTracks,
      playNextTrack,
      smartShuffle,
      setSmartShuffle,
      smartTrackKeys,
      toggleShuffle,
      toggleSmartShuffle,
      cycleShuffleMode,
      playTracks,
      refresh,
      hasEverPlayed,
      setHasEverPlayed,
      isAuthModalOpen,
      setIsAuthModalOpen,
      openAuthModal,
      closeAuthModal,
      isMigrationModalOpen,
      setIsMigrationModalOpen,
      logoutAccount,
      resetSessionCaches,
      syncCloudSettings,
      activeRoom,
      setActiveRoom,
    }),
    [
      state,
      favoriteKeysSet,
      cacheProgress,
      playlists,
      lang,
      activeMixContext,
      setActiveMixContext,
      externalPlaylist,
      setExternalPlaylist,
      expandQueueTracks,
      playNextTrack,
      smartShuffle,
      setSmartShuffle,
      smartTrackKeys,
      toggleShuffle,
      toggleSmartShuffle,
      cycleShuffleMode,
      playTracks,
      refresh,
      hasEverPlayed,
      isAuthModalOpen,
      setIsAuthModalOpen,
      openAuthModal,
      closeAuthModal,
      isMigrationModalOpen,
      setIsMigrationModalOpen,
      logoutAccount,
      resetSessionCaches,
      syncCloudSettings,
      activeRoom,
    ],
  );

  return (
    <ToastActionsContext.Provider value={toastActionsValue}>
      <ToastContext.Provider value={toastValue}>
        <NavigationContext.Provider value={navigationValue}>
          <WaveContext.Provider value={waveValue}>
            <PlayerCoreContext.Provider value={playerCoreValue}>
              <SearchProvider>
                <AccountSubscriptionProvider
                  isAuthenticated={isAuthenticated}
                  serverOffline={isServerOffline}
                  userId={authenticatedUserId}
                >
                  {children}
                </AccountSubscriptionProvider>
              </SearchProvider>
            </PlayerCoreContext.Provider>
          </WaveContext.Provider>
        </NavigationContext.Provider>
      </ToastContext.Provider>
    </ToastActionsContext.Provider>
  );
}

export function useToast(): ToastStore {
  const ctx = useContext(ToastContext);
  if (!ctx) throw new Error("useToast must be used within AppProvider");
  return ctx;
}

export function useToastActions(): ToastActions {
  const ctx = useContext(ToastActionsContext);
  if (!ctx) throw new Error("useToastActions must be used within AppProvider");
  return ctx;
}

export function useNavigation(): NavigationStore {
  const ctx = useContext(NavigationContext);
  if (!ctx) throw new Error("useNavigation must be used within AppProvider");
  return ctx;
}

export function useWave(): WaveStore {
  const ctx = useContext(WaveContext);
  if (!ctx) throw new Error("useWave must be used within AppProvider");
  return ctx;
}

export function usePlayerCore(): PlayerCoreStore {
  const ctx = useContext(PlayerCoreContext);
  if (!ctx) throw new Error("usePlayerCore must be used within AppProvider");
  return ctx;
}

/**
 * Backward-compatible facade combining all 4 narrow store slices.
 * Prefer `useToast()`, `useNavigation()`, `useWave()`, or `usePlayerCore()`
 * in components that only need a single slice.
 */
export function useApp(): AppStore {
  const toast = useToast();
  const navigation = useNavigation();
  const wave = useWave();
  const core = usePlayerCore();
  return useMemo<AppStore>(
    () => ({
      ...toast,
      ...navigation,
      ...wave,
      ...core,
    }),
    [toast, navigation, wave, core],
  );
}
