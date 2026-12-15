import { useRef } from "react";

/** Ход ручки в градусах в обе стороны от верхней точки. */
const SWEEP = 135;
const LEDS = 27;
const C = 50;

interface KnobProps {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  /** Значение по двойному щелчку. */
  home: number;
  valueText: string;
  minText: string;
  maxText: string;
  onChange: (value: number) => void;
}

/**
 * Глянцевая ручка в кольце огоньков: тянут по кругу или ведут стрелками.
 * Колесо мыши не перехватывает, чтобы прокрутка окна не меняла звук.
 */
export function Knob({ label, value, min, max, step, home, valueText, minText, maxText, onChange }: KnobProps) {
  const ref = useRef<SVGSVGElement>(null);
  const drag = useRef<{ pointer: number; angle: number } | null>(null);
  const ratio = (value - min) / (max - min);
  const angle = ratio * 2 * SWEEP - SWEEP;
  const clamp = (v: number) => Math.min(max, Math.max(min, v));

  const pointerAngle = (e: React.PointerEvent) => {
    const rect = ref.current!.getBoundingClientRect();
    const dx = e.clientX - rect.left - rect.width / 2;
    const dy = e.clientY - rect.top - rect.height / 2;
    return (Math.atan2(dx, -dy) * 180) / Math.PI;
  };

  return (
    <div
      className="fa-knob"
      role="slider"
      tabIndex={0}
      aria-label={label}
      aria-valuemin={min}
      aria-valuemax={max}
      aria-valuenow={value}
      aria-valuetext={valueText}
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        e.stopPropagation();
        e.currentTarget.setPointerCapture(e.pointerId);
        drag.current = { pointer: pointerAngle(e), angle };
      }}
      onPointerMove={(e) => {
        const state = drag.current;
        if (!state) return;
        const pointer = pointerAngle(e);
        const delta = ((pointer - state.pointer + 540) % 360) - 180;
        state.pointer = pointer;
        state.angle = Math.max(-SWEEP, Math.min(SWEEP, state.angle + delta));
        const next = min + ((state.angle + SWEEP) / (2 * SWEEP)) * (max - min);
        const snapped = clamp(Math.round(next / step) * step);
        if (Math.abs(snapped - value) > step / 100) onChange(snapped);
      }}
      onPointerUp={() => (drag.current = null)}
      onPointerCancel={() => (drag.current = null)}
      onDoubleClick={() => onChange(home)}
      onKeyDown={(e) => {
        const delta =
          e.key === "ArrowRight" || e.key === "ArrowUp" ? step
          : e.key === "ArrowLeft" || e.key === "ArrowDown" ? -step
          : 0;
        if (delta === 0) return;
        e.preventDefault();
        onChange(clamp(value + delta));
      }}
    >
      <svg ref={ref} viewBox="0 0 100 100" aria-hidden="true">
        {Array.from({ length: LEDS }, (_, i) => (
          <circle
            key={i}
            className="fa-knob-led"
            data-lit={ratio > 0.001 && i / (LEDS - 1) <= ratio + 0.001 ? "" : undefined}
            cx={C}
            cy={5}
            r={2.1}
            transform={`rotate(${-SWEEP + (i / (LEDS - 1)) * 2 * SWEEP} ${C} ${C})`}
          />
        ))}
      </svg>
      <span className="fa-knob-cap">
        <i style={{ transform: `rotate(${angle}deg)` }} />
      </span>
      <span className="fa-knob-min">{minText}</span>
      <span className="fa-knob-max">{maxText}</span>
      <span className="fa-knob-label">{label}</span>
      <output className="fa-lcd">{valueText}</output>
    </div>
  );
}
