import React, { useRef, useState, useEffect, useLayoutEffect } from "react";
import { createPortal } from "react-dom";
import {
  EQ_PRESETS,
  EQ_MAX_CUSTOM_PRESETS,
  EQ_PRESET_NAME_MAX,
  SPEED_PRESETS,
  clampPreampDb,
  clampSpeedRate,
  formatSpeedRate,
  findEqPreset,
  flatEqBands,
  isEqFlat,
  findEqCustomPreset,
  loadStoredEqualizer,
  saveStoredEqualizer,
  EQ_STORAGE_UPDATED_EVENT,
  type EqCategory,
  type EqCustomPreset,
  type EqualizerStoredState,
  type SpeedMode,
} from "./equalizerData";
import { EqualizerGraph } from "./EqualizerGraph";
import { EqualizerSpeedSection } from "./EqualizerSpeedSection";
import { EqualizerPresetsSection } from "./EqualizerPresetsSection";
import { EqualizerPreampBar, formatPreampDb } from "./EqualizerPreampBar";
import { ThemeSlot } from "../../themes/ThemeSlot";
import type { EqBand } from "./equalizerResponse";
import { syncEqualizer } from "./equalizerSync";
import * as api from "../../api/commands";

interface EqualizerPopoverProps {
  lang: string;
  onClose: () => void;
  anchorRef?: React.RefObject<HTMLElement | null>;
}

const POPOVER_WIDTH = 440;
const VIEWPORT_MARGIN = 16;

interface PopoverPos {
  top?: number;
  bottom?: number;
  right: number;
  placement: "top" | "bottom";
}

function computePopoverPos(anchorRef?: React.RefObject<HTMLElement | null>): PopoverPos {
  if (typeof window !== "undefined" && anchorRef?.current) {
    const rect = anchorRef.current.getBoundingClientRect();
    const width = Math.min(POPOVER_WIDTH, window.innerWidth - 2 * VIEWPORT_MARGIN);
    const right = Math.max(
      VIEWPORT_MARGIN,
      Math.min(window.innerWidth - width - VIEWPORT_MARGIN, window.innerWidth - rect.right - 12),
    );
    if (rect.top < window.innerHeight / 2) {
      const top = Math.max(16, rect.bottom + 12);
      return { top, right, placement: "top" };
    }
    const bottom = Math.max(80, window.innerHeight - rect.top + 12);
    return { bottom, right, placement: "bottom" };
  }
  return { bottom: 92, right: 32, placement: "bottom" };
}

