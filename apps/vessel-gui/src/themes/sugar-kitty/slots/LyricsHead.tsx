import type { ThemeSlotProps } from "../../slots";

/** Ленточка над текстом: бантик едет по ней вместе с песней. */
export function LyricsHead({ line, total }: ThemeSlotProps["lyrics.head"]) {
  if (total === 0) return null;
  return <i className="sk-lyrics-ribbon" style={{ "--sk-done": line / total } as React.CSSProperties} />;
}
