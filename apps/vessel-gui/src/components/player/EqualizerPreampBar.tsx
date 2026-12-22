import { useRef } from "react";
import { PREAMP_MIN_DB, PREAMP_MAX_DB, PREAMP_STEP_DB } from "./equalizerData";

export function formatPreampDb(db: number, lang: string): string {
  const value = Number.isInteger(db) ? db : db.toFixed(1);
  return `${db > 0 ? "+" : ""}${value} ${lang === "ru" ? "дБ" : "dB"}`;
}

interface EqualizerPreampBarProps {
  lang: string;
  preampDb: number;
  onChange: (db: number) => void;
}

export function EqualizerPreampBar({ lang, preampDb, onChange }: EqualizerPreampBarProps) {
  const preampTrackRef = useRef<HTMLDivElement>(null);

  const setPreampFromPointer = (clientX: number) => {
    const rect = preampTrackRef.current?.getBoundingClientRect();
    if (!rect || rect.width <= 0) return;
    const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
    onChange(PREAMP_MIN_DB + ratio * (PREAMP_MAX_DB - PREAMP_MIN_DB));
  };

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
      onDoubleClick={() => onChange(0)}
      onWheel={(e) => {
        e.stopPropagation();
        e.preventDefault();
        onChange(preampDb + (e.deltaY < 0 ? PREAMP_STEP_DB : -PREAMP_STEP_DB));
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
          onChange(preampDb + delta);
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
          width: "100%",
          transform: `scaleX(${Math.min(1, Math.max(0, boostPct / 100))})`,
          transformOrigin: "left center",
          background: "var(--accent)",
          borderRadius: 9999,
          pointerEvents: "none",
          transition: "transform 0.05s linear",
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
}
