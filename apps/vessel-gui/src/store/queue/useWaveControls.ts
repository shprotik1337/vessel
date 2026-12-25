import { useCallback, useEffect, useMemo, useRef, type MutableRefObject } from "react";
import type { FullState, TrackRef } from "../../api/types";
import type { Lang } from "../../i18n";
import { dedupe, trackKey } from "../../lib/utils";
import { STORAGE_KEYS } from "../../lib/storageKeys";
import { emitAppEvent, onAppEvent } from "../../lib/appEvents";
import * as api from "../../api/commands";
import type { PlayTracksOptions, ToastAction } from "../storeTypes";
import { semanticTrackKey } from "../storeUtils";
import {
  beginWaveRequest,
  finishWaveRequest,
  isWaveRequestCurrent,
} from "../../lib/waveLifecycle";
import {
  WAVE_CACHE_STORAGE_KEY,
  clearPersistedWave,
  readPersistedWave,
  writePersistedWave,
} from "./waveStorage";
import type { WaveRuntimeRefs, WaveStateSetters } from "./queueRefs";

interface UseWaveControlsProps {
  state: FullState | null;
  accountKey: string;
  lang: Lang;
  showToast: (message: string, error?: boolean, durationMs?: number, action?: ToastAction) => void;
  playTracks: (
    tracks: TrackRef[],
    start?: number,
    forceNewQueue?: boolean,
    opts?: PlayTracksOptions,
  ) => Promise<void>;
  playNextTrack: () => Promise<void>;
  waveTracks: TrackRef[];
  isWaveActive: boolean;
  waveOffline: boolean;
  waveSetters: WaveStateSetters;
  waveRefs: MutableRefObject<WaveRuntimeRefs>;
}

