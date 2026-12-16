import { useMemo, type CSSProperties } from "react";
import { RainCanvas } from "./RainCanvas";

/** Шаг букв и промежуток между словами в единицах рисунка. */
const STEP = 100;
const GAP = 60;
const HEIGHT = 250;
const BASELINE = 122;
const TOP = 16;

const widthOf = (text: string) => [...text].reduce((sum, letter) => sum + (letter === " " ? GAP : STEP), 0);

/**
 * Буквы стоят через равный шаг, поэтому строка симметрична при любом шрифте. Под каждой
 * тянется её же вытянутая копия: по ней код стекает вниз.
 */
function letters(text: string, fill: string, tail: string): string {
  const glyphs = [...text.toUpperCase()]
    .map((letter, i) => `<text x="${widthOf(text.slice(0, i)) + STEP / 2}" y="${BASELINE}">${letter.trim()}</text>`)
    .join("");
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${widthOf(text)} ${HEIGHT}">` +
    `<defs><linearGradient id="t" gradientUnits="userSpaceOnUse" x1="0" y1="${TOP + 30}" x2="0" y2="${BASELINE}">` +
    `<stop stop-color="${tail}"/><stop offset="1" stop-color="${tail}" stop-opacity="0"/></linearGradient>` +
    `<linearGradient id="f" gradientUnits="userSpaceOnUse" x1="0" y1="${TOP}" x2="0" y2="${BASELINE}">${fill}</linearGradient></defs>` +
    `<g font-family="Cascadia Mono, Cascadia Code, Consolas, Menlo, monospace" font-size="152" font-weight="700" text-anchor="middle">` +
    `<g fill="url(#t)" transform="matrix(1 0 0 2.2 0 ${TOP * -1.2})">${glyphs}</g><g fill="url(#f)">${glyphs}</g></g></svg>`;
  return `url("data:image/svg+xml,${encodeURIComponent(svg)}")`;
}

/** Название, сложенное из живого кода: дождь начинается в буквах и стекает с них. */
export function CodeTitle({ text, speed }: { text: string; speed: number }) {
  const style = useMemo(
    () =>
      ({
        "--dr-letters": letters(text, '<stop stop-color="#000"/>', "#000"),
        "--dr-letters-lit": letters(
          text,
          '<stop stop-color="#d6ffe2"/><stop offset="0.35" stop-color="#5dff97"/><stop offset="0.7" stop-color="#1fdc60"/><stop offset="1" stop-color="#0c8a3a"/>',
          "#0b5a27",
        ),
        "--dr-letters-ratio": widthOf(text) / HEIGHT,
      }) as CSSProperties,
    [text],
  );

  return (
    <div className="dr-title" style={style} aria-hidden="true">
      <RainCanvas className="dr-title-code" cell={12} density={2.4} floor={0.3} speed={speed} />
    </div>
  );
}
