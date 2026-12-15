import { ThemeSlot } from "../../themes/ThemeSlot";
import React, { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  EQ_FREQ_MAX,
  EQ_FREQ_MIN,
  EQ_MAX_DB,
  EQ_MIN_DB,
  clampEqFrequency,
  clampEqGain,
  defaultEqBand,
  formatEqFrequency,
  formatEqGain,
} from "./equalizerData";
import { equalizerResponseDb, type EqBand } from "./equalizerResponse";

interface EqualizerGraphProps {
  lang: string;
  bands: EqBand[];
  sampleRate: number;
  dimmed: boolean;
  onChange: (index: number, band: EqBand) => void;
}

const HEIGHT = 184;
const PAD = { left: 34, right: 16, top: 10, bottom: 22 };
const PLOT_H = HEIGHT - PAD.top - PAD.bottom;
/** Шкала чуть шире хода точек: сумма соседних полос поднимается выше каждой из них. */
const AXIS_DB = 15;
const OCTAVES = Math.log2(EQ_FREQ_MAX / EQ_FREQ_MIN);
const GRID_HZ = [20, 50, 100, 200, 500, 1000, 2000, 5000, 10000, 20000];
const GRID_DB = [12, 6, 0, -6, -12];
const GRAB_RADIUS = 17;
const DRAG_THRESHOLD = 2;
const FINE_FACTOR = 0.2;

const dbToY = (db: number) => PAD.top + ((AXIS_DB - db) / (2 * AXIS_DB)) * PLOT_H;
const yToDb = (y: number) => AXIS_DB - ((y - PAD.top) / PLOT_H) * 2 * AXIS_DB;

interface DragState {
  index: number;
  /** Позиция точки без ограничений и округления: точка идёт за курсором без накопления ошибки. */
  x: number;
  y: number;
  lastX: number;
  lastY: number;
  started: boolean;
}

