import { useState } from "react";
import { useSession } from "../../../store";
import { STORAGE_KEYS } from "../../../lib/storageKeys";
import { pad } from "../edition";

const READING_KEY = STORAGE_KEYS.IP_READING_MODE;

function loadReading(): boolean {
  try {
    return localStorage.getItem(READING_KEY) === "1";
  } catch {
    return false;
  }
}

/** Шапка текста песни: счётчик строк и режим чтения (его включает CSS по aria-pressed). */
export function LyricsHead({ line, total }: { line: number; total: number }) {
  const { lang } = useSession();
  const ru = lang === "ru";
  const [reading, setReading] = useState(loadReading);

  const toggle = () => {
    setReading(!reading);
    try {
      localStorage.setItem(READING_KEY, reading ? "0" : "1");
    } catch {}
  };

  return (
    <header className="ip-lyrics-head">
      <span className="ip-lyrics-title">{ru ? "Текст песни" : "Lyrical transcription"}</span>
      {total > 0 && (
        <span className="ip-lyrics-count">
          {ru ? "Строка" : "Line"} {pad(line)} / {pad(total)}
        </span>
      )}
      <button
        type="button"
        className="ip-reading-toggle"
        aria-pressed={reading}
        onClick={toggle}
        title={ru ? "Режим чтения: только текст и обложка" : "Reading mode: lyrics and cover only"}
      >
        {ru ? "Чтение" : "Reading"}
      </button>
    </header>
  );
}
