import type { CSSProperties } from "react";
import type { ThemeSlotProps } from "../../slots";

/** Клеток не больше, чем помещается в узкой колонке. */
const MAX_CELLS = 48;

/** Сколько строк песни пройдено: клетки и счёт. */
export function LyricsHead({ line, total }: ThemeSlotProps["lyrics.head"]) {
  if (total === 0) return null;
  const cells = Math.min(total, MAX_CELLS);
  return (
    <div className="dr-lyrics-head" aria-hidden="true">
      <i
        className="dr-cells"
        style={{ "--dr-n": cells, "--dr-lit": Math.ceil((line / total) * cells) / cells } as CSSProperties}
      />
      {line} / {total}
    </div>
  );
}
