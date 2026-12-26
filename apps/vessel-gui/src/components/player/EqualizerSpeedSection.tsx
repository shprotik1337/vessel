import { useRef } from "react";
import {
  SPEED_MIN,
  SPEED_MAX,
  SPEED_STEP,
  formatSpeedRate,
  type SpeedMode,
} from "./equalizerData";

interface EqualizerSpeedSectionProps {
  lang: string;
  speedMode: SpeedMode;
  playbackRate: number;
  onSelectMode: (mode: SpeedMode) => void;
  onSetCustomSpeed: (rate: number) => void;
  onClose: () => void;
}

export function EqualizerSpeedSection({
  lang,
  speedMode,
  playbackRate,
  onSelectMode,
  onSetCustomSpeed,
  onClose,
}: EqualizerSpeedSectionProps) {
  const speedTrackRef = useRef<HTMLDivElement>(null);

  const setSpeedFromPointer = (clientX: number) => {
    const rect = speedTrackRef.current?.getBoundingClientRect();
    if (!rect || rect.width <= 0) return;
    const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
    onSetCustomSpeed(SPEED_MIN + ratio * (SPEED_MAX - SPEED_MIN));
  };

  return (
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

      <div style={{ display: "grid", gridTemplateColumns: "repeat(4, 1fr)", gap: 6 }}>
        {(
          [
            {
              id: "slowed" as const,
              label: lang === "ru" ? "Замедлить" : "Slowed",
              icon: (
                <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
                  <path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z" />
                </svg>
              ),
            },
            { id: "default" as const, label: lang === "ru" ? "Обычная" : "Default", icon: null },
            {
              id: "speed" as const,
              label: lang === "ru" ? "Ускорить" : "Speed",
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
              onClick={() => onSelectMode(chip.id)}
              className={`eq-chip${active ? " is-active" : ""}`}
              style={{
                height: 30,
                padding: "0 4px",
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
          onDoubleClick={() => onSetCustomSpeed(1.0)}
          onWheel={(e) => {
            e.stopPropagation();
            e.preventDefault();
            onSetCustomSpeed(playbackRate + (e.deltaY < 0 ? SPEED_STEP : -SPEED_STEP));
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
              onSetCustomSpeed(playbackRate + delta);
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
              width: "100%",
              transform: `scaleX(${Math.min(1, Math.max(0, (playbackRate - SPEED_MIN) / (SPEED_MAX - SPEED_MIN)))})`,
              transformOrigin: "left center",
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
  );
}
