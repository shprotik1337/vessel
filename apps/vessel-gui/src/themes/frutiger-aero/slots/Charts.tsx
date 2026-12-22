import type { ThemeSlotProps } from "../../slots";
import { useSession } from "../../../store";

/** Чарты: огонёк и время последнего обновления, если оно известно. */
export function ChartsStatus({ updatedAtMs }: ThemeSlotProps["charts.masthead"]) {
  const { lang } = useSession();
  if (updatedAtMs <= 0) return null;
  const ru = lang === "ru";
  const time = new Date(updatedAtMs).toLocaleTimeString(ru ? "ru-RU" : "en-US", {
    hour: "2-digit",
    minute: "2-digit",
  });
  return (
    <span className="fa-charts-status">
      <i className="fa-led" data-on="" />
      {ru ? "Обновлено в" : "Updated at"} {time}
    </span>
  );
}

/** Сдвиг позиции: зелёная стрелка вверх, красная вниз. */
export function ChartEntryNote({ rankDelta }: ThemeSlotProps["charts.entry"]) {
  const { lang } = useSession();
  if (!rankDelta) return null;
  const ru = lang === "ru";
  const up = rankDelta > 0;
  const steps = Math.abs(rankDelta);
  return (
    <span
      className="fa-delta"
      data-up={up || undefined}
      title={ru ? `${up ? "Поднялся" : "Опустился"} на ${steps}` : `${up ? "Up" : "Down"} ${steps}`}
    >
      <svg width="8" height="8" viewBox="0 0 8 8" aria-hidden="true">
        <path d={up ? "M4 .6 7.6 7H.4Z" : "M4 7.4.4 1h7.2Z"} fill="currentColor" />
      </svg>
      {steps}
    </span>
  );
}
