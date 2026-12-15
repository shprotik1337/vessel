import React, { useRef, useState, useEffect, useLayoutEffect } from "react";
import { createPortal } from "react-dom";
import {
  EQ_PRESETS,
  EQ_MAX_CUSTOM_PRESETS,
  EQ_PRESET_NAME_MAX,
  PREAMP_MIN_DB,
  PREAMP_MAX_DB,
  PREAMP_STEP_DB,
  SPEED_MIN,
  SPEED_MAX,
  SPEED_STEP,
  SPEED_PRESETS,
  clampPreampDb,
  clampSpeedRate,
  formatSpeedRate,
  findEqPreset,
  flatEqBands,
  isEqFlat,
  presetBands,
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

function formatPreampDb(db: number, lang: string): string {
  const value = Number.isInteger(db) ? db : db.toFixed(1);
  return `${db > 0 ? "+" : ""}${value} ${lang === "ru" ? "дБ" : "dB"}`;
}

export function EqualizerPopover({ lang, onClose, anchorRef }: EqualizerPopoverProps) {
  const [eqState, setEqState] = useState(() => loadStoredEqualizer());

  useEffect(() => {
    const sync = () => setEqState(loadStoredEqualizer());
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

  const [isNaming, setIsNaming] = useState(false);
  const [draftName, setDraftName] = useState("");
  const [pos, setPos] = useState<PopoverPos>(() => computePopoverPos(anchorRef));

  useLayoutEffect(() => {
    const update = () => setPos(computePopoverPos(anchorRef));
    update();
    window.addEventListener("resize", update);
    return () => window.removeEventListener("resize", update);
  }, [anchorRef]);

  // Высота зависит от вкладки; не даём окну уйти за край, если якорь стоит в середине экрана.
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

  const preampTrackRef = useRef<HTMLDivElement>(null);
  const speedTrackRef = useRef<HTMLDivElement>(null);

  const activePreset = findEqPreset(bands);
  const activeCustom = activePreset ? null : findEqCustomPreset(customPresets, bands);

  const stateRef = useRef(eqState);

  // Sync full state to Rust DSP & LocalStorage
  const persistState = (
    patch: Partial<EqualizerStoredState>,
    syncFlags: { eq?: boolean; preamp?: boolean; speed?: boolean } = {},
  ) => {
    const updated: EqualizerStoredState = { ...stateRef.current, ...patch };
    stateRef.current = updated;
    setEqState(updated);
    saveStoredEqualizer(updated);
    if (syncFlags.eq) {
      syncEqualizer(updated.enabled, updated.bands, setSampleRate);
    }
    if (syncFlags.preamp) {
      void api.setAudioPreamp(updated.preampDb).catch(() => {});
    }
    if (syncFlags.speed) {
      void api.setPlaybackSpeed(updated.playbackRate).catch(() => {});
    }
  };

  // Sync EQ, preamp & speed on initial mount
  useEffect(() => {
    syncEqualizer(isEnabled, bands, setSampleRate);
    void api.setAudioPreamp(preampDb).catch(() => {});
    void api.setPlaybackSpeed(playbackRate).catch(() => {});
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [onClose]);

  const toggleEnabled = () => {
    persistState({ enabled: !isEnabled }, { eq: true });
  };

  const setBand = (index: number, band: EqBand) => {
    const nextBands = stateRef.current.bands.map((prev, i) => (i === index ? band : prev));
    // Touching any band automatically activates EQ
    persistState({ enabled: true, bands: nextBands }, { eq: true });
  };

  const applyBands = (nextBands: EqBand[]) => {
    persistState({ enabled: true, bands: nextBands }, { eq: true });
  };

  const resetBands = () => {
    persistState({ bands: flatEqBands() }, { eq: true });
  };

  const selectSpeedMode = (mode: SpeedMode) => {
    if (mode === "custom") {
      persistState({ speedMode: "custom" }, { speed: false });
      return;
    }
    const nextRate = SPEED_PRESETS[mode];
    persistState({ speedMode: mode, playbackRate: nextRate }, { speed: true });
  };

  const setCustomSpeed = (rate: number) => {
    const clamped = clampSpeedRate(rate);
    persistState({ speedMode: "custom", playbackRate: clamped }, { speed: true });
  };

  const setPreamp = (db: number) => {
    const clamped = clampPreampDb(db);
    persistState({ preampDb: clamped }, { preamp: true });
  };

  const setPreampFromPointer = (clientX: number) => {
    const rect = preampTrackRef.current?.getBoundingClientRect();
    if (!rect || rect.width <= 0) return;
    const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
    setPreamp(PREAMP_MIN_DB + ratio * (PREAMP_MAX_DB - PREAMP_MIN_DB));
  };

  const setSpeedFromPointer = (clientX: number) => {
    const rect = speedTrackRef.current?.getBoundingClientRect();
    if (!rect || rect.width <= 0) return;
    const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
    setCustomSpeed(SPEED_MIN + ratio * (SPEED_MAX - SPEED_MIN));
  };

  const handleSaveCustom = (e: React.FormEvent) => {
    e.preventDefault();
    const name = draftName.trim();
    if (!name) return;

    const id = `custom_${Date.now()}`;
    const newCustom: EqCustomPreset = {
      id,
      name: name.slice(0, EQ_PRESET_NAME_MAX),
      bands,
    };

    const nextCustomList = [newCustom, ...customPresets].slice(0, EQ_MAX_CUSTOM_PRESETS);
    persistState({ enabled: true, customPresets: nextCustomList }, { eq: true });
    setDraftName("");
    setIsNaming(false);
  };

  const handleDeleteCustom = (id: string, e: React.MouseEvent) => {
    e.stopPropagation();
    const nextCustomList = customPresets.filter((p) => p.id !== id);
    persistState({ customPresets: nextCustomList }, { eq: false });
  };

  const canSaveMore = customPresets.length < EQ_MAX_CUSTOM_PRESETS;

  if (typeof document === "undefined") return null;

  return createPortal(
    <>
      <div
        className="equalizer-popover-backdrop"
        style={{
          position: "fixed",
          inset: 0,
          zIndex: 9998,
          background: "transparent",
        }}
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
          position: "fixed",
          ...(pos.top !== undefined
            ? { top: clampOffset(pos.top) }
            : { bottom: clampOffset(pos.bottom ?? VIEWPORT_MARGIN) }),
          right: pos.right,
          zIndex: 9999,
          width: POPOVER_WIDTH,
          maxWidth: `calc(100vw - ${2 * VIEWPORT_MARGIN}px)`,
          maxHeight: "calc(100vh - 32px)",
          overflowY: "auto",
          background: "var(--card-bg)",
          border: "1px solid var(--border)",
          borderRadius: "var(--radius-panel, 14px)",
          padding: 14,
          display: "flex",
          flexDirection: "column",
          gap: 12,
          boxShadow: "0 16px 48px rgba(0, 0, 0, 0.75)",
          backdropFilter: "blur(24px)",
          WebkitBackdropFilter: "blur(24px)",
          userSelect: "none",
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

      {/* Speed Section */}
      <div className="eq-speed" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
          <span style={{ fontWeight: 700, fontSize: 13, color: "var(--text)" }}>
            {lang === "ru" ? "Скорость" : "Speed"}
          </span>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <span
              style={{
                fontSize: 11,
                fontWeight: 600,
                fontVariantNumeric: "tabular-nums",
                color: Math.abs(playbackRate - 1.0) > 0.01 ? "var(--accent)" : "var(--text3)",
              }}
            >
              {formatSpeedRate(playbackRate)}
            </span>
            <button
              onClick={onClose}
              style={{
                background: "transparent",
                border: "none",
                color: "var(--text3)",
                cursor: "pointer",
                padding: 4,
                display: "flex",
                alignItems: "center",
                justifyContent: "center",
                borderRadius: "50%",
              }}
              title={lang === "ru" ? "Закрыть" : "Close"}
            >
              <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
                <line x1="18" y1="6" x2="6" y2="18" />
                <line x1="6" y1="6" x2="18" y2="18" />
              </svg>
            </button>
          </div>
        </div>

        <div
          style={{
            display: "grid",
            gridTemplateColumns: "repeat(4, 1fr)",
            gap: 6,
          }}
        >
          {(
            [
              {
                id: "slowed" as const,
                label: "Slowed",
                icon: (
                  <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
                    <path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z" />
                  </svg>
                ),
              },
              { id: "default" as const, label: "Default", icon: null },
              {
                id: "speed" as const,
                label: "Speed",
                icon: (
                  <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
                    <polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2" />
                  </svg>
                ),
              },
              {
                id: "custom" as const,
                label: lang === "ru" ? "Своя" : "Custom",
                icon: (
                  <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
                    <line x1="4" y1="21" x2="4" y2="14" />
                    <line x1="4" y1="10" x2="4" y2="3" />
                    <line x1="12" y1="21" x2="12" y2="12" />
                    <line x1="12" y1="8" x2="12" y2="3" />
                    <line x1="20" y1="21" x2="20" y2="16" />
                    <line x1="20" y1="12" x2="20" y2="3" />
                    <line x1="1" y1="14" x2="7" y2="14" />
                    <line x1="9" y1="8" x2="15" y2="8" />
                    <line x1="17" y1="16" x2="23" y2="16" />
                  </svg>
                ),
              },
            ]
          ).map((chip) => {
            const active = speedMode === chip.id;
            return (
              <button
                key={chip.id}
                type="button"
                onClick={() => selectSpeedMode(chip.id)}
                className={`eq-chip${active ? " is-active" : ""}`}
                style={{
                  height: 30,
                  padding: "0 8px",
                  borderRadius: 9999,
                  border: "none",
                  fontSize: 11,
                  fontWeight: 600,
                  cursor: "pointer",
                  display: "inline-flex",
                  alignItems: "center",
                  justifyContent: "center",
                  gap: 4,
                  background: active ? "var(--accent)" : "var(--elev)",
                  color: active ? "var(--accent-contrast-text, #ffffff)" : "var(--text2)",
                  transition: "all 0.15s ease",
                  whiteSpace: "nowrap",
                }}
              >
                {chip.icon}
                <span>{chip.label}</span>
              </button>
            );
          })}
        </div>

        {speedMode === "custom" && (
          <div
            ref={speedTrackRef}
            className="eq-track"
            role="slider"
            tabIndex={0}
            aria-label={lang === "ru" ? "Своя скорость" : "Custom speed"}
            aria-valuemin={SPEED_MIN}
            aria-valuemax={SPEED_MAX}
            aria-valuenow={playbackRate}
            onPointerDown={(e) => {
              e.stopPropagation();
              e.currentTarget.setPointerCapture(e.pointerId);
              setSpeedFromPointer(e.clientX);
            }}
            onPointerMove={(e) => {
              if (e.currentTarget.hasPointerCapture(e.pointerId)) {
                setSpeedFromPointer(e.clientX);
              }
            }}
            onDoubleClick={() => setCustomSpeed(1.0)}
            onWheel={(e) => {
              e.stopPropagation();
              e.preventDefault();
              setCustomSpeed(playbackRate + (e.deltaY < 0 ? SPEED_STEP : -SPEED_STEP));
            }}
            onKeyDown={(e) => {
              const delta =
                e.key === "ArrowRight" || e.key === "ArrowUp"
                  ? SPEED_STEP
                  : e.key === "ArrowLeft" || e.key === "ArrowDown"
                  ? -SPEED_STEP
                  : 0;
              if (delta !== 0) {
                e.preventDefault();
                setCustomSpeed(playbackRate + delta);
              }
            }}
            style={{
              position: "relative",
              height: 28,
              borderRadius: 9999,
              background: "var(--elev)",
              border: "none",
              overflow: "hidden",
              cursor: "ew-resize",
              touchAction: "none",
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              padding: "0 12px",
              outline: "none",
            }}
          >
            <div
              style={{
                position: "absolute",
                inset: 0,
                width: `${((playbackRate - SPEED_MIN) / (SPEED_MAX - SPEED_MIN)) * 100}%`,
                background: "var(--accent)",
                opacity: 0.25,
                pointerEvents: "none",
              }}
            />
            <span style={{ position: "relative", fontSize: 11, color: "var(--text2)", fontWeight: 500 }}>
              {lang === "ru" ? "Точная скорость" : "Exact speed"}
            </span>
            <span
              style={{
                position: "relative",
                fontSize: 11,
                fontWeight: 700,
                fontVariantNumeric: "tabular-nums",
                color: "var(--text)",
              }}
            >
              {formatSpeedRate(playbackRate)}
            </span>
          </div>
        )}
      </div>

      {/* Equalizer Header with Switch */}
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

      {/* Tabs */}
      <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
        <div
          className="eq-tabs"
          style={{
            display: "grid",
            gridTemplateColumns: "repeat(4, 1fr)",
            gap: 2,
            background: "var(--elev)",
            padding: 2,
            borderRadius: 8,
          }}
        >
          {(
            [
              { id: "enhance", label: lang === "ru" ? "Улучшение" : "Enhance" },
              { id: "genre", label: lang === "ru" ? "Жанры" : "Genres" },
              { id: "accent", label: lang === "ru" ? "Акценты" : "Accents" },
              { id: "custom", label: lang === "ru" ? "Мои" : "Custom" },
            ] as const
          ).map((t) => (
            <button
              key={t.id}
              type="button"
              onClick={() => setTab(t.id)}
              className={`eq-tab${tab === t.id ? " is-active" : ""}`}
              style={{
                height: 24,
                borderRadius: 6,
                border: "none",
                fontSize: 11,
                fontWeight: 600,
                cursor: "pointer",
                background: tab === t.id ? "var(--card-bg)" : "transparent",
                color: tab === t.id ? "var(--text)" : "var(--text3)",
                boxShadow: tab === t.id ? "0 1px 3px rgba(0,0,0,0.2)" : "none",
                transition: "all 0.15s ease",
              }}
            >
              {t.label}
            </button>
          ))}
        </div>

        {/* Preset chips for current category */}
        {tab !== "custom" ? (
          <div
            style={{
              display: "grid",
              gridTemplateColumns: "repeat(3, 1fr)",
              gap: 4,
            }}
          >
            {EQ_PRESETS.filter((p) => p.category === tab).map((p) => {
              const active = isEnabled && activePreset?.id === p.id;
              return (
                <button
                  key={p.id}
                  type="button"
                  onClick={() => applyBands(presetBands(p))}
                  className={`eq-chip${active ? " is-active" : ""}`}
                  title={p.hint}
                  style={{
                    height: 26,
                    padding: "0 6px",
                    borderRadius: 6,
                    border: "none",
                    fontSize: 11,
                    fontWeight: 600,
                    cursor: "pointer",
                    textOverflow: "ellipsis",
                    overflow: "hidden",
                    whiteSpace: "nowrap",
                    background: active
                      ? "var(--accent)"
                      : "var(--elev)",
                    color: active
                      ? "var(--accent-contrast-text, #ffffff)"
                      : "var(--text2)",
                    transition: "all 0.15s ease",
                  }}
                >
                  {p.name}
                </button>
              );
            })}
          </div>
        ) : (
          <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
            {customPresets.length > 0 && (
              <div
                style={{
                  display: "grid",
                  gridTemplateColumns: "repeat(3, 1fr)",
                  gap: 4,
                }}
              >
                {customPresets.map((p) => {
                  const active = isEnabled && activeCustom?.id === p.id;
                  return (
                    <div
                      key={p.id}
                      style={{ position: "relative", minWidth: 0 }}
                    >
                      <button
                        type="button"
                        onClick={() => applyBands(p.bands)}
                        className={`eq-chip${active ? " is-active" : ""}`}
                        style={{
                          width: "100%",
                          height: 26,
                          padding: "0 6px",
                          borderRadius: 6,
                          border: "none",
                          fontSize: 11,
                          fontWeight: 600,
                          cursor: "pointer",
                          textOverflow: "ellipsis",
                          overflow: "hidden",
                          whiteSpace: "nowrap",
                          background: active ? "var(--accent)" : "var(--elev)",
                          color: active ? "var(--accent-contrast-text, #ffffff)" : "var(--text2)",
                          transition: "all 0.15s ease",
                        }}
                      >
                        {p.name}
                      </button>
                      <button
                        type="button"
                        onClick={(e) => handleDeleteCustom(p.id, e)}
                        title={lang === "ru" ? "Удалить пресет" : "Delete preset"}
                        style={{
                          position: "absolute",
                          top: -3,
                          right: -3,
                          width: 14,
                          height: 14,
                          borderRadius: "50%",
                          border: "none",
                          background: "var(--red, #ef4444)",
                          color: "#ffffff",
                          fontSize: 9,
                          display: "flex",
                          alignItems: "center",
                          justifyContent: "center",
                          cursor: "pointer",
                          padding: 0,
                        }}
                      >
                        ✕
                      </button>
                    </div>
                  );
                })}
              </div>
            )}

            {isNaming ? (
              <form onSubmit={handleSaveCustom} style={{ display: "flex", gap: 4 }}>
                <input
                  autoFocus
                  value={draftName}
                  maxLength={EQ_PRESET_NAME_MAX}
                  placeholder={lang === "ru" ? "Название пресета" : "Preset name"}
                  onChange={(e) => setDraftName(e.target.value)}
                  onBlur={() => {
                    if (!draftName.trim()) setIsNaming(false);
                  }}
                  style={{
                    flex: 1,
                    height: 26,
                    padding: "0 8px",
                    borderRadius: 6,
                    border: "1px solid var(--border)",
                    background: "var(--elev)",
                    color: "var(--text)",
                    fontSize: 11,
                    outline: "none",
                  }}
                />
                <button
                  type="submit"
                  disabled={!draftName.trim()}
                  style={{
                    height: 26,
                    padding: "0 10px",
                    borderRadius: 6,
                    border: "none",
                    background: "var(--accent)",
                    color: "var(--accent-contrast-text, #ffffff)",
                    fontSize: 11,
                    fontWeight: 600,
                    cursor: draftName.trim() ? "pointer" : "not-allowed",
                    opacity: draftName.trim() ? 1 : 0.5,
                  }}
                >
                  ✓
                </button>
              </form>
            ) : (
              <button
                type="button"
                disabled={!canSaveMore}
                onClick={() => setIsNaming(true)}
                style={{
                  height: 26,
                  borderRadius: 6,
                  border: "1px dashed var(--border)",
                  background: "transparent",
                  color: "var(--text2)",
                  fontSize: 11,
                  fontWeight: 600,
                  cursor: canSaveMore ? "pointer" : "not-allowed",
                  opacity: canSaveMore ? 1 : 0.5,
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "center",
                  gap: 4,
                }}
              >
                <span>+</span>
                <span>
                  {canSaveMore
                    ? lang === "ru"
                      ? "Сохранить текущий"
                      : "Save current curve"
                    : lang === "ru"
                    ? "Достигнут лимит пресетов"
                    : "Presets limit reached"}
                </span>
              </button>
            )}

            {customPresets.length === 0 && !isNaming && (
              <span style={{ fontSize: 11, color: "var(--text3)", lineHeight: 1.35, textAlign: "center" }}>
                {lang === "ru"
                  ? "Настройте полосы и сохраните кривую, чтобы вернуться к ней позже"
                  : "Tune the bands and save your curve to use later"}
              </span>
            )}
          </div>
        )}
      </div>

      <EqualizerGraph
        lang={lang}
        bands={bands}
        sampleRate={sampleRate}
        dimmed={!isEnabled}
        onChange={setBand}
      />

      {/* Sound Gain Boost (Усиление 0 .. +12 дБ) */}
      {(() => {
        const boostPct = ((preampDb - PREAMP_MIN_DB) / (PREAMP_MAX_DB - PREAMP_MIN_DB)) * 100;
        const dbLabel = formatPreampDb(preampDb, lang);
        return (
          <div
            ref={preampTrackRef}
            className="eq-track eq-gain"
            role="slider"
            tabIndex={0}
            aria-label={lang === "ru" ? "Усиление" : "Gain boost"}
            aria-valuemin={PREAMP_MIN_DB}
            aria-valuemax={PREAMP_MAX_DB}
            aria-valuenow={preampDb}
            aria-valuetext={dbLabel}
            onPointerDown={(e) => {
              e.stopPropagation();
              e.currentTarget.setPointerCapture(e.pointerId);
              setPreampFromPointer(e.clientX);
            }}
            onPointerMove={(e) => {
              if (e.currentTarget.hasPointerCapture(e.pointerId)) {
                setPreampFromPointer(e.clientX);
              }
            }}
            onDoubleClick={() => setPreamp(0)}
            onWheel={(e) => {
              e.stopPropagation();
              e.preventDefault();
              setPreamp(preampDb + (e.deltaY < 0 ? PREAMP_STEP_DB : -PREAMP_STEP_DB));
            }}
            onKeyDown={(e) => {
              const delta =
                e.key === "ArrowRight" || e.key === "ArrowUp"
                  ? PREAMP_STEP_DB
                  : e.key === "ArrowLeft" || e.key === "ArrowDown"
                  ? -PREAMP_STEP_DB
                  : 0;
              if (delta !== 0) {
                e.preventDefault();
                setPreamp(preampDb + delta);
              }
            }}
            style={{
              position: "relative",
              height: 36,
              borderRadius: 9999,
              background: "var(--elev)",
              border: "none",
              overflow: "hidden",
              cursor: "ew-resize",
              touchAction: "none",
              outline: "none",
            }}
          >
            <div
              style={{
                position: "absolute",
                inset: 0,
                width: `${boostPct}%`,
                background: "var(--accent)",
                borderRadius: 9999,
                pointerEvents: "none",
                transition: "width 0.05s linear",
              }}
            />
            <div
              style={{
                position: "relative",
                zIndex: 1,
                height: "100%",
                padding: "0 14px",
                display: "flex",
                alignItems: "center",
                justifyContent: "space-between",
                fontSize: 12,
                fontWeight: 600,
                color: "var(--text)",
                pointerEvents: "none",
              }}
            >
              <span>{lang === "ru" ? "Усиление" : "Gain"}</span>
              <span style={{ fontVariantNumeric: "tabular-nums" }}>{dbLabel}</span>
            </div>
            <div
              aria-hidden="true"
              style={{
                position: "absolute",
                inset: 0,
                zIndex: 2,
                padding: "0 14px",
                display: "flex",
                alignItems: "center",
                justifyContent: "space-between",
                fontSize: 12,
                fontWeight: 600,
                color: "var(--accent-contrast-text, #ffffff)",
                clipPath: `inset(0 ${100 - boostPct}% 0 0)`,
                pointerEvents: "none",
              }}
            >
              <span>{lang === "ru" ? "Усиление" : "Gain"}</span>
              <span style={{ fontVariantNumeric: "tabular-nums" }}>{dbLabel}</span>
            </div>
          </div>
        );
      })()}
    </div>
    </>,
    document.body
  );
}
