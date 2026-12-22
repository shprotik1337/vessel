import { useSession } from "../../../store";
import type { EditionInfo } from "../../slots";
import { catalogueNumber, editionNumber, issueNumber, longDate, minuteCount, recordCount } from "../edition";
import { useToday } from "../../shared/useToday";

/** С этой длины название набирается мельче, чтобы не занимать весь экран. */
const LONG_TITLE = 26;

const SERIES: Record<EditionInfo["kind"], string> = {
  playlist: "Record editions",
  album: "Archival release",
  favorites: "Personal collection",
  downloads: "Offline archive",
  local: "Private records",
  recent: "Listening log",
  mix: "Daily selection",
};

function serial(kind: EditionInfo["kind"], id: string, today: Date, ru: boolean): string {
  switch (kind) {
    case "playlist":
      return `Edition No. ${editionNumber(id)}`;
    case "album":
      return `Cat. No. ${catalogueNumber(id)}`;
    case "favorites":
      return "Volume I";
    case "downloads":
      return "Volume II";
    case "local":
      return "Volume III";
    case "recent":
      return longDate(today, ru);
    case "mix":
      return `Issue No. ${issueNumber(today)}`;
  }
}

/** Колонтитул издания и выходные данные под названием. */
export function EditionHead({
  kind,
  id,
  title,
  tracks,
  description,
  createdAtMs,
  updatedAtMs,
}: EditionInfo) {
  const { lang } = useSession();
  const ru = lang === "ru";
  const today = useToday();

  const minutes = Math.round(tracks.reduce((sum, track) => sum + (track.duration_ms ?? 0), 0) / 60_000);
  const dates = [
    createdAtMs ? `${ru ? "Составлено" : "Compiled"} ${longDate(createdAtMs, ru)}` : null,
    updatedAtMs && createdAtMs && longDate(updatedAtMs, ru) !== longDate(createdAtMs, ru)
      ? `${ru ? "последняя правка" : "revised"} ${longDate(updatedAtMs, ru)}`
      : null,
  ].filter(Boolean);

  return (
    <>
      <div className="ip-folio" data-kind={kind} data-long={title.length > LONG_TITLE || undefined}>
        <span>{SERIES[kind]}</span>
        <span>{serial(kind, id, today, ru)}</span>
      </div>
      <div className="ip-colophon">
        <strong>
          {recordCount(tracks.length, ru)}
          {minutes > 0 && ` — ${minuteCount(minutes, ru)}`}
        </strong>
        {kind === "playlist" && description?.trim() && <p>{description}</p>}
        {dates.length > 0 && <small>{dates.join(", ")}</small>}
      </div>
    </>
  );
}
