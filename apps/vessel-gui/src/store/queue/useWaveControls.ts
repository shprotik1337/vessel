import { useCallback, useEffect, useRef, type Dispatch, type MutableRefObject, type SetStateAction } from "react";
import type { FullState, TrackRef } from "../../api/types";
import type { Lang } from "../../i18n";
import { dedupe, trackKey } from "../../lib/utils";
import * as api from "../../api/commands";
import type { PlayTracksOptions, ToastAction } from "../storeTypes";
import { semanticTrackKey } from "../storeUtils";
import {
  beginWaveRequest,
  finishWaveRequest,
  isWaveRequestCurrent,
  type WaveLifecycleState,
} from "../../lib/waveLifecycle";
import {
  WAVE_CACHE_STORAGE_KEY,
  clearPersistedWave,
  readPersistedWave,
  writePersistedWave,
} from "./waveStorage";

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
  setWaveTracks: Dispatch<SetStateAction<TrackRef[]>>;
  isWaveActive: boolean;
  setIsWaveActive: (active: boolean) => void;
  setIsWaveActiveState: Dispatch<SetStateAction<boolean>>;
  waveOffline: boolean;
  setWaveOffline: Dispatch<SetStateAction<boolean>>;
  setWaveLoading: Dispatch<SetStateAction<boolean>>;
  setWaveMoodState: Dispatch<SetStateAction<string>>;
  setWaveLanguageState: Dispatch<SetStateAction<string>>;
  setWaveStyleClusterIdState: Dispatch<SetStateAction<string | null>>;
  setWaveNoveltyState: Dispatch<SetStateAction<"familiar" | "balance" | "fresh">>;
  accountKeyRef: MutableRefObject<string>;
  waveMoodRef: MutableRefObject<string>;
  waveLanguageRef: MutableRefObject<string>;
  waveStyleRef: MutableRefObject<string | null>;
  waveNoveltyRef: MutableRefObject<"familiar" | "balance" | "fresh">;
  waveSessionIdRef: MutableRefObject<string | null>;
  stationSessionIdRef: MutableRefObject<string | null>;
  waveActivatedAtRef: MutableRefObject<number>;
  waveInitializedRef: MutableRefObject<boolean>;
  waveBuildingRef: MutableRefObject<boolean>;
  waveDirtyRef: MutableRefObject<boolean>;
  waveRegenTimerRef: MutableRefObject<number | null>;
  waveLifecycleRef: MutableRefObject<WaveLifecycleState>;
}

