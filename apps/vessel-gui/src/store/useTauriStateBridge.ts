import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type Dispatch,
  type MutableRefObject,
  type SetStateAction,
} from "react";
import type { FullState, RoomDetail } from "../api/types";
import { STORAGE_KEYS } from "../lib/storageKeys";
import {
  acceptSliceSeq,
  createStateSeqTracker,
  evaluateFullSnapshotSeq,
} from "./stateSeqGuard";
import {
  extractLibrarySlice,
  extractPlaybackSlice,
  extractSessionSlice,
  type LibrarySliceState,
  type PlaybackSliceState,
  type SessionSliceState,
} from "./stateSliceHelpers";
import { subscribeTauriEvent } from "../api/events";
import { setActiveImageProxy } from "../lib/utils";
import { emitServerReconnectedCoordinated } from "../lib/appEvents";
import * as api from "../api/commands";
import type { CacheProgressPayload } from "./storeTypes";
import { loadStoredEqualizer } from "../components/player/equalizerData";
import { syncEqualizer } from "../components/player/equalizerSync";

interface UseTauriStateBridgeParams {
  langRef: MutableRefObject<string>;
  showToast: (message: string, error?: boolean, durationMs?: number) => void;
  setView: Dispatch<SetStateAction<string>>;
  setIsSettingsOpen: Dispatch<SetStateAction<boolean>>;
  syncCloudSettings: (forceAuthenticated?: boolean) => Promise<void>;
  onForcedSignOut?: () => void;
  hasTriggeredAutoplayRef: MutableRefObject<boolean>;
}

