import { useEffect, useState } from "react";
import { useSession } from "../../../store";
import { longDate } from "../../shared/text";
import { Clock } from "../components/Clock";

/** Текущее время с точностью до минуты. */
function useMinute(): Date {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const timer = window.setTimeout(() => setNow(new Date()), 60_000 - (Date.now() % 60_000) + 50);
    return () => window.clearTimeout(timer);
  }, [now]);
  return now;
}

function greeting(hour: number, ru: boolean): string {
  if (hour < 5) return ru ? "Доброй ночи" : "Good night";
  if (hour < 12) return ru ? "Доброе утро" : "Good morning";
  if (hour < 18) return ru ? "Добрый день" : "Good afternoon";
  return ru ? "Добрый вечер" : "Good evening";
}

/** Главная: приветствие, дата и часы. */
export function Welcome() {
  const { lang } = useSession();
  const ru = lang === "ru";
  const now = useMinute();

  return (
    <header className="fa-welcome">
      <Clock time={now} />
      <div>
        <strong>{greeting(now.getHours(), ru)}</strong>
        <span>{longDate(now, ru, true)}</span>
      </div>
    </header>
  );
}
