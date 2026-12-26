import { useSession } from "../../../store";
import { issueNumber, longDate, pad } from "../edition";
import { useToday } from "../../shared/useToday";

/** Шапка первой полосы: название, номер выпуска и дата. */
export function Masthead() {
  const { lang } = useSession();
  const today = useToday();

  return (
    <header className="ip-masthead">
      <div className="ip-masthead-name">The Daily Edition</div>
      <div className="ip-masthead-issue">
        {lang === "ru" ? "№" : "No."} {pad(issueNumber(today))} · {longDate(today, lang === "ru", true)}
      </div>
    </header>
  );
}
