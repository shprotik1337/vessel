import type { ThemeSlotProps } from "../../slots";

/** Нить над текстом: сколько строк песни уже прошло. */
export function LyricsHead({ line, total }: ThemeSlotProps["lyrics.head"]) {
  if (total === 0) return null;
  return <i className="oa-lyrics-thread" style={{ "--oa-done": line / total } as React.CSSProperties} />;
}
