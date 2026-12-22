import { useEffect, useRef, useState, useCallback, useMemo } from "react";
import { usePlaybackState, useSession, useWave } from "../store";
import { MorphPlayIcon } from "./MorphPlayIcon";
import { WaveTuneButton } from "./WaveTunePopover";
import { MiniContextMenu, type MiniContextMenuState } from "./MiniContextMenu";
import { ThemeSlot } from "../themes/ThemeSlot";
import { useCustomization } from "../customization/CustomizationContext";
import { isLightColor } from "../customization/colorUtils";
import { artistLabel, trackKey } from "../lib/utils";
import type { TrackRef } from "../api/types";
import * as api from "../api/commands";
import { FALLBACK_PALETTES, type RGB } from "./wave/waveColors";
import { useWavePalette } from "./wave/useWavePalette";
import { useWaveCanvas } from "./wave/useWaveCanvas";
import { WaveArcCovers } from "./wave/WaveArcCovers";

export interface WaveAmbientInfo {
  artworkUrl: string | null;
  palette: [string, string];
}

export function WaveSection({
  onAmbientChange,
}: {
  onAmbientChange?: (info: WaveAmbientInfo) => void;
} = {}) {
  const { player, nowPlaying, playTracks } = usePlaybackState();
  const { lang } = useSession();
  const {
    waveTracks,
    isWaveActive,
    setIsWaveActive,
    waveLoading,
    waveOffline,
    regenerateWave,
    loadMoreWaveArc,
  } = useWave();
  const { config } = useCustomization();
  const isLightTheme = isLightColor(config.theme?.appBgColor || "#000000");
  const isLightThemeRef = useRef(isLightTheme);
  isLightThemeRef.current = isLightTheme;

  const [currentIndex, setCurrentIndex] = useState(0);
  const [switchingKey, setSwitchingKey] = useState<string | null>(null);
  const [stageWidth, setStageWidth] = useState(780);
  const [coverMenu, setCoverMenu] = useState<MiniContextMenuState | null>(null);
  const [isDraggingArc, setIsDraggingArc] = useState(false);

  const widgetRef = useRef<HTMLDivElement | null>(null);
  const arcStageRef = useRef<HTMLDivElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const switchTimerRef = useRef<number | null>(null);
  const wheelLockRef = useRef<boolean>(false);
  const dragStateRef = useRef<{
    active: boolean;
    pointerId: number;
    captured: boolean;
    startX: number;
    lastStepX: number;
    dragged: boolean;
  }>({ active: false, pointerId: -1, captured: false, startX: 0, lastStepX: 0, dragged: false });
  const suppressClickRef = useRef<boolean>(false);
  const currentIndexRef = useRef<number>(0);
  const pendingTargetKeyRef = useRef<string | null>(null);
  const pendingTimerRef = useRef<number | null>(null);

  useEffect(() => {
    const stage = arcStageRef.current;
    if (!stage) return;
    const updateWidth = () => {
      const w = stage.clientWidth;
      if (w > 0) setStageWidth(w);
    };
    updateWidth();
    const ro = new ResizeObserver(updateWidth);
    ro.observe(stage);
    return () => ro.disconnect();
  }, []);

  // Рефы состояния для 60fps цикла шёлковой волны без перезапуска useEffect
  const isPlayingRef = useRef<boolean>(false);
  const targetColor1Ref = useRef<RGB>([...FALLBACK_PALETTES[0][0]]);
  const targetColor2Ref = useRef<RGB>([...FALLBACK_PALETTES[0][1]]);

  const nowKey = nowPlaying ? trackKey(nowPlaying) : null;
  const nowIndexInWave = useMemo(() => {
    if (!nowKey || waveTracks.length === 0) return -1;
    return waveTracks.findIndex((t) => trackKey(t) === nowKey);
  }, [nowKey, waveTracks]);

  const isWaveTrackCurrent = isWaveActive && nowIndexInWave >= 0;
  const isPlayerPlaying = player?.status === "playing";
  const isPlayerBuffering = player?.status === "buffering";
  const isWavePlaying = isWaveTrackCurrent && (isPlayerPlaying || isPlayerBuffering);

  useEffect(() => {
    isPlayingRef.current = isWavePlaying;
  }, [isWavePlaying]);

  // Синхронизируем индекс дуги, если трек переключили в Очереди / мини-плеере / автопереходом
  useEffect(() => {
    if (dragStateRef.current.active) return;
    if (pendingTargetKeyRef.current) {
      if (nowKey === pendingTargetKeyRef.current) {
        pendingTargetKeyRef.current = null;
        if (pendingTimerRef.current) {
          window.clearTimeout(pendingTimerRef.current);
          pendingTimerRef.current = null;
        }
      } else {
        return;
      }
    }
    if (isWaveActive && nowIndexInWave >= 0) {
      currentIndexRef.current = nowIndexInWave;
      setCurrentIndex(nowIndexInWave);
    }
  }, [isWaveActive, nowIndexInWave, nowKey]);

  // Защита индекса при перегенерации списка треков
  useEffect(() => {
    if (waveTracks.length === 0) {
      currentIndexRef.current = 0;
      setCurrentIndex(0);
    } else if (currentIndex >= waveTracks.length) {
      currentIndexRef.current = 0;
      setCurrentIndex(0);
    }
  }, [waveTracks.length, currentIndex]);

  const safeIndex = waveTracks.length > 0 ? Math.min(currentIndex, waveTracks.length - 1) : 0;
  currentIndexRef.current = safeIndex;
  const activeTrack: TrackRef | null = waveTracks[safeIndex] ?? null;
  const activeTrackKey = activeTrack ? trackKey(activeTrack) : null;

  useWavePalette({
    activeTrack,
    activeTrackKey,
    waveTracks,
    safeIndex,
    isLightTheme,
    isLightThemeRef,
    targetColor1Ref,
    targetColor2Ref,
    onAmbientChange,
  });

  useWaveCanvas({
    canvasRef,
    widgetRef,
    isPlayingRef,
    isLightThemeRef,
    targetColor1Ref,
    targetColor2Ref,
  });

  // Очистка таймера спиннера переключения
  useEffect(() => {
    return () => {
      if (switchTimerRef.current) window.clearTimeout(switchTimerRef.current);
      if (pendingTimerRef.current) window.clearTimeout(pendingTimerRef.current);
    };
  }, []);

  const triggerSwitchSpinner = useCallback((key: string) => {
    setSwitchingKey(key);
    if (switchTimerRef.current) window.clearTimeout(switchTimerRef.current);
    switchTimerRef.current = window.setTimeout(() => {
      setSwitchingKey(null);
    }, 480);
  }, []);

  const markPendingTarget = useCallback((key: string) => {
    pendingTargetKeyRef.current = key;
    if (pendingTimerRef.current) window.clearTimeout(pendingTimerRef.current);
    pendingTimerRef.current = window.setTimeout(() => {
      pendingTargetKeyRef.current = null;
      pendingTimerRef.current = null;
    }, 4000);
  }, []);

  // Выбор и запуск трека из дуги
  const selectTrack = useCallback(
    (index: number) => {
      if (waveTracks.length === 0) return;
      const normalized = ((index % waveTracks.length) + waveTracks.length) % waveTracks.length;
      const chosen = waveTracks[normalized];
      if (!chosen) return;
      const chosenKey = trackKey(chosen);

      // Повторный клик по уже играющей обложке — пауза / продолжить
      if (normalized === nowIndexInWave && isWaveTrackCurrent) {
        void api.togglePlayback();
        return;
      }

      currentIndexRef.current = normalized;
      setCurrentIndex(normalized);
      markPendingTarget(chosenKey);
      triggerSwitchSpinner(chosenKey);
      setIsWaveActive(true);
      void playTracks(waveTracks, normalized, false, { preserveWave: true });
    },
    [
      waveTracks,
      nowIndexInWave,
      isWaveTrackCurrent,
      markPendingTarget,
      triggerSwitchSpinner,
      setIsWaveActive,
      playTracks,
    ],
  );

  // Центральная кнопка Play / Pause
  const handlePlayButtonClick = useCallback(() => {
    if (waveTracks.length === 0) {
      void regenerateWave({ force: true, autoplay: true });
      return;
    }
    if (isWaveTrackCurrent && safeIndex === nowIndexInWave) {
      void api.togglePlayback();
      return;
    }
    const chosen = waveTracks[safeIndex];
    if (chosen) {
      const chosenKey = trackKey(chosen);
      markPendingTarget(chosenKey);
      triggerSwitchSpinner(chosenKey);
    }
    setIsWaveActive(true);
    void playTracks(waveTracks, safeIndex, false, { preserveWave: true });
  }, [
    waveTracks,
    safeIndex,
    nowIndexInWave,
    isWaveTrackCurrent,
    regenerateWave,
    markPendingTarget,
    triggerSwitchSpinner,
    setIsWaveActive,
    playTracks,
  ]);

  // Листание ленты без запуска промежуточных треков при зажатии (pointer drag)
  const stepCarousel = useCallback(
    (deltaSteps: number) => {
      if (waveTracks.length < 2 || deltaSteps === 0) return;
      const next =
        ((currentIndexRef.current + deltaSteps) % waveTracks.length + waveTracks.length) %
        waveTracks.length;
      currentIndexRef.current = next;
      setCurrentIndex(next);
      if (next >= waveTracks.length - 4) {
        void loadMoreWaveArc();
      }
    },
    [waveTracks.length, loadMoreWaveArc],
  );

  const handleArcPointerDown = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      if (e.button !== 0 || waveTracks.length < 2) return;
      suppressClickRef.current = false;
      dragStateRef.current = {
        active: true,
        pointerId: e.pointerId,
        captured: false,
        startX: e.clientX,
        lastStepX: e.clientX,
        dragged: false,
      };
    },
    [waveTracks.length],
  );

  const handleArcPointerMove = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      const ds = dragStateRef.current;
      if (!ds.active || ds.pointerId !== e.pointerId) return;
      const totalDx = e.clientX - ds.startX;
      if (!ds.dragged && Math.abs(totalDx) >= 8) {
        ds.dragged = true;
        suppressClickRef.current = true;
        setIsDraggingArc(true);
        if (!ds.captured) {
          ds.captured = true;
          try {
            e.currentTarget.setPointerCapture(e.pointerId);
          } catch {}
        }
      }
      if (ds.dragged) {
        const stepThreshold = 60;
        const dx = e.clientX - ds.lastStepX;
        if (Math.abs(dx) >= stepThreshold) {
          const steps = Math.trunc(dx / stepThreshold);
          ds.lastStepX += steps * stepThreshold;
          // Свайп влево (dx < 0) двигает ленту вперёд (+1)
          stepCarousel(-steps);
        }
      }
    },
    [stepCarousel],
  );

  const handleArcPointerUp = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      const ds = dragStateRef.current;
      if (!ds.active || ds.pointerId !== e.pointerId) return;
      const wasDragged = ds.dragged;
      const wasCaptured = ds.captured;
      ds.active = false;
      ds.dragged = false;
      ds.captured = false;
      setIsDraggingArc(false);
      if (wasCaptured) {
        try {
          e.currentTarget.releasePointerCapture(e.pointerId);
        } catch {}
      }
      if (wasDragged) {
        const targetIdx = currentIndexRef.current;
        if (
          waveTracks.length > 0 &&
          (!isWaveTrackCurrent || targetIdx !== nowIndexInWave)
        ) {
          const chosen = waveTracks[targetIdx];
          if (chosen) {
            const chosenKey = trackKey(chosen);
            markPendingTarget(chosenKey);
            triggerSwitchSpinner(chosenKey);
          }
          setIsWaveActive(true);
          void playTracks(waveTracks, targetIdx, false, { preserveWave: true });
        }
        window.setTimeout(() => {
          suppressClickRef.current = false;
        }, 60);
      }
    },
    [
      waveTracks,
      isWaveTrackCurrent,
      nowIndexInWave,
      markPendingTarget,
      triggerSwitchSpinner,
      setIsWaveActive,
      playTracks,
    ],
  );

  // Горизонтальное пролистывание дуги (Shift+wheel или горизонтальный трекпад/колесо),
  // не перехватывая вертикальный скролл Главной страницы
  const handleWheel = useCallback(
    (e: React.WheelEvent<HTMLDivElement>) => {
      if (waveTracks.length < 2) return;
      const isHorizontal = Math.abs(e.deltaX) > Math.abs(e.deltaY) || e.shiftKey;
      if (!isHorizontal) return;
      e.preventDefault();
      if (wheelLockRef.current) return;
      wheelLockRef.current = true;
      const delta = Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY;
      if (delta > 0) selectTrack(safeIndex + 1);
      else selectTrack(safeIndex - 1);
      window.setTimeout(() => {
        wheelLockRef.current = false;
      }, 280);
    },
    [waveTracks.length, safeIndex, selectTrack],
  );

  // Видимое окно из 7 обложек вокруг активного индекса (-3..+3)
  const visibleCovers = useMemo(() => {
    const total = waveTracks.length;
    if (total === 0) return [];
    const half = Math.floor(total / 2);
    const items: { track: TrackRef; index: number; offset: number; key: string }[] = [];

    for (let i = 0; i < total; i++) {
      let offset = i - safeIndex;
      if (offset > half) offset -= total;
      if (offset < -half) offset += total;
      if (Math.abs(offset) <= 3) {
        items.push({
          track: waveTracks[i],
          index: i,
          offset,
          key: trackKey(waveTracks[i]),
        });
      }
    }
    return items;
  }, [waveTracks, safeIndex]);

  const isActiveBuffering =
    (waveLoading && waveTracks.length === 0) ||
    (activeTrackKey !== null && switchingKey === activeTrackKey) ||
    (isWaveTrackCurrent && isPlayerBuffering);

  const subtitleText = useMemo(() => {
    if (waveLoading && waveTracks.length === 0) {
      return lang === "ru" ? "Настраиваем под вас…" : "Tuning for you…";
    }
    if (waveOffline && waveTracks.length === 0) {
      return lang === "ru"
        ? "Нет сети — волна загрузится при подключении"
        : "Offline — wave will load when connected";
    }
    if (isWavePlaying && activeTrack) {
      const artists = artistLabel(activeTrack.artists);
      return artists ? `${artists} — ${activeTrack.title}` : activeTrack.title;
    }
    return lang === "ru"
      ? "Бесконечный поток любимых треков и открытий"
      : "Endless stream of favorite tracks and discoveries";
  }, [waveLoading, waveOffline, waveTracks.length, isWavePlaying, activeTrack, lang]);

  const waveTitle = lang === "ru" ? "Моя волна" : "My Wave";
  const stepX = Math.min(134, Math.max(58, stageWidth * 0.148));
  const compactArc = stageWidth < 540;

  return (
    <div
      className="wave-stream-widget"
      ref={widgetRef}
      onWheel={handleWheel}
    >
      <canvas ref={canvasRef} className="wave-stream-canvas" />
      <div className="wave-stream-vignette" />

      <div className="wave-stream-inner">
        {/* Левая панель запуска (компоновка Дуга) */}
        <div className="wave-stream-launch">
          <h1 className="wave-launch-title">
            <ThemeSlot name="title" text={waveTitle} fallback={waveTitle} />
          </h1>
          <p className="wave-launch-desc" title={subtitleText}>
            {subtitleText}
          </p>
          <div className="wave-btn-row">
            <button
              type="button"
              className={`wave-listen-pill${isActiveBuffering ? " loading" : ""}`}
              onClick={handlePlayButtonClick}
              aria-label={
                isWavePlaying
                  ? lang === "ru"
                    ? "Пауза Моей волны"
                    : "Pause My Wave"
                  : lang === "ru"
                    ? "Слушать Мою волну"
                    : "Listen to My Wave"
              }
            >
              <span className="wave-listen-icon-slot">
                <span className="wave-btn-spinner" />
                <MorphPlayIcon playing={isWavePlaying} size={18} />
              </span>
              <span className="wave-listen-label">
                {isWavePlaying
                  ? lang === "ru"
                    ? "Пауза"
                    : "Pause"
                  : lang === "ru"
                    ? "Слушать"
                    : "Listen"}
              </span>
            </button>
            <WaveTuneButton />
          </div>
        </div>

        {/* Правая зона: симметричная дуга из 7 кликабельных обложек с drag-скроллом */}
        <WaveArcCovers
          arcStageRef={arcStageRef}
          isDraggingArc={isDraggingArc}
          visibleCovers={visibleCovers}
          stepX={stepX}
          compactArc={compactArc}
          isLightTheme={isLightTheme}
          isActiveBuffering={isActiveBuffering}
          waveLoading={waveLoading}
          suppressClickRef={suppressClickRef}
          onPointerDown={handleArcPointerDown}
          onPointerMove={handleArcPointerMove}
          onPointerUp={handleArcPointerUp}
          onSelectTrack={selectTrack}
          onOpenCoverMenu={setCoverMenu}
        />
      </div>
      <MiniContextMenu
        menu={coverMenu}
        onClose={() => setCoverMenu(null)}
        lang={lang}
      />
    </div>
  );
}