export function useTauriStateBridge({
  langRef,
  showToast,
  setView,
  setIsSettingsOpen,
  syncCloudSettings,
  onForcedSignOut,
  hasTriggeredAutoplayRef,
}: UseTauriStateBridgeParams) {
  const [playbackSlice, setPlaybackSlice] = useState<PlaybackSliceState | null>(null);
  const [librarySlice, setLibrarySlice] = useState<LibrarySliceState | null>(null);
  const [sessionSlice, setSessionSlice] = useState<SessionSliceState | null>(null);
  const [hasEverPlayed, setHasEverPlayed] = useState<boolean>(false);
  const [cacheProgress, setCacheProgress] = useState<CacheProgressPayload | null>(null);
  const [activeRoom, setActiveRoom] = useState<RoomDetail | null>(null);

  const stateSeqRef = useRef(createStateSeqTracker(0));
  const latestSeqRef = useRef<number>(0);
  const hasCheckedAuthOnStartupRef = useRef(false);
  const lastErrorRef = useRef<string | null>(null);
  const lastNoticeRef = useRef<string | null>(null);
  const lastAccountKindRef = useRef<string | null>(null);
  const onForcedSignOutRef = useRef(onForcedSignOut);
  onForcedSignOutRef.current = onForcedSignOut;
  const refreshInFlightRef = useRef<Promise<void> | null>(null);
  const refreshTrailingRef = useRef<Promise<void> | null>(null);

  const triggerAutoplayLast = useCallback(
    (fresh: FullState) => {
      if (hasTriggeredAutoplayRef.current) return;
      const autoplay = localStorage.getItem(STORAGE_KEYS.AUTOPLAY_LAST) === "true";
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
    },
    [hasTriggeredAutoplayRef],
  );

  const refresh = useCallback(async (): Promise<void> => {
    const runFetch = (): Promise<void> => {
      let run: Promise<void> | null = null;
      run = (async () => {
        try {
          const fresh = await api.getState();
          const decision =
            typeof fresh.seq === "number"
              ? evaluateFullSnapshotSeq(stateSeqRef.current, fresh.seq)
              : {
                  appliedAny: true,
                  applyPlayback: true,
                  applyQueue: true,
                  applyLibrary: true,
                  applyHistory: true,
                  applyPlaylists: true,
                  applySession: true,
                  needsFollowUpRefresh: false,
                };
          if (!decision.appliedAny) return;
          if (typeof fresh.seq === "number") {
            latestSeqRef.current = Math.max(latestSeqRef.current, fresh.seq);
          }
          if (decision.applySession) {
            setActiveImageProxy(fresh.image_proxy);
            setSessionSlice(extractSessionSlice(fresh));
            const nextKind = fresh.account_state?.kind ?? null;
            if (
              nextKind === "signed_out" &&
              lastAccountKindRef.current !== null &&
              lastAccountKindRef.current !== "signed_out"
            ) {
              onForcedSignOutRef.current?.();
              setIsSettingsOpen(false);
              setView("auth");
            }
            lastAccountKindRef.current = nextKind;
          }
          if (decision.applyPlayback && decision.applyQueue) {
            setPlaybackSlice(extractPlaybackSlice(fresh));
          } else if (decision.applyPlayback || decision.applyQueue) {
            const fullPb = extractPlaybackSlice(fresh);
            setPlaybackSlice((prev) => {
              if (!prev) return fullPb;
              return {
                ...prev,
                ...(decision.applyPlayback
                  ? {
                      player: fullPb.player,
                      now_playing: fullPb.now_playing,
                      volume_percent: fullPb.volume_percent,
                      status_message: fullPb.status_message,
                    }
                  : {}),
                ...(decision.applyQueue
                  ? { queue: fullPb.queue, queue_index: fullPb.queue_index }
                  : {}),
              };
            });
          }
          if (decision.applyLibrary && decision.applyHistory && decision.applyPlaylists) {
            setLibrarySlice(extractLibrarySlice(fresh));
          } else if (decision.applyLibrary || decision.applyHistory || decision.applyPlaylists) {
            const fullLib = extractLibrarySlice(fresh);
            setLibrarySlice((prev) => {
              if (!prev) return fullLib;
              return {
                ...prev,
                ...(decision.applyLibrary ? { library: fullLib.library } : {}),
                ...(decision.applyHistory ? { history: fullLib.history } : {}),
                ...(decision.applyPlaylists ? { playlists: fullLib.playlists } : {}),
              };
            });
          }
          if (decision.needsFollowUpRefresh) {
            queueMicrotask(() => {
              void refresh();
            });
          }
          if (fresh.player?.status === "playing" || fresh.player?.status === "buffering") {
            setHasEverPlayed(true);
          }
          if (!hasCheckedAuthOnStartupRef.current) {
            hasCheckedAuthOnStartupRef.current = true;
            if (!fresh.account_state || fresh.account_state.kind === "signed_out") {
              setView("auth");
            } else {
              triggerAutoplayLast(fresh);
              if (fresh.account_state.kind === "authenticated") {
                void syncCloudSettings(true);
              }
            }
          }
        } catch (error) {
          console.error("get_state failed", error);
          showToast("Не удалось получить состояние", true);
        } finally {
          if (refreshInFlightRef.current === run) refreshInFlightRef.current = null;
        }
      })();
      refreshInFlightRef.current = run;
      return run;
    };

    if (refreshInFlightRef.current) {
      if (!refreshTrailingRef.current) {
        const trailing: Promise<void> = refreshInFlightRef.current.then(
          (): Promise<void> => {
            refreshTrailingRef.current = null;
            return refresh();
          },
          (): Promise<void> => {
            refreshTrailingRef.current = null;
            return refresh();
          },
        );
        refreshTrailingRef.current = trailing;
      }
      return refreshTrailingRef.current;
    }

    return runFetch();
  }, [showToast, triggerAutoplayLast, setView, syncCloudSettings]);

  // Синхронизация Crossfade, AGC, автокэша и DSP (EQ / preamp / speed) при старте приложения
  useEffect(() => {
    const cfEnabled = localStorage.getItem(STORAGE_KEYS.CROSSFADE_ENABLED) === "true";
    const cfSec = Number(localStorage.getItem(STORAGE_KEYS.CROSSFADE_SEC) || 5);
    void api.setCrossfade(cfEnabled ? cfSec * 1000 : 0);
    void api.setAudioAgc(localStorage.getItem(STORAGE_KEYS.AUDIO_AGC) === "true");
    const autoCacheEnabled = localStorage.getItem(STORAGE_KEYS.AUTO_CACHE) !== "false";
    void api.setAutoCache(autoCacheEnabled);
    const initialEq = loadStoredEqualizer();
    syncEqualizer(initialEq.enabled, initialEq.bands);
    void api.setAudioPreamp(initialEq.preampDb).catch(() => {});
    void api.setPlaybackSpeed(initialEq.playbackRate).catch(() => {});
  }, []);

  useEffect(() => {
    setActiveImageProxy(sessionSlice?.image_proxy);
  }, [sessionSlice?.image_proxy]);

  useEffect(() => {
    void refresh();

    const unsubs = [
      subscribeTauriEvent("state:playback", (slice) => {
        if (typeof slice.seq === "number" && !acceptSliceSeq(stateSeqRef.current, "playback", slice.seq)) return;
        if (typeof slice.seq === "number") latestSeqRef.current = Math.max(latestSeqRef.current, slice.seq);
        const { seq: _seq, ...rest } = slice;
        setPlaybackSlice((prev) => (prev ? { ...prev, ...rest } : prev));
        if (slice.player?.status === "playing" || slice.player?.status === "buffering") {
          setHasEverPlayed(true);
        }
      }),
      subscribeTauriEvent("state:queue", (slice) => {
        if (typeof slice.seq === "number" && !acceptSliceSeq(stateSeqRef.current, "queue", slice.seq)) return;
        if (typeof slice.seq === "number") latestSeqRef.current = Math.max(latestSeqRef.current, slice.seq);
        const { seq: _seq, ...rest } = slice;
        setPlaybackSlice((prev) => (prev ? { ...prev, ...rest } : prev));
      }),
      subscribeTauriEvent("state:library", (slice) => {
        if (typeof slice.seq === "number" && !acceptSliceSeq(stateSeqRef.current, "library", slice.seq)) return;
        if (typeof slice.seq === "number") latestSeqRef.current = Math.max(latestSeqRef.current, slice.seq);
        const { seq: _seq, ...rest } = slice;
        setLibrarySlice((prev) => (prev ? { ...prev, ...rest } : prev));
      }),
      subscribeTauriEvent("state:history", (slice) => {
        if (typeof slice.seq === "number" && !acceptSliceSeq(stateSeqRef.current, "history", slice.seq)) return;
        if (typeof slice.seq === "number") latestSeqRef.current = Math.max(latestSeqRef.current, slice.seq);
        const { seq: _seq, ...rest } = slice;
        setLibrarySlice((prev) => (prev ? { ...prev, ...rest } : prev));
      }),
      subscribeTauriEvent("state:playlists", (slice) => {
        if (typeof slice.seq === "number" && !acceptSliceSeq(stateSeqRef.current, "playlists", slice.seq)) return;
        if (typeof slice.seq === "number") latestSeqRef.current = Math.max(latestSeqRef.current, slice.seq);
        const { seq: _seq, ...rest } = slice;
        setLibrarySlice((prev) => (prev ? { ...prev, ...rest } : prev));
      }),
      subscribeTauriEvent("state:session", (slice) => {
        if (typeof slice.seq === "number" && !acceptSliceSeq(stateSeqRef.current, "session", slice.seq)) return;
        if (typeof slice.seq === "number") latestSeqRef.current = Math.max(latestSeqRef.current, slice.seq);
        const { seq: _seq, ...rest } = slice;
        setActiveImageProxy(rest.image_proxy);
        setSessionSlice(rest);
        const nextKind = rest.account_state?.kind ?? null;
        const prevKind = lastAccountKindRef.current;
        lastAccountKindRef.current = nextKind;
        if (nextKind === "signed_out") {
          if (prevKind !== null && prevKind !== "signed_out") {
            onForcedSignOutRef.current?.();
          }
          setIsSettingsOpen(false);
          setView("auth");
        }
      }),
      subscribeTauriEvent("server-reconnected", () => {
        void refresh();
        void syncCloudSettings();
        void api
          .communityRoomCurrent()
          .then((res) => setActiveRoom(res.room ?? null))
          .catch(() => {});
        emitServerReconnectedCoordinated();
        showToast(
          langRef.current === "ru"
            ? "Подключение к серверу восстановлено"
            : "Server connection restored",
        );
      }),
      subscribeTauriEvent("cache-progress", (payload) => setCacheProgress(payload)),
      subscribeTauriEvent("cache-complete", (res) => {
        setCacheProgress(null);
        void refresh();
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
              langRef.current === "ru" ? `Скачано в кэш: ${res.downloaded}` : `Downloaded: ${res.downloaded}`,
            );
          }
          if (res.skipped > 0) {
            parts.push(
              langRef.current === "ru" ? `уже в кэше: ${res.skipped}` : `already cached: ${res.skipped}`,
            );
          }
          if (res.failed > 0) {
            parts.push(langRef.current === "ru" ? `сбоев: ${res.failed}` : `failed: ${res.failed}`);
          }
          showToast(parts.join(" · "), res.failed > 0 && res.downloaded === 0, 5500);
        }
      }),
    ];

    const onVisibilityChange = () => {
      if (document.visibilityState === "visible") void refresh();
    };
    document.addEventListener("visibilitychange", onVisibilityChange);

    return () => {
      document.removeEventListener("visibilitychange", onVisibilityChange);
      for (const unsub of unsubs) unsub();
    };
  }, [refresh, showToast, syncCloudSettings, setView, setIsSettingsOpen, langRef]);

  const roomAccountKey =
    sessionSlice?.account_state?.kind === "authenticated"
      ? sessionSlice.account_state.user_id
      : null;

  useEffect(() => {
    if (!roomAccountKey) {
      setActiveRoom(null);
      return;
    }
    let cancelled = false;
    void api
      .communityRoomCurrent()
      .then((res) => {
        if (!cancelled) setActiveRoom(res.room ?? null);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [roomAccountKey]);

  useEffect(() => {
    const unsubs = [
      subscribeTauriEvent("vessel:room-updated", (payload) => setActiveRoom(payload ?? null)),
      subscribeTauriEvent("vessel:room-closed", (payload) => {
        setActiveRoom(null);
        if (payload?.reason) showToast(payload.reason, false);
        setView((cur) => (cur === "room" ? "community" : cur));
      }),
      subscribeTauriEvent("vessel:room-kicked", (payload) => {
        setActiveRoom(null);
        showToast(payload?.reason || "Вас исключили из комнаты", true);
        setView((cur) => (cur === "room" ? "community" : cur));
      }),
      subscribeTauriEvent("vessel:room-error", (payload) => {
        if (payload) showToast(payload, true);
      }),
    ];
    return () => {
      for (const unsub of unsubs) unsub();
    };
  }, [setView, showToast]);

  const playerStatus = playbackSlice?.player.status;
  const statusMessage = playbackSlice?.status_message ?? "";

  useEffect(() => {
    if (playerStatus === "error" && statusMessage) {
      if (lastErrorRef.current !== statusMessage) {
        lastErrorRef.current = statusMessage;
        const msg = statusMessage.toLowerCase();
        const isFileCacheErr =
          msg.includes("os error 2") ||
          msg.includes("не удается найти указанный файл") ||
          msg.includes("no such file or directory") ||
          msg.includes("кэш-файл") ||
          msg.includes("локальный кэш");
        if (!isFileCacheErr) showToast(statusMessage, true);
      }
    } else if (playerStatus !== "error") {
      lastErrorRef.current = null;
      if (
        statusMessage &&
        (statusMessage.includes("пробуем найти") ||
          statusMessage.includes("Воспроизведение через") ||
          statusMessage.includes("Играю клип-версию")) &&
        lastNoticeRef.current !== statusMessage
      ) {
        lastNoticeRef.current = statusMessage;
        showToast(statusMessage, false);
      }
    }
  }, [playerStatus, statusMessage, showToast]);

  return {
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
  };
}