export function useWaveControls({
  state,
  accountKey,
  lang,
  showToast,
  playTracks,
  playNextTrack,
  waveTracks,
  isWaveActive,
  waveOffline,
  waveSetters,
  waveRefs,
}: UseWaveControlsProps) {
  const stateRef = useRef<FullState | null>(state);
  stateRef.current = state;
  const waveTracksRef = useRef<TrackRef[]>(waveTracks);
  waveTracksRef.current = waveTracks;
  const isWaveActiveRef = useRef(isWaveActive);
  isWaveActiveRef.current = isWaveActive;
  const langRef = useRef(lang);
  langRef.current = lang;

  const {
    setWaveTracks,
    setIsWaveActive,
    setIsWaveActiveState,
    setWaveOffline,
    setWaveLoading,
    setWaveMoodState,
    setWaveLanguageState,
    setWaveStyleClusterIdState,
    setWaveNoveltyState,
  } = waveSetters;

  const regenerateWave = useCallback(
    async (opts?: { force?: boolean; autoplay?: boolean }): Promise<TrackRef[]> => {
      const wr = waveRefs.current;
      const force = opts?.force ?? false;
      const autoplay = opts?.autoplay ?? false;
      if (wr.building && !force) return [];

      const { next, reqId } = beginWaveRequest(wr.lifecycle);
      wr.lifecycle = next;
      wr.building = true;
      setWaveLoading(true);
      try {
        const rawProviders = await api
          .getRecommendationProviders()
          .catch(() => api.getWaveProviders().catch(() => "all"));
        const filter = rawProviders && rawProviders.trim().length > 0 ? rawProviders : "all";
        const resp = await api.startServerWave({
          mood: wr.mood,
          language: wr.language,
          styleClusterId: wr.styleClusterId,
          novelty: wr.novelty,
          size: 20,
          providers: filter,
        });

        // Игнорируем устаревший ответ, если за это время стартовала более новая генерация или сменился аккаунт
        if (!isWaveRequestCurrent(wr.lifecycle, reqId)) {
          return [];
        }

        wr.waveSessionId = resp.session_id;
        setWaveOffline(false);
        const unique = dedupe(resp.tracks);
        setWaveTracks(unique);
        if (unique.length > 0) {
          writePersistedWave(wr.accountKey, resp.session_id, unique);
        }
        wr.initialized = true;
        wr.dirty = false;

        if (autoplay) {
          if (unique.length > 0) {
            setIsWaveActive(true);
            await playTracks(unique, 0, true, { preserveWave: true });
          } else {
            showToast(
              langRef.current === "ru"
                ? "В выбранных сервисах нет треков для Моей волны"
                : "No tracks found for My Wave in selected services",
              true,
            );
          }
        }
        return unique;
      } catch {
        if (isWaveRequestCurrent(wr.lifecycle, reqId)) {
          setWaveOffline(true);
          if (!isWaveActiveRef.current) {
            setWaveTracks([]);
          }
        }
        if (autoplay) {
          showToast(
            langRef.current === "ru"
              ? "Нет подключения к серверу — Моя волна загрузится при появлении сети"
              : "Server unavailable — My Wave will load when online",
            true,
          );
        }
        return [];
      } finally {
        if (isWaveRequestCurrent(wr.lifecycle, reqId)) {
          wr.lifecycle = finishWaveRequest(wr.lifecycle, reqId, {
            initialized: wr.initialized,
          });
          wr.building = wr.lifecycle.building;
          setWaveLoading(wr.lifecycle.loading);
        }
      }
    },
    [playTracks, setIsWaveActive, setWaveLoading, setWaveOffline, setWaveTracks, showToast, waveRefs],
  );

  const setWaveMood = useCallback(
    (mood: string) => {
      const wr = waveRefs.current;
      const normalized = mood.trim() || "ordinary";
      wr.mood = normalized;
      setWaveMoodState(normalized);
      try {
        localStorage.setItem(STORAGE_KEYS.WAVE_MOOD, normalized);
      } catch {
        // ignore
      }
      if (wr.regenTimer) window.clearTimeout(wr.regenTimer);
      wr.regenTimer = window.setTimeout(() => {
        void regenerateWave({ force: true, autoplay: false });
      }, 150);
    },
    [regenerateWave, setWaveMoodState, waveRefs],
  );

  const setWaveLanguage = useCallback(
    (language: string) => {
      const wr = waveRefs.current;
      const normalized = language.trim() || "any";
      wr.language = normalized;
      setWaveLanguageState(normalized);
      try {
        localStorage.setItem(STORAGE_KEYS.WAVE_LANGUAGE, normalized);
      } catch {
        // ignore
      }
      if (wr.regenTimer) window.clearTimeout(wr.regenTimer);
      wr.regenTimer = window.setTimeout(() => {
        void regenerateWave({ force: true, autoplay: false });
      }, 150);
    },
    [regenerateWave, setWaveLanguageState, waveRefs],
  );

  const applyWaveTuning = useCallback(
    async (opts: {
      mood?: string;
      styleClusterId: string | null;
      novelty: "familiar" | "balance" | "fresh";
      language: string;
      autoplay?: boolean;
    }): Promise<TrackRef[]> => {
      const wr = waveRefs.current;
      const nextMood =
        opts.mood !== undefined ? opts.mood.trim() || "ordinary" : wr.mood;
      const nextStyle =
        opts.styleClusterId && opts.styleClusterId !== "auto"
          ? opts.styleClusterId.trim()
          : null;
      const nextNovelty = opts.novelty;
      const nextLang = opts.language.trim() || "any";

      wr.mood = nextMood;
      wr.styleClusterId = nextStyle;
      wr.novelty = nextNovelty;
      wr.language = nextLang;

      if (opts.mood !== undefined) {
        setWaveMoodState(nextMood);
      }
      setWaveStyleClusterIdState(nextStyle);
      setWaveNoveltyState(nextNovelty);
      setWaveLanguageState(nextLang);

      try {
        if (opts.mood !== undefined) {
          localStorage.setItem(STORAGE_KEYS.WAVE_MOOD, nextMood);
        }
        localStorage.setItem(STORAGE_KEYS.WAVE_NOVELTY, nextNovelty);
        localStorage.setItem(STORAGE_KEYS.WAVE_LANGUAGE, nextLang);
        clearPersistedWave();
      } catch {}

      if (wr.regenTimer) {
        window.clearTimeout(wr.regenTimer);
        wr.regenTimer = null;
      }
      return regenerateWave({ force: true, autoplay: opts.autoplay ?? false });
    },
    [
      regenerateWave,
      setWaveLanguageState,
      setWaveMoodState,
      setWaveNoveltyState,
      setWaveStyleClusterIdState,
      waveRefs,
    ],
  );

  useEffect(() => {
    const onOnline = () => {
      if (waveOffline) {
        void regenerateWave({ force: true, autoplay: false });
      }
    };
    const offReconnected = onAppEvent("vessel:server-reconnected", () => {
      setWaveOffline(false);
      void regenerateWave({ force: true, autoplay: false });
    });
    window.addEventListener("online", onOnline);
    if (!waveOffline) {
      return () => {
        window.removeEventListener("online", onOnline);
        offReconnected();
      };
    }
    const timer = window.setInterval(() => {
      if (!waveRefs.current.building && !state?.server_offline) {
        void regenerateWave({ force: true, autoplay: false });
      }
    }, 15000);
    return () => {
      window.removeEventListener("online", onOnline);
      offReconnected();
      window.clearInterval(timer);
    };
  }, [waveOffline, state?.server_offline, regenerateWave, setWaveOffline, waveRefs]);

  // Сигнатура подключённых провайдеров (чтобы дождаться авторизации / гостевого доступа при старте)
  const connectedProvidersSig = state?.providers
    ? state.providers
        .filter((p) => p.connected)
        .map((p) => p.kind)
        .sort()
        .join(",")
    : "";
  const lastConnectedSigRef = useRef<string>("");

  // 1. Автоматическая предгенерация Моей волны при запуске приложения (без автозапуска воспроизведения)
  const hasState = state !== null;
  useEffect(() => {
    const wr = waveRefs.current;
    if (!hasState || !connectedProvidersSig) return;
    if (!wr.initialized && !wr.building) {
      lastConnectedSigRef.current = connectedProvidersSig;
      const persisted = readPersistedWave(accountKey);
      if (persisted && persisted.tracks.length > 0) {
        wr.waveSessionId = persisted.sessionId;
        setWaveTracks(persisted.tracks);
        setWaveOffline(false);
        wr.initialized = true;
        return;
      }
      void regenerateWave({ force: false, autoplay: false });
      return;
    }
    // Если после старта подтянулся абсолютно новый набор провайдеров (например, при первом запуске)
    // и при этом в волне ещё нет треков — мягко подгружаем
    if (
      lastConnectedSigRef.current &&
      lastConnectedSigRef.current !== connectedProvidersSig &&
      !isWaveActive &&
      waveTracks.length === 0
    ) {
      lastConnectedSigRef.current = connectedProvidersSig;
      if (wr.regenTimer) window.clearTimeout(wr.regenTimer);
      wr.regenTimer = window.setTimeout(() => {
        void regenerateWave({ force: true, autoplay: false });
      }, 600);
    } else {
      lastConnectedSigRef.current = connectedProvidersSig;
    }
  }, [hasState, accountKey, connectedProvidersSig, isWaveActive, waveTracks.length, regenerateWave, setWaveOffline, setWaveTracks, waveRefs]);

  // 2. Перегенерация только по явному изменению платформ в Настройках → Общие → Платформа
  // (лайки и плейлисты НЕ пересобирают волну заново — они учитываются телеметрией в /wave/next)
  useEffect(() => {
    const onProvidersChanged = () => {
      const wr = waveRefs.current;
      clearPersistedWave();
      if (wr.regenTimer) window.clearTimeout(wr.regenTimer);
      wr.regenTimer = window.setTimeout(() => {
        void regenerateWave({ force: true, autoplay: false });
      }, 450);
    };
    const offProviders = onAppEvent("vessel:providers-changed", onProvidersChanged);
    const offWaveProviders = onAppEvent("vessel:wave-providers-changed", onProvidersChanged);
    return () => {
      offProviders();
      offWaveProviders();
    };
  }, [regenerateWave, waveRefs]);

  // 5. Автосброс флага isWaveActive, если пользователь переключился на трек вне Моей волны (O(1) Set)
  const waveTrackKeysSet = useMemo(() => {
    const s = new Set<string>();
    for (const t of waveTracks) s.add(trackKey(t));
    return s;
  }, [waveTracks]);

  useEffect(() => {
    if (!isWaveActive || !state?.now_playing || waveTrackKeysSet.size === 0) return;
    if (Date.now() - waveRefs.current.activatedAt < 2500) return;
    if (!waveTrackKeysSet.has(trackKey(state.now_playing))) {
      setIsWaveActiveState(false);
    }
  }, [isWaveActive, state?.now_playing, waveTrackKeysSet, setIsWaveActiveState, waveRefs]);

  const loadMoreWaveArc = useCallback(async () => {
    const wr = waveRefs.current;
    if (wr.building || !wr.waveSessionId) return;
    const startRequestId = wr.lifecycle.requestId;
    const startAccountKey = wr.accountKey;
    wr.building = true;
    try {
      const existingKeys = waveTracksRef.current.map(trackKey);
      const resp = await api.nextServerWave({
        sessionId: wr.waveSessionId,
        size: 16,
        excludeCanonicalKeys: existingKeys.slice(-80),
      });
      if (
        !isWaveRequestCurrent(wr.lifecycle, startRequestId) ||
        wr.accountKey !== startAccountKey
      ) {
        return;
      }
      wr.waveSessionId = resp.session_id;
      const existingSet = new Set(existingKeys);
      const fresh = dedupe(resp.tracks).filter((t) => !existingSet.has(trackKey(t)));
      if (fresh.length > 0) {
        const merged = dedupe([...waveTracksRef.current, ...fresh]);
        setWaveTracks(merged);
        writePersistedWave(wr.accountKey, resp.session_id, merged);
      }
    } catch {
      // ignore offline
    } finally {
      if (isWaveRequestCurrent(wr.lifecycle, startRequestId)) {
        wr.building = false;
      }
    }
  }, [setWaveTracks, waveRefs]);

  const stationReqIdRef = useRef(0);

  const startTrackStation = useCallback(
    async (seedTrack: TrackRef) => {
      const wr = waveRefs.current;
      const startAccountKey = wr.accountKey;
      const reqId = ++stationReqIdRef.current;
      try {
        showToast(
          lang === "ru" ? `Запуск станции: ${seedTrack.title}…` : `Starting station: ${seedTrack.title}…`,
        );
        const rawProviders = await api
          .getRecommendationProviders()
          .catch(() => api.getWaveProviders().catch(() => "all"));
        if (stationReqIdRef.current !== reqId || wr.accountKey !== startAccountKey) return;
        const filter = rawProviders && rawProviders.trim().length > 0 ? rawProviders : "all";
        const resp = await api.startTrackStation({
          seedTrack,
          size: 20,
          providers: filter,
        });
        if (stationReqIdRef.current !== reqId || wr.accountKey !== startAccountKey) return;
        wr.stationSessionId = resp.session_id;
        wr.stationSeedTrack = seedTrack;
        setIsWaveActiveState(false);
        const seedK = trackKey(seedTrack);
        const stationTracks = dedupe(resp.tracks).filter((t) => trackKey(t) !== seedK);
        const queue = [seedTrack, ...stationTracks];
        const playContext = "wave";
        await playTracks(queue, 0, true, { preserveStation: true, context: playContext });
        if (stationReqIdRef.current !== reqId || wr.accountKey !== startAccountKey) return;
        showToast(
          lang === "ru"
            ? `Станция по треку: ${seedTrack.title}`
            : `Station started: ${seedTrack.title}`,
        );
      } catch (e) {
        if (stationReqIdRef.current === reqId) {
          showToast(String(e), true);
        }
      }
    },
    [lang, playTracks, setIsWaveActiveState, showToast, waveRefs],
  );

  const excludeTrackFromTaste = useCallback(
    async (target: TrackRef) => {
      try {
        const res = await api.excludeTrackFromTaste(target);
        const targetKey = trackKey(target);
        const targetSem = semanticTrackKey(target);
        const wr = waveRefs.current;

        const nextTracks = waveTracksRef.current.filter(
          (t) => trackKey(t) !== targetKey && semanticTrackKey(t) !== targetSem,
        );
        setWaveTracks(nextTracks);
        if (wr.waveSessionId) {
          writePersistedWave(wr.accountKey, wr.waveSessionId, nextTracks);
        }

        try {
          localStorage.removeItem(WAVE_CACHE_STORAGE_KEY);
          localStorage.removeItem(STORAGE_KEYS.HOME_RECS);
          if (res.artist_auto_suppressed) {
            localStorage.removeItem(STORAGE_KEYS.HOME_EXPLORE);
          }
        } catch {}

        emitAppEvent("vessel:track-excluded", {
          key: targetKey,
          semanticKey: targetSem,
          artistNorm: res.artist_norm,
          artistAutoSuppressed: res.artist_auto_suppressed,
        });

        const cur = stateRef.current?.now_playing;
        if (cur && (trackKey(cur) === targetKey || semanticTrackKey(cur) === targetSem)) {
          void playNextTrack();
        }

        const curLang = langRef.current;
        const msg = res.artist_auto_suppressed
          ? curLang === "ru"
            ? `Трек и исполнитель исключены из вкуса`
            : `Track and artist excluded from taste`
          : curLang === "ru"
            ? `Исключено из вкуса: ${target.title}`
            : `Excluded from taste: ${target.title}`;

        showToast(msg, false, 5000, {
          label: curLang === "ru" ? "Отменить" : "Undo",
          onClick: () => {
            void api
              .unexcludeTrackFromTaste(target)
              .then(() => {
                emitAppEvent("vessel:taste-changed");
                showToast(curLang === "ru" ? "Трек возвращён во вкус" : "Restored to taste");
              })
              .catch(() => {});
          },
        });
      } catch (e) {
        showToast(String(e), true);
      }
    },
    [playNextTrack, setWaveTracks, showToast, waveRefs],
  );

  // Очистка таймера при размонтировании
  useEffect(() => {
    const wr = waveRefs.current;
    return () => {
      if (wr.regenTimer) {
        window.clearTimeout(wr.regenTimer);
      }
    };
  }, [waveRefs]);

  return {
    regenerateWave,
    setWaveMood,
    setWaveLanguage,
    applyWaveTuning,
    loadMoreWaveArc,
    startTrackStation,
    excludeTrackFromTaste,
  };
}
