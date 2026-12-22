import { useSession } from "../../../store";
import type { ThemeSlotProps } from "../../slots";

/** Шапка текста песни: сколько строк уже спето. */
export function LyricsHead({ line, total }: ThemeSlotProps["lyrics.head"]) {
  const { lang } = useSession();
  return (
    <header className="fa-lyrics-head">
      <span>{lang === "ru" ? "Текст песни" : "Lyrics"}</span>
      {total > 0 && (
        <>
          <span className="fa-lyrics-progress">
            <i style={{ transform: `scaleX(${line / total})` }} />
          </span>
          <span className="fa-lyrics-count">
            {line} / {total}
          </span>
        </>
      )}
    </header>
  );
}
