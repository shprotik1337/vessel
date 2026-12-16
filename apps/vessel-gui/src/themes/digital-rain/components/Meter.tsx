import { useRef, type CSSProperties } from "react";

interface MeterProps {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  /** Значение по двойному щелчку. */
  home: number;
  valueText: string;
  onChange: (value: number) => void;
}

/** Шкала из клеток: одна клетка — один шаг значения. */
export function Meter({ label, value, min, max, step, home, valueText, onChange }: MeterProps) {
  const cells = useRef<HTMLElement>(null);
  const dragging = useRef(false);
  const clamp = (v: number) => Math.min(max, Math.max(min, v));

  const follow = (e: React.PointerEvent) => {
    const rect = cells.current!.getBoundingClientRect();
    const ratio = (e.clientX - rect.left) / rect.width;
    const next = clamp(min + Math.round((ratio * (max - min)) / step) * step);
    if (Math.abs(next - value) > step / 100) onChange(next);
  };

  return (
    <div
      className="dr-meter"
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
        dragging.current = true;
        follow(e);
      }}
      onPointerMove={(e) => dragging.current && follow(e)}
      onPointerUp={() => (dragging.current = false)}
      onPointerCancel={() => (dragging.current = false)}
      onDoubleClick={() => onChange(home)}
      onKeyDown={(e) => {
        const next =
          e.key === "ArrowRight" || e.key === "ArrowUp" ? value + step
          : e.key === "ArrowLeft" || e.key === "ArrowDown" ? value - step
          : e.key === "Home" ? min
          : e.key === "End" ? max
          : null;
        if (next === null) return;
        e.preventDefault();
        e.stopPropagation();
        onChange(clamp(next));
      }}
    >
      <span>{label}</span>
      <output>{valueText}</output>
      <i
        ref={cells}
        className="dr-cells"
        style={{
          "--dr-n": Math.round((max - min) / step),
          "--dr-lit": (clamp(value) - min) / (max - min),
        } as CSSProperties}
      />
    </div>
  );
}
