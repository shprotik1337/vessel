import { useEffect, useRef } from "react";

/** Ход ручки в градусах в обе стороны от верхней точки. */
const SWEEP = 122;
const CX = 66;
const CY = 64;
const KNOB = 25;

const polar = (angle: number, radius: number) => {
  const rad = (angle * Math.PI) / 180;
  return [CX + Math.sin(rad) * radius, CY - Math.cos(rad) * radius] as const;
};
const at = (angle: number, radius: number) => polar(angle, radius).map((v) => v.toFixed(2)).join(" ");
const arc = (radius: number, from: number, to: number) =>
  `M${at(from, radius)}A${radius} ${radius} 0 ${to - from > 180 ? 1 : 0} 1 ${at(to, radius)}`;

/** Две дуги, сведённые по краям, как на лицевой панели приёмника. */
const PLATE =
  `${arc(60, -SWEEP - 7, SWEEP + 7)}L${at(SWEEP + 7, 41)}` +
  `A41 41 0 1 0 ${at(-SWEEP - 7, 41)}Z`;

const RIDGES = Array.from({ length: 36 }, (_, i) => i * 10);

interface DialFaceProps {
  angle: number;
  marks: { angle: number; text: string }[];
  ticks?: number[];
}

function DialFace({ angle, marks, ticks = [] }: DialFaceProps) {
  return (
    <svg className="ip-dial-face" viewBox="0 0 132 104" aria-hidden="true">
      <path className="ip-dial-plate" d={PLATE} />
      {ticks.map((tick) => (
        <path key={tick} className="ip-dial-tick" d={`M${at(tick, 41)}L${at(tick, 44.5)}`} />
      ))}
      {marks.map((mark) => {
        const [x, y] = polar(mark.angle, 52.5);
        return (
          <g key={mark.text}>
            <path className="ip-dial-tick" d={`M${at(mark.angle, 41)}L${at(mark.angle, 47)}`} />
            <text x={x} y={y} transform={`rotate(${mark.angle} ${x} ${y})`} dy="0.36em">
              {mark.text}
            </text>
          </g>
        );
      })}
      <ellipse className="ip-dial-shade" cx={CX + 3} cy={CY + 5} rx={KNOB + 3} ry={KNOB + 2} />
      <g className="ip-dial-knob" style={{ transform: `rotate(${angle}deg)`, transformOrigin: `${CX}px ${CY}px` }}>
        <path className="ip-dial-arrow" d={`M${CX} 25L${CX + 4.5} 35L${CX + 2} 35L${CX + 3} 42L${CX - 3} 42L${CX - 2} 35L${CX - 4.5} 35Z`} />
        <circle className="ip-dial-rim" cx={CX} cy={CY} r={KNOB} />
        {RIDGES.map((ridge) => (
          <path key={ridge} className="ip-dial-ridge" d={`M${at(ridge, KNOB - 3.5)}L${at(ridge, KNOB)}`} />
        ))}
        <circle className="ip-dial-cap" cx={CX} cy={CY} r={KNOB - 5} />
        <path className="ip-dial-notch" d={`M${CX} ${CY - KNOB + 7}V${CY - KNOB + 13}`} />
      </g>
    </svg>
  );
}

interface DialProps {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  /** Значение по двойному щелчку. */
  home: number;
  marks: number[];
  markText?: (value: number) => string;
  valueText: string;
  onChange: (value: number) => void;
}

/** Ручка-потенциометр: тянут по кругу, крутят колесом или ведут стрелками. */
export function Dial({
  label,
  value,
  min,
  max,
  step,
  home,
  marks,
  markText = String,
  valueText,
  onChange,
}: DialProps) {
  const ref = useRef<HTMLDivElement>(null);
  const drag = useRef<{ pointer: number; knob: number } | null>(null);
  const toAngle = (v: number) => ((v - min) / (max - min)) * 2 * SWEEP - SWEEP;
  const clamp = (v: number) => Math.min(max, Math.max(min, v));
  const setAngle = (angle: number) => {
    const next = min + ((angle + SWEEP) / (2 * SWEEP)) * (max - min);
    onChange(clamp(Math.round(next / step) * step));
  };

  const pointerOf = (e: React.PointerEvent) => {
    const rect = ref.current!.getBoundingClientRect();
    const scale = rect.width / 132;
    const dx = e.clientX - rect.left - CX * scale;
    const dy = e.clientY - rect.top - CY * scale;
    return { angle: (Math.atan2(dx, -dy) * 180) / Math.PI, radius: Math.hypot(dx, dy) / scale };
  };

  // React вешает wheel пассивно, поэтому preventDefault работает только в нативном слушателе.
  const onWheel = useRef<(e: WheelEvent) => void>(() => {});
  onWheel.current = (e) => {
    e.preventDefault();
    e.stopPropagation();
    if (e.deltaY !== 0) onChange(clamp(value + (e.deltaY < 0 ? step : -step)));
  };
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const listener = (e: WheelEvent) => onWheel.current(e);
    el.addEventListener("wheel", listener, { passive: false });
    return () => el.removeEventListener("wheel", listener);
  }, []);

  const ticks = Array.from({ length: 25 }, (_, i) => -SWEEP + (i / 24) * 2 * SWEEP);

  return (
    <div
      ref={ref}
      className="ip-dial"
      role="slider"
      tabIndex={0}
      aria-label={label}
      aria-valuemin={min}
      aria-valuemax={max}
      aria-valuenow={value}
      aria-valuetext={valueText}
      onPointerDown={(e) => {
        e.stopPropagation();
        if (e.button !== 0) return;
        e.currentTarget.setPointerCapture(e.pointerId);
        const { angle, radius } = pointerOf(e);
        // Щелчок по шкале ставит ручку на деление, сама ручка крутится с того места, где стояла
        const knob = radius > KNOB + 4 && Math.abs(angle) <= SWEEP + 8 ? Math.max(-SWEEP, Math.min(SWEEP, angle)) : toAngle(value);
        if (knob !== toAngle(value)) setAngle(knob);
        drag.current = { pointer: angle, knob };
      }}
      onPointerMove={(e) => {
        const state = drag.current;
        if (!state) return;
        const { angle } = pointerOf(e);
        const delta = ((angle - state.pointer + 540) % 360) - 180;
        state.pointer = angle;
        state.knob = Math.max(-SWEEP, Math.min(SWEEP, state.knob + delta));
        setAngle(state.knob);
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
      <DialFace
        angle={toAngle(value)}
        ticks={ticks}
        marks={marks.map((mark) => ({ angle: toAngle(mark), text: markText(mark) }))}
      />
      <span className="ip-dial-label">{label}</span>
      <span className="ip-dial-value">{valueText}</span>
    </div>
  );
}

const SWITCH_ANGLE = 52;

/** Тот же корпус, но на два положения: OFF и ON. */
export function RotarySwitch({ label, on, valueText, onToggle }: {
  label: string;
  on: boolean;
  valueText: string;
  onToggle: () => void;
}) {
  return (
    <button type="button" className="ip-dial" role="switch" aria-checked={on} aria-label={label} onClick={onToggle}>
      <DialFace
        angle={on ? SWITCH_ANGLE : -SWITCH_ANGLE}
        marks={[
          { angle: -SWITCH_ANGLE, text: "OFF" },
          { angle: SWITCH_ANGLE, text: "ON" },
        ]}
      />
      <span className="ip-dial-label">{label}</span>
      <span className="ip-dial-value">{valueText}</span>
    </button>
  );
}