export function useWaveControls({
  state,
  accountKey,
  lang,
  showToast,
  playTracks,
  playNextTrack,
  waveTracks,
  setWaveTracks,
  isWaveActive,
  setIsWaveActive,
  setIsWaveActiveState,
  waveOffline,
  setWaveOffline,
  setWaveLoading,
  setWaveMoodState,
  setWaveLanguageState,
  setWaveStyleClusterIdState,
  setWaveNoveltyState,
  accountKeyRef,
  waveMoodRef,
  waveLanguageRef,
  waveStyleRef,
  waveNoveltyRef,
  waveSessionIdRef,
  stationSessionIdRef,
  waveActivatedAtRef,
  waveInitializedRef,
  waveBuildingRef,
  waveDirtyRef,
  waveRegenTimerRef,
  waveLifecycleRef,
}: UseWaveControlsProps) {
  const regenerateWave = useCallback(
    async (opts?: { force?: boolean; autoplay?: boolean }): Promise<TrackRef[]> => {
      const force = opts?.force ?? false;
      const autoplay = opts?.autoplay ?? false;
      if (waveBuildingRef.current && !force) return [];

      const { next, reqId } = beginWaveRequest(waveLifecycleRef.current);
      waveLifecycleRef.current = next;
      waveBuildingRef.current = true;
      setWaveLoading(true);
      try {
        const rawProviders = await api
          .getRecommendationProviders()
          .catch(() => api.getWaveProviders().catch(() => "all"));
        const filter = rawProviders && rawProviders.trim().length > 0 ? rawProviders : "all";
        const resp = await api.startServerWave({
          mood: waveMoodRef.current,
          language: waveLanguageRef.current,
          styleClusterId: waveStyleRef.current,
          novelty: waveNoveltyRef.current,
          size: 20,
          providers: filter,
        });

        // Игнорируем устаревший ответ, если за это время стартовала более новая генерация или сменился аккаунт
        if (!isWaveRequestCurrent(waveLifecycleRef.current, reqId)) {
          return resp.tracks;
        }

        waveSessionIdRef.current = resp.session_id;
        setWaveOffline(false);
        const unique = dedupe(resp.tracks);
        setWaveTracks(unique);
        if (unique.length > 0) {
          writePersistedWave(accountKeyRef.current, resp.session_id, unique);
        }
        waveInitializedRef.current = true;
        waveDirtyRef.current = false;

        if (autoplay) {
          if (unique.length > 0) {
            setIsWaveActive(true);
            await playTracks(unique, 0, true, { preserveWave: true });
          } else {
            showToast(
              lang === "ru"
                ? "В выбранных сервисах нет треков для Моей волны"
                : "No tracks found for My Wave in selected services",
              true,
            );
          }
        }
        return unique;
      } catch (err) {
        if (isWaveRequestCurrent(waveLifecycleRef.current, reqId)) {
          setWaveOffline(true);
          if (!isWaveActive) {
            setWaveTracks([]);
          }
        }
        if (autoplay) {
          showToast(
            lang === "ru"
              ? "Нет подключения к серверу — Моя волна загрузится при появлении сети"
              : "Server unavailable — My Wave will load when online",
            true,
          );
        }
        return [];
      } finally {
        if (isWaveRequestCurrent(waveLifecycleRef.current, reqId)) {
          waveLifecycleRef.current = finishWaveRequest(waveLifecycleRef.current, reqId, {
            initialized: waveInitializedRef.current,
          });
          waveBuildingRef.current = waveLifecycleRef.current.building;
          setWaveLoading(waveLifecycleRef.current.loading);
        }
      }
    },
    [isWaveActive, lang, playTracks, setIsWaveActive, showToast],
  );

  const setWaveMood = useCallback(
    (mood: string) => {
      const normalized = mood.trim() || "ordinary";
      waveMoodRef.current = normalized;
      setWaveMoodState(normalized);
      try {
        localStorage.setItem("vessel_wave_mood", normalized);
      } catch {
        // ignore
      }
      if (waveRegenTimerRef.current) window.clearTimeout(waveRegenTimerRef.current);
      waveRegenTimerRef.current = window.setTimeout(() => {
        void regenerateWave({ force: true, autoplay: false });
      }, 150);
    },
    [regenerateWave],
  );

  const setWaveLanguage = useCallback(
    (language: string) => {
      const normalized = language.trim() || "any";
      waveLanguageRef.current = normalized;
      setWaveLanguageState(normalized);
      try {
        localStorage.setItem("vessel_wave_language", normalized);
      } catch {
        // ignore
      }
      if (waveRegenTimerRef.current) window.clearTimeout(waveRegenTimerRef.current);
      waveRegenTimerRef.current = window.setTimeout(() => {
        void regenerateWave({ force: true, autoplay: false });
      }, 150);
    },
    [regenerateWave],
  );

  const applyWaveTuning = useCallback(
    async (opts: {
      styleClusterId: string | null;
      novelty: "familiar" | "balance" | "fresh";
      language: string;
      autoplay?: boolean;
    }): Promise<TrackRef[]> => {
      const nextStyle =
        opts.styleClusterId && opts.styleClusterId !== "auto"
          ? opts.styleClusterId.trim()
          : null;
      const nextNovelty = opts.novelty;
      const nextLang = opts.language.trim() || "any";

      waveStyleRef.current = nextStyle;
      waveNoveltyRef.current = nextNovelty;
      waveLanguageRef.current = nextLang;

      setWaveStyleClusterIdState(nextStyle);
      setWaveNoveltyState(nextNovelty);
      setWaveLanguageState(nextLang);

      try {
        if (nextStyle) {
          localStorage.setItem("vessel_wave_style", nextStyle);
        } else {
          localStorage.removeItem("vessel_wave_style");
        }
        localStorage.setItem("vessel_wave_novelty", nextNovelty);
        localStorage.setItem("vessel_wave_language", nextLang);
        clearPersistedWave();
      } catch {}

      if (waveRegenTimerRef.current) {
        window.clearTimeout(waveRegenTimerRef.current);
        waveRegenTimerRef.current = null;
      }
      return regenerateWave({ force: true, autoplay: opts.autoplay ?? false });
    },
    [regenerateWave],
  );

  useEffect(() => {
    const onOnline = () => {
      if (waveOffline) {
        void regenerateWave({ force: true, autoplay: false });
      }
    };
    const onServerReconnected = () => {
      setWaveOffline(false);
      void regenerateWave({ force: true, autoplay: false });
    };
    window.addEventListener("online", onOnline);
    window.addEventListener("vessel:server-reconnected", onServerReconnected);
    if (!waveOffline) {
      return () => {
        window.removeEventListener("online", onOnline);
        window.removeEventListener("vessel:server-reconnected", onServerReconnected);
      };
    }
    const timer = window.setInterval(() => {
      if (!waveBuildingRef.current && !state?.server_offline) {
        void regenerateWave({ force: true, autoplay: false });
      }
    }, 15000);
    return () => {
      window.removeEventListener("online", onOnline);
      window.removeEventListener("vessel:server-reconnected", onServerReconnected);
      window.clearInterval(timer);
    };
  }, [waveOffline, state?.server_offline, regenerateWave]);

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
  useEffect(() => {
    if (!state || !connectedProvidersSig) return;
    if (!waveInitializedRef.current && !waveBuildingRef.current) {
      lastConnectedSigRef.current = connectedProvidersSig;
      const persisted = readPersistedWave(accountKey);
      if (persisted && persisted.tracks.length > 0) {
        waveSessionIdRef.current = persisted.sessionId;
        setWaveTracks(persisted.tracks);
        setWaveOffline(false);
        waveInitializedRef.current = true;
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
      if (waveRegenTimerRef.current) window.clearTimeout(waveRegenTimerRef.current);
      waveRegenTimerRef.current = window.setTimeout(() => {
        void regenerateWave({ force: true, autoplay: false });
      }, 600);
    } else {
      lastConnectedSigRef.current = connectedProvidersSig;
    }
  }, [state, accountKey, connectedProvidersSig, isWaveActive, waveTracks.length, regenerateWave]);

  // 2. Перегенерация только по явному изменению платформ в Настройках → Общие → Платформа
  // (лайки и плейлисты НЕ пересобирают волну заново — они учитываются телеметрией в /wave/next)
  useEffect(() => {
    const onProvidersChanged = () => {
      clearPersistedWave();
      if (waveRegenTimerRef.current) window.clearTimeout(waveRegenTimerRef.current);
      waveRegenTimerRef.current = window.setTimeout(() => {
        void regenerateWave({ force: true, autoplay: false });
      }, 450);
    };
    window.addEventListener("vessel:providers-changed", onProvidersChanged);
    window.addEventListener("vessel:wave-providers-changed", onProvidersChanged);
    return () => {
      window.removeEventListener("vessel:providers-changed", onProvidersChanged);
      window.removeEventListener("vessel:wave-providers-changed", onProvidersChanged);
    };
  }, [regenerateWave]);

  // 5. Автосброс флага isWaveActive, если пользователь переключился на трек вне Моей волны
  useEffect(() => {
    if (!isWaveActive || !state?.now_playing || waveTracks.length === 0) return;
    if (Date.now() - waveActivatedAtRef.current < 2500) return;
    const nowKey = trackKey(state.now_playing);
    const inWave = waveTracks.some((t) => trackKey(t) === nowKey);
    if (!inWave) {
      setIsWaveActiveState(false);
    }
  }, [isWaveActive, state?.now_playing, waveTracks]);

  const loadMoreWaveArc = useCallback(async () => {
    if (waveBuildingRef.current || !waveSessionIdRef.current) return;
    const startRequestId = waveLifecycleRef.current.requestId;
    const startAccountKey = accountKeyRef.current;
    waveBuildingRef.current = true;
    try {
      const existingKeys = waveTracks.map(trackKey);
      const resp = await api.nextServerWave({
        sessionId: waveSessionIdRef.current,
        size: 16,
        excludeCanonicalKeys: existingKeys.slice(-80),
      });
      if (
        !isWaveRequestCurrent(waveLifecycleRef.current, startRequestId) ||
        accountKeyRef.current !== startAccountKey
      ) {
        return;
      }
      waveSessionIdRef.current = resp.session_id;
      const existingSet = new Set(existingKeys);
      const fresh = dedupe(resp.tracks).filter((t) => !existingSet.has(trackKey(t)));
      if (fresh.length > 0) {
        setWaveTracks((prev) => {
          const merged = dedupe([...prev, ...fresh]);
          writePersistedWave(accountKeyRef.current, resp.session_id, merged);
          return merged;
        });
      }
    } catch {
      // ignore offline
    } finally {
      waveBuildingRef.current = false;
    }
  }, [waveTracks]);

  const startTrackStation = useCallback(
    async (seedTrack: TrackRef) => {
      try {
        showToast(
          lang === "ru" ? `Запуск станции: ${seedTrack.title}…` : `Starting station: ${seedTrack.title}…`,
        );
        const rawProviders = await api
          .getRecommendationProviders()
          .catch(() => api.getWaveProviders().catch(() => "all"));
        const filter = rawProviders && rawProviders.trim().length > 0 ? rawProviders : "all";
        const resp = await api.startTrackStation({
          seedTrack,
          size: 20,
          providers: filter,
        });
        stationSessionIdRef.current = resp.session_id;
        setIsWaveActiveState(false);
        const seedK = trackKey(seedTrack);
        const stationTracks = dedupe(resp.tracks).filter((t) => trackKey(t) !== seedK);
        const queue = [seedTrack, ...stationTracks];
        const playContext = "wave";
        await playTracks(queue, 0, true, { preserveStation: true, context: playContext });
        showToast(
          lang === "ru"
            ? `Станция по треку: ${seedTrack.title}`
            : `Station started: ${seedTrack.title}`,
        );
      } catch (e) {
        showToast(String(e), true);
      }
    },
    [lang, playTracks, showToast],
  );

  const excludeTrackFromTaste = useCallback(
    async (target: TrackRef) => {
      try {
        const res = await api.excludeTrackFromTaste(target);
        const targetKey = trackKey(target);
        const targetSem = semanticTrackKey(target);

        setWaveTracks((prev) => {
          const next = prev.filter(
            (t) => trackKey(t) !== targetKey && semanticTrackKey(t) !== targetSem,
          );
          if (waveSessionIdRef.current) {
            writePersistedWave(accountKeyRef.current, waveSessionIdRef.current, next);
          }
          return next;
        });

        try {
          localStorage.removeItem(WAVE_CACHE_STORAGE_KEY);
          localStorage.removeItem("vessel_home_recs_v1");
          if (res.artist_auto_suppressed) {
            localStorage.removeItem("vessel_home_explore_v1");
          }
        } catch {}

        window.dispatchEvent(
          new CustomEvent("vessel:track-excluded", {
            detail: {
              key: targetKey,
              semanticKey: targetSem,
              artistNorm: res.artist_norm,
              artistAutoSuppressed: res.artist_auto_suppressed,
            },
          }),
        );

        const cur = state?.now_playing;
        if (cur && (trackKey(cur) === targetKey || semanticTrackKey(cur) === targetSem)) {
          void playNextTrack();
        }

        const msg = res.artist_auto_suppressed
          ? lang === "ru"
            ? `Трек и исполнитель исключены из вкуса`
            : `Track and artist excluded from taste`
          : lang === "ru"
            ? `Исключено из вкуса: ${target.title}`
            : `Excluded from taste: ${target.title}`;

        showToast(msg, false, 5000, {
          label: lang === "ru" ? "Отменить" : "Undo",
          onClick: () => {
            void api
              .unexcludeTrackFromTaste(target)
              .then(() => {
                window.dispatchEvent(new CustomEvent("vessel:taste-changed"));
                showToast(lang === "ru" ? "Трек возвращён во вкус" : "Restored to taste");
              })
              .catch(() => {});
          },
        });
      } catch (e) {
        showToast(String(e), true);
      }
    },
    [lang, playNextTrack, showToast, state?.now_playing],
  );

  // Очистка таймера при размонтировании
  useEffect(() => {
    return () => {
      if (waveRegenTimerRef.current) {
        window.clearTimeout(waveRegenTimerRef.current);
      }
    };
  }, []);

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
