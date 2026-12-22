import { useSession } from "../../../store";
import type { ThemeSlotProps } from "../../slots";

/** Время последнего обновления чартов. */
export function ChartsHead({ updatedAtMs }: ThemeSlotProps["charts.masthead"]) {
  const { lang } = useSession();
  if (updatedAtMs <= 0) return null;
  const ru = lang === "ru";
  const time = new Date(updatedAtMs).toLocaleTimeString(ru ? "ru-RU" : "en-US", { hour: "2-digit", minute: "2-digit" });
  return (
    <small className="dr-charts-time">
      {ru ? "Обновлено в" : "Updated at"} {time}
    </small>
  );
}

/** Первое место — «Избранный», у остальных сдвиг позиции. */
export function ChartEntry({ rank, rankDelta }: ThemeSlotProps["charts.entry"]) {
  const { lang } = useSession();
  const ru = lang === "ru";
  const steps = Math.abs(rankDelta ?? 0);
  const up = (rankDelta ?? 0) > 0;
  if (rank !== 1 && !steps) return null;
  return (
    <span className="dr-entry">
      {rank === 1 && <b>{ru ? "Избранный" : "The One"}</b>}
      {steps > 0 && (
        <span
          data-up={up || undefined}
          title={ru ? `${up ? "Поднялся" : "Опустился"} на ${steps}` : `${up ? "Up" : "Down"} ${steps}`}
        >
          {up ? "▲" : "▼"}
          {steps}
        </span>
      )}
    </span>
  );
}
