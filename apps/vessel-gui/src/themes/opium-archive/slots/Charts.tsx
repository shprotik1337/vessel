import { useSession } from "../../../store";
import type { ThemeSlotProps } from "../../slots";

/** Время последнего обновления чартов. */
export function ChartsHead({ updatedAtMs }: ThemeSlotProps["charts.masthead"]) {
  const { lang } = useSession();
  if (updatedAtMs <= 0) return null;
  const ru = lang === "ru";
  const time = new Date(updatedAtMs).toLocaleTimeString(ru ? "ru-RU" : "en-US", { hour: "2-digit", minute: "2-digit" });
  return <small className="oa-charts-time">{ru ? "Обновлено в" : "Updated at"} {time}</small>;
}

/** Сдвиг позиции: заполненный треугольник вверх, контурный вниз. */
export function ChartDelta({ rankDelta }: ThemeSlotProps["charts.entry"]) {
  const { lang } = useSession();
  if (!rankDelta) return null;
  const ru = lang === "ru";
  const up = rankDelta > 0;
  const steps = Math.abs(rankDelta);
  return (
    <span
      className="oa-delta"
      data-up={up || undefined}
      title={ru ? `${up ? "Поднялся" : "Опустился"} на ${steps}` : `${up ? "Up" : "Down"} ${steps}`}
    >
      <svg viewBox="0 0 9 9" aria-hidden="true">
        <path d={up ? "M4.5 1 8.2 8H.8Z" : "M4.5 8 .8 1h7.4Z"} />
      </svg>
      {steps}
    </span>
  );
}