export function EqualizerPopover({ lang, onClose, anchorRef }: EqualizerPopoverProps) {
  const [eqState, setEqState] = useState(() => loadStoredEqualizer());

  useEffect(() => {
    const sync = () => {
      const fresh = loadStoredEqualizer();
      stateRef.current = fresh;
      setEqState(fresh);
    };
    window.addEventListener(EQ_STORAGE_UPDATED_EVENT, sync);
    return () => window.removeEventListener(EQ_STORAGE_UPDATED_EVENT, sync);
  }, []);

  const [tab, setTab] = useState<EqCategory>(() => {
    const initial = loadStoredEqualizer();
    const custom = findEqCustomPreset(initial.customPresets, initial.bands);
    if (custom) return "custom";
    const preset = findEqPreset(initial.bands);
    return preset?.category ?? "enhance";
  });

  const [pos, setPos] = useState<PopoverPos>(() => computePopoverPos(anchorRef));

  useLayoutEffect(() => {
    const update = () => setPos(computePopoverPos(anchorRef));
    update();
    window.addEventListener("resize", update);
    return () => window.removeEventListener("resize", update);
  }, [anchorRef]);

  const cardRef = useRef<HTMLDivElement>(null);
  const [cardHeight, setCardHeight] = useState(0);
  useLayoutEffect(() => {
    const el = cardRef.current;
    if (!el) return;
    const update = () => setCardHeight(el.offsetHeight);
    update();
    const observer = new ResizeObserver(update);
    observer.observe(el);
    return () => observer.disconnect();
  }, []);
  const clampOffset = (offset: number) =>
    Math.max(VIEWPORT_MARGIN, Math.min(offset, window.innerHeight - cardHeight - VIEWPORT_MARGIN));

  const [sampleRate, setSampleRate] = useState(48000);

  const isEnabled = eqState.enabled;
  const bands = eqState.bands;
  const customPresets = eqState.customPresets;
  const preampDb = eqState.preampDb;
  const speedMode = eqState.speedMode;
  const playbackRate = eqState.playbackRate;

  const activePreset = findEqPreset(bands);
  const activeCustom = activePreset ? null : findEqCustomPreset(customPresets, bands);

  const stateRef = useRef(eqState);
  const syncTimerRef = useRef<number | null>(null);
  const pendingFlagsRef = useRef<{ eq: boolean; preamp: boolean; speed: boolean }>({
    eq: false,
    preamp: false,
    speed: false,
  });

  const flushPendingSync = () => {
    const flags = pendingFlagsRef.current;
    pendingFlagsRef.current = { eq: false, preamp: false, speed: false };
    const snapshot = stateRef.current;
    saveStoredEqualizer(snapshot);
    if (flags.eq) syncEqualizer(snapshot.enabled, snapshot.bands, setSampleRate);
    if (flags.preamp) void api.setAudioPreamp(snapshot.preampDb).catch(() => {});
    if (flags.speed) void api.setPlaybackSpeed(snapshot.playbackRate).catch(() => {});
  };

  useEffect(() => {
    return () => {
      if (syncTimerRef.current !== null) {
        window.clearTimeout(syncTimerRef.current);
        syncTimerRef.current = null;
        flushPendingSync();
      }
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const persistState = (
    patch: Partial<EqualizerStoredState>,
    syncFlags: { eq?: boolean; preamp?: boolean; speed?: boolean } = {},
    immediate = false,
  ) => {
    const updated: EqualizerStoredState = { ...stateRef.current, ...patch };
    stateRef.current = updated;
    setEqState(updated);
    if (syncFlags.eq) pendingFlagsRef.current.eq = true;
    if (syncFlags.preamp) pendingFlagsRef.current.preamp = true;
    if (syncFlags.speed) pendingFlagsRef.current.speed = true;
    if (immediate) {
      if (syncTimerRef.current !== null) {
        window.clearTimeout(syncTimerRef.current);
        syncTimerRef.current = null;
      }
      flushPendingSync();
      return;
    }
    if (syncTimerRef.current === null) {
      syncTimerRef.current = window.setTimeout(() => {
        syncTimerRef.current = null;
        flushPendingSync();
      }, 50);
    }
  };

  useEffect(() => {
    syncEqualizer(isEnabled, bands, setSampleRate);
    void api.setAudioPreamp(preampDb).catch(() => {});
    void api.setPlaybackSpeed(playbackRate).catch(() => {});
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        onClose();
      }
    };
    window.addEventListener("keydown", handleKeyDown, true);
    return () => window.removeEventListener("keydown", handleKeyDown, true);
  }, [onClose]);

  const toggleEnabled = () => persistState({ enabled: !isEnabled }, { eq: true }, true);

  const setBand = (index: number, band: EqBand) => {
    const nextBands = stateRef.current.bands.map((prev, i) => (i === index ? band : prev));
    persistState({ enabled: true, bands: nextBands }, { eq: true });
  };

  const applyBands = (nextBands: EqBand[]) =>
    persistState({ enabled: true, bands: nextBands }, { eq: true }, true);

  const resetBands = () => persistState({ bands: flatEqBands() }, { eq: true }, true);

  const selectSpeedMode = (mode: SpeedMode) => {
    if (mode === "custom") {
      persistState({ speedMode: "custom" }, { speed: false }, true);
      return;
    }
    persistState({ speedMode: mode, playbackRate: SPEED_PRESETS[mode] }, { speed: true }, true);
  };

  const setCustomSpeed = (rate: number) =>
    persistState({ speedMode: "custom", playbackRate: clampSpeedRate(rate) }, { speed: true });

  const setPreamp = (db: number) => persistState({ preampDb: clampPreampDb(db) }, { preamp: true });

  const handleSaveCustom = (name: string) => {
    const newCustom: EqCustomPreset = {
      id: `custom_${Date.now()}`,
      name: name.slice(0, EQ_PRESET_NAME_MAX),
      bands,
    };
    const nextCustomList = [newCustom, ...customPresets].slice(0, EQ_MAX_CUSTOM_PRESETS);
    persistState({ enabled: true, customPresets: nextCustomList }, { eq: true }, true);
  };

  const handleDeleteCustom = (id: string, e: React.MouseEvent) => {
    e.stopPropagation();
    persistState({ customPresets: customPresets.filter((p) => p.id !== id) }, { eq: false }, true);
  };

  if (typeof document === "undefined") return null;

  return createPortal(
    <>
      <div
        className="equalizer-popover-backdrop"
        onClick={(e) => {
          e.preventDefault();
          e.stopPropagation();
          onClose();
        }}
        onPointerDown={(e) => {
          e.preventDefault();
          e.stopPropagation();
          onClose();
        }}
        onMouseDown={(e) => {
          e.preventDefault();
          e.stopPropagation();
        }}
        onTouchStart={(e) => {
          e.preventDefault();
          e.stopPropagation();
          onClose();
        }}
      />
      <div
        ref={cardRef}
        className="equalizer-popover"
        data-placement={pos.placement}
        style={{
          ...(pos.top !== undefined
            ? { top: clampOffset(pos.top) }
            : { bottom: clampOffset(pos.bottom ?? VIEWPORT_MARGIN) }),
          right: pos.right,
          width: POPOVER_WIDTH,
          maxWidth: `calc(100vw - ${2 * VIEWPORT_MARGIN}px)`,
        }}
        onClick={(e) => e.stopPropagation()}
        onPointerDown={(e) => e.stopPropagation()}
        onMouseDown={(e) => e.stopPropagation()}
        onTouchStart={(e) => e.stopPropagation()}
      >
        <ThemeSlot
          name="equalizer.head"
          enabled={isEnabled}
          flat={isEqFlat(bands)}
          profile={activePreset?.name ?? activeCustom?.name ?? null}
          calibration={EQ_PRESETS.findIndex((p) => p.id === activePreset?.id) + 1}
        />

        <ThemeSlot
          name="equalizer.panel"
          lang={lang}
          enabled={isEnabled}
          onToggle={toggleEnabled}
          speed={playbackRate}
          speedText={formatSpeedRate(playbackRate)}
          onSpeed={setCustomSpeed}
          gainDb={preampDb}
          gainText={formatPreampDb(preampDb, lang)}
          onGain={setPreamp}
        />

        <EqualizerSpeedSection
          lang={lang}
          speedMode={speedMode}
          playbackRate={playbackRate}
          onSelectMode={selectSpeedMode}
          onSetCustomSpeed={setCustomSpeed}
          onClose={onClose}
        />

        <div className="eq-bar" style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
          <div>
            <div style={{ fontWeight: 700, fontSize: 13, color: "var(--text)" }}>
              {lang === "ru" ? "Эквалайзер" : "Equalizer"}
            </div>
            <div style={{ fontSize: 11, color: "var(--text3)", marginTop: 1 }}>
              {lang === "ru"
                ? "Shift — точнее, двойной клик — сброс"
                : "Shift for precision, double-click to reset"}
            </div>
          </div>

          <div style={{ display: "flex", alignItems: "center", gap: 10, flexShrink: 0 }}>
            <button
              type="button"
              disabled={isEqFlat(bands)}
              onClick={resetBands}
              style={{
                height: 24,
                padding: "0 10px",
                borderRadius: 6,
                border: "none",
                fontSize: 11,
                fontWeight: 600,
                background: "var(--elev)",
                color: "var(--text2)",
                cursor: isEqFlat(bands) ? "default" : "pointer",
                opacity: isEqFlat(bands) ? 0.5 : 1,
                transition: "opacity 0.15s ease",
              }}
            >
              {lang === "ru" ? "Сбросить" : "Reset"}
            </button>
            <label
              style={{
                position: "relative",
                display: "inline-block",
                width: 36,
                height: 20,
                cursor: "pointer",
              }}
            >
              <input
                type="checkbox"
                checked={isEnabled}
                onChange={toggleEnabled}
                style={{ opacity: 0, width: 0, height: 0 }}
              />
              <span
                style={{
                  position: "absolute",
                  inset: 0,
                  borderRadius: 9999,
                  background: isEnabled ? "var(--accent)" : "var(--elev)",
                  border: "1px solid var(--border)",
                  transition: "background 0.2s ease",
                }}
              >
                <span
                  style={{
                    position: "absolute",
                    top: 2,
                    left: isEnabled ? 18 : 2,
                    width: 14,
                    height: 14,
                    borderRadius: "50%",
                    background: isEnabled ? "var(--accent-contrast-text, var(--text))" : "var(--text)",
                    boxShadow: "0 1px 3px rgba(0,0,0,0.4)",
                    transition: "left 0.2s cubic-bezier(0.4, 0, 0.2, 1)",
                  }}
                />
              </span>
            </label>
          </div>
        </div>

        <EqualizerPresetsSection
          lang={lang}
          tab={tab}
          onTabChange={setTab}
          isEnabled={isEnabled}
          activePreset={activePreset}
          activeCustom={activeCustom}
          customPresets={customPresets}
          onApplyBands={applyBands}
          onSaveCustom={handleSaveCustom}
          onDeleteCustom={handleDeleteCustom}
        />

        <EqualizerGraph
          lang={lang}
          bands={bands}
          sampleRate={sampleRate}
          dimmed={!isEnabled}
          onChange={setBand}
        />

        <EqualizerPreampBar lang={lang} preampDb={preampDb} onChange={setPreamp} />
      </div>
    </>,
    document.body,
  );
}