export function EqualizerGraph({ lang, bands, sampleRate, dimmed, onChange }: EqualizerGraphProps) {
  const svgRef = useRef<SVGSVGElement>(null);
  const dragRef = useRef<DragState | null>(null);
  const [width, setWidth] = useState(0);
  const [hovered, setHovered] = useState<number | null>(null);
  const [dragging, setDragging] = useState<number | null>(null);
  const [focused, setFocused] = useState<number | null>(null);

  useLayoutEffect(() => {
    const el = svgRef.current;
    if (!el) return;
    const update = () => setWidth(el.clientWidth);
    update();
    const observer = new ResizeObserver(update);
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  const plotW = Math.max(1, width - PAD.left - PAD.right);
  const freqToX = (hz: number) => PAD.left + (Math.log2(hz / EQ_FREQ_MIN) / OCTAVES) * plotW;
  const xToFreq = (x: number) => EQ_FREQ_MIN * Math.pow(2, ((x - PAD.left) / plotW) * OCTAVES);

  const active = dragging ?? hovered ?? focused;

  const samples = useMemo(() => {
    const count = Math.max(2, Math.round(plotW / 2) + 1);
    return Array.from(
      { length: count },
      (_, i) => EQ_FREQ_MIN * Math.pow(2, (i / (count - 1)) * OCTAVES),
    );
  }, [plotW]);
  const total = useMemo(
    () => equalizerResponseDb(bands, sampleRate, samples),
    [bands, sampleRate, samples],
  );
  const single = useMemo(
    () => (active === null ? null : equalizerResponseDb(bands, sampleRate, samples, active)),
    [active, bands, sampleRate, samples],
  );

  const toPath = (values: number[]) =>
    values
      .map((db, i) => {
        const x = PAD.left + (i / (values.length - 1)) * plotW;
        return `${i === 0 ? "M" : "L"}${x.toFixed(1)} ${dbToY(db).toFixed(2)}`;
      })
      .join("");
  const toArea = (values: number[]) =>
    `${toPath(values)}L${PAD.left + plotW} ${dbToY(0)}L${PAD.left} ${dbToY(0)}Z`;

  const peakDb = Math.max(...total);

  const findBand = (clientX: number, clientY: number): number | null => {
    const rect = svgRef.current?.getBoundingClientRect();
    if (!rect) return null;
    let best: number | null = null;
    let bestDistance = GRAB_RADIUS;
    bands.forEach((band, i) => {
      const distance = Math.hypot(
        rect.left + freqToX(band.frequency) - clientX,
        rect.top + dbToY(band.gainDb) - clientY,
      );
      if (distance < bestDistance) {
        best = i;
        bestDistance = distance;
      }
    });
    return best;
  };

  const handlePointerDown = (e: React.PointerEvent<SVGSVGElement>) => {
    if (e.button !== 0) return;
    const index = findBand(e.clientX, e.clientY);
    if (index === null) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    e.currentTarget.querySelector<SVGGElement>(`[data-band="${index}"]`)?.focus();
    dragRef.current = {
      index,
      x: freqToX(bands[index].frequency),
      y: dbToY(bands[index].gainDb),
      lastX: e.clientX,
      lastY: e.clientY,
      started: false,
    };
    setDragging(index);
  };

  const handlePointerMove = (e: React.PointerEvent<SVGSVGElement>) => {
    const drag = dragRef.current;
    if (!drag) {
      setHovered(findBand(e.clientX, e.clientY));
      return;
    }
    const dx = e.clientX - drag.lastX;
    const dy = e.clientY - drag.lastY;
    if (!drag.started && Math.hypot(dx, dy) < DRAG_THRESHOLD) return;
    drag.started = true;
    drag.lastX = e.clientX;
    drag.lastY = e.clientY;
    const factor = e.shiftKey ? FINE_FACTOR : 1;
    drag.x += dx * factor;
    drag.y += dy * factor;
    onChange(drag.index, {
      ...bands[drag.index],
      frequency: clampEqFrequency(xToFreq(drag.x)),
      gainDb: clampEqGain(yToDb(drag.y)),
    });
  };

  const endDrag = () => {
    dragRef.current = null;
    setDragging(null);
  };

  const handleKeyDown = (index: number, e: React.KeyboardEvent) => {
    const band = bands[index];
    const gainStep = e.shiftKey ? 0.1 : 0.5;
    const freqStep = Math.pow(2, e.shiftKey ? 1 / 48 : 1 / 12);
    let next: EqBand;
    if (e.key === "ArrowUp") next = { ...band, gainDb: clampEqGain(band.gainDb + gainStep) };
    else if (e.key === "ArrowDown") next = { ...band, gainDb: clampEqGain(band.gainDb - gainStep) };
    else if (e.key === "ArrowRight")
      next = { ...band, frequency: clampEqFrequency(band.frequency * freqStep) };
    else if (e.key === "ArrowLeft")
      next = { ...band, frequency: clampEqFrequency(band.frequency / freqStep) };
    else if (e.key === "Delete" || e.key === "Backspace") next = defaultEqBand(index);
    else return;
    e.preventDefault();
    e.stopPropagation();
    setFocused(index);
    onChange(index, next);
  };

  // React вешает wheel пассивно, поэтому preventDefault работает только в нативном слушателе.
  const wheelRef = useRef<(e: WheelEvent) => void>(() => {});
  wheelRef.current = (e) => {
    const index = dragRef.current?.index ?? findBand(e.clientX, e.clientY);
    if (index === null) return;
    e.preventDefault();
    if (dragRef.current || e.deltaY === 0) return;
    const band = bands[index];
    onChange(index, { ...band, gainDb: clampEqGain(band.gainDb + (e.deltaY < 0 ? 0.5 : -0.5)) });
  };
  useEffect(() => {
    const el = svgRef.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => wheelRef.current(e);
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, []);

  const ru = lang === "ru";
  const activeBand = active === null ? null : bands[active];
  const tipX = activeBand ? freqToX(activeBand.frequency) : 0;
  const tipY = activeBand ? dbToY(activeBand.gainDb) : 0;
  const tipBelow = tipY < 50;

  return (
    <div className="eq-graph">
      <ThemeSlot name="equalizer.scale" />
      <svg
        ref={svgRef}
        width="100%"
        height={HEIGHT}
        role="group"
        aria-label={ru ? "График эквалайзера" : "Equalizer graph"}
        style={{ cursor: dragging !== null ? "grabbing" : hovered !== null ? "grab" : "default" }}
        // Клик рядом с точкой не должен снимать с неё фокус, выставленный в pointerdown.
        onMouseDown={(e) => e.preventDefault()}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={endDrag}
        onPointerCancel={endDrag}
        onPointerLeave={() => setHovered(null)}
        onDoubleClick={(e) => {
          const index = findBand(e.clientX, e.clientY);
          if (index !== null) onChange(index, defaultEqBand(index));
        }}
      >
        <defs>
          <clipPath id="eq-graph-plot">
            <rect x={PAD.left} y={PAD.top} width={plotW} height={PLOT_H} />
          </clipPath>
        </defs>

        {GRID_DB.map((db) => (
          <g key={db}>
            <line
              className={db === 0 ? "eq-graph-zero" : "eq-graph-grid"}
              x1={PAD.left}
              x2={PAD.left + plotW}
              y1={dbToY(db)}
              y2={dbToY(db)}
            />
            <text className="eq-graph-label" x={PAD.left - 12} y={dbToY(db) + 3.5} textAnchor="end">
              {db > 0 ? `+${db}` : db < 0 ? `−${-db}` : "0"}
            </text>
          </g>
        ))}
        {GRID_HZ.map((hz) => (
          <g key={hz}>
            <line
              className="eq-graph-grid"
              x1={freqToX(hz)}
              x2={freqToX(hz)}
              y1={PAD.top}
              y2={PAD.top + PLOT_H}
            />
            <text className="eq-graph-label" x={freqToX(hz)} y={HEIGHT - 7} textAnchor="middle">
              {hz >= 1000 ? `${hz / 1000}k` : hz}
            </text>
          </g>
        ))}

        <g style={{ opacity: dimmed ? 0.4 : 1, transition: "opacity 0.2s ease" }}>
          <g clipPath="url(#eq-graph-plot)">
            <path className="eq-graph-area" d={toArea(total)} />
            {single && <path className="eq-graph-band" d={toPath(single)} />}
            <path className="eq-graph-curve" d={toPath(total)} />
          </g>

          {bands.map((band, i) => {
            const isActive = i === active;
            const hzText = formatEqFrequency(band.frequency, lang);
            const idle = !isActive && Math.abs(band.gainDb) < 0.05;
            return (
              <g
                key={i}
                data-band={i}
                className="eq-graph-point"
                transform={`translate(${freqToX(band.frequency)} ${dbToY(band.gainDb)})`}
                role="slider"
                tabIndex={0}
                aria-label={ru ? `Полоса ${i + 1}, ${hzText}` : `Band ${i + 1}, ${hzText}`}
                aria-orientation="vertical"
                aria-valuemin={EQ_MIN_DB}
                aria-valuemax={EQ_MAX_DB}
                aria-valuenow={band.gainDb}
                aria-valuetext={`${hzText}, ${formatEqGain(band.gainDb, lang)}`}
                onFocus={(e) => {
                  if (e.currentTarget.matches(":focus-visible")) setFocused(i);
                }}
                onBlur={() => setFocused(null)}
                onKeyDown={(e) => handleKeyDown(i, e)}
              >
                <circle className="eq-graph-halo" r={isActive ? 13 : 0} />
                <circle
                  className={idle ? "eq-graph-dot eq-graph-dot-idle" : "eq-graph-dot"}
                  r={isActive ? 7 : 5.5}
                />
              </g>
            );
          })}
        </g>

        {!dimmed && peakDb >= 0.05 && (
          <text
            className="eq-graph-label"
            x={PAD.left + plotW - 6}
            y={HEIGHT - PAD.bottom - 6}
            textAnchor="end"
          >
            {ru ? "Пик" : "Peak"} {formatEqGain(peakDb, lang)}
          </text>
        )}
      </svg>

      {activeBand && (
        <div
          className="eq-graph-tip"
          style={{
            left: Math.min(Math.max(tipX, 64), Math.max(64, width - 64)),
            top: tipBelow ? tipY + 18 : tipY - 18,
            transform: `translate(-50%, ${tipBelow ? "0" : "-100%"})`,
          }}
        >
          <span>{formatEqFrequency(activeBand.frequency, lang)}</span>
          <b>{formatEqGain(activeBand.gainDb, lang)}</b>
        </div>
      )}
    </div>
  );
}
