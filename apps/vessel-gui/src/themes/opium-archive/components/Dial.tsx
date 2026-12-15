import { useRef } from "react";

/** Кольцо разомкнуто снизу: значение идёт от -SWEEP до +SWEEP градусов от верха. */
const SWEEP = 140;
const R = 52;
/** Окружность принята за 360, чтобы длины дуг считать прямо в градусах. */
const FULL = 360;

interface DialProps {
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

/** Затмение: корона вокруг чёрного диска показывает значение, за неё же его меняют. */
export function Dial({ label, value, min, max, step, home, valueText, onChange }: DialProps) {
  const ref = useRef<SVGSVGElement>(null);
  const dragging = useRef(false);
  const clamp = (v: number) => Math.min(max, Math.max(min, v));
  const lit = ((clamp(value) - min) / (max - min)) * 2 * SWEEP;

  const follow = (e: React.PointerEvent) => {
    const rect = ref.current!.getBoundingClientRect();
    const dx = e.clientX - rect.left - rect.width / 2;
    const dy = rect.top + rect.height / 2 - e.clientY;
    const angle = Math.max(-SWEEP, Math.min(SWEEP, (Math.atan2(dx, dy) * 180) / Math.PI));
    const next = clamp(min + Math.round((((angle + SWEEP) / (2 * SWEEP)) * (max - min)) / step) * step);
    if (Math.abs(next - value) > step / 100) onChange(next);
  };

  return (
    <div
      className="oa-dial"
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
        const delta =
          e.key === "ArrowRight" || e.key === "ArrowUp" ? step
          : e.key === "ArrowLeft" || e.key === "ArrowDown" ? -step
          : 0;
        if (delta === 0) return;
        e.preventDefault();
        onChange(clamp(value + delta));
      }}
    >
      <svg ref={ref} viewBox="-64 -64 128 128" aria-hidden="true">
        <g transform={`rotate(${-90 - SWEEP})`}>
          <circle className="oa-dial-ring" r={R} pathLength={FULL} strokeDasharray={`${2 * SWEEP} ${FULL}`} />
          <circle className="oa-dial-lit" r={R} pathLength={FULL} strokeDasharray={`${lit} ${FULL}`} />
        </g>
        <circle
          className="oa-dial-point"
          r="5"
          cy={-R}
          transform={`rotate(${lit - SWEEP})`}
        />
      </svg>
      <output>{valueText}</output>
      <span>{label}</span>
    </div>
  );
}
