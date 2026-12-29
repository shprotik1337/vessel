import { useEffect, useRef, type CSSProperties, type MutableRefObject } from "react";
import type { LyricsData } from "../../lib/lyrics";
import type { LyricsClockRef } from "./useSyncedLyrics";
import { isMotionAsleep } from "../../lib/ambientMotion";

/** Заливка слова идёт 30 раз в секунду: глазу этого хватает, а окно рисуется вдвое реже. */
const PAINT_MS = 1000 / 30 - 4;

interface ActiveWordLineProps {
  words: NonNullable<LyricsData["lines"][number]["words"]>;
  syncRef: MutableRefObject<LyricsClockRef>;
  offsetMs: number;
  isPlaying: boolean;
  wrapClassName?: string;
}

/**
 * Пословная заливка активной строки через прямую запись CSS-переменной `--word-progress`
 * и classList в `requestAnimationFrame` — 60 FPS без единого React `setState`.
 */
export function ActiveWordLine({
  words,
  syncRef,
  offsetMs,
  isPlaying,
  wrapClassName = "fs-lyric-words-wrap",
}: ActiveWordLineProps) {
  const wordRefs = useRef<Array<HTMLSpanElement | null>>([]);
  const shownRef = useRef(new WeakMap<HTMLSpanElement, string>());

  useEffect(() => {
    const paint = () => {
      const elapsed = isPlaying ? (Date.now() - syncRef.current.time) * syncRef.current.rate : 0;
      const curSeconds = Math.max(0, (syncRef.current.pos + elapsed + offsetMs) / 1000);
      for (let i = 0; i < words.length; i++) {
        const el = wordRefs.current[i];
        if (!el) continue;
        const w = words[i];
        const wEnd =
          w.duration != null && w.duration > 0
            ? w.time + w.duration
            : (words[i + 1]?.time ?? w.time + 0.6);
        const wDur = Math.max(0.1, wEnd - w.time);
        const isDone = curSeconds >= wEnd;
        const isFuture = curSeconds < w.time;
        const ratio = isDone ? 1 : isFuture ? 0 : Math.min(1, Math.max(0, (curSeconds - w.time) / wDur));
        const shown = `${(ratio * 100).toFixed(1)}%|${isDone}|${isFuture}`;
        if (shownRef.current.get(el) === shown) continue;
        shownRef.current.set(el, shown);
        el.style.setProperty("--word-progress", `${(ratio * 100).toFixed(1)}%`);
        el.classList.toggle("done", isDone);
        el.classList.toggle("future", isFuture);
        el.classList.toggle("current", !isDone && !isFuture);
      }
    };

    paint();
    if (!isPlaying) return;
    let animId = 0;
    let painted = 0;
    const tick = (now: number) => {
      if (now - painted >= PAINT_MS && !isMotionAsleep()) {
        painted = now;
        paint();
      }
      animId = requestAnimationFrame(tick);
    };
    animId = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(animId);
  }, [words, syncRef, offsetMs, isPlaying]);

  return (
    <span className={wrapClassName}>
      {words.map((w, wIdx) => (
        <span key={wIdx}>
          <span
            ref={(node) => {
              wordRefs.current[wIdx] = node;
            }}
            className="fs-lyric-word future"
            style={{ "--word-progress": "0%" } as CSSProperties}
          >
            {w.text}
          </span>
          {wIdx < words.length - 1 && <span className="fs-lyric-space"> </span>}
        </span>
      ))}
    </span>
  );
}

interface ActiveLineFillProps {
  text: string;
  startTime: number;
  endTime: number;
  syncRef: MutableRefObject<LyricsClockRef>;
  offsetMs: number;
  isPlaying: boolean;
}

/**
 * Построчная плавная заливка активной строки напрямую через CSS-переменную `--line-progress`
 * без React `setState` в `requestAnimationFrame`.
 */
export function ActiveLineFill({
  text,
  startTime,
  endTime,
  syncRef,
  offsetMs,
  isPlaying,
}: ActiveLineFillProps) {
  const spanRef = useRef<HTMLSpanElement | null>(null);

  useEffect(() => {
    const lineDur = Math.max(0.5, endTime - startTime);
    const paint = () => {
      const el = spanRef.current;
      if (!el) return;
      const elapsed = isPlaying ? (Date.now() - syncRef.current.time) * syncRef.current.rate : 0;
      const curSeconds = Math.max(0, (syncRef.current.pos + elapsed + offsetMs) / 1000);
      const ratio = Math.min(1, Math.max(0, (curSeconds - startTime) / lineDur));
      el.style.setProperty("--line-progress", `${(ratio * 100).toFixed(1)}%`);
    };

    paint();
    if (!isPlaying) return;
    let animId = 0;
    let painted = 0;
    const tick = (now: number) => {
      if (now - painted >= PAINT_MS && !isMotionAsleep()) {
        painted = now;
        paint();
      }
      animId = requestAnimationFrame(tick);
    };
    animId = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(animId);
  }, [startTime, endTime, syncRef, offsetMs, isPlaying]);

  return (
    <span ref={spanRef} className="fs-lyric-line-fill" style={{ "--line-progress": "0%" } as CSSProperties}>
      {text}
    </span>
  );
}
