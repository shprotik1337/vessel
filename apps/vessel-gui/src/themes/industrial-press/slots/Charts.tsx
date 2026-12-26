import { useSession } from "../../../store";
import { issueNumber, longDate, pad } from "../edition";
import { useToday } from "../../shared/useToday";

/** Шапка «Музыкальной прессы»: выпуск, дата и время последнего обновления чартов. */
export function ChartsMasthead({ updatedAtMs }: { updatedAtMs: number }) {
  const { lang } = useSession();
  const ru = lang === "ru";
  const today = useToday();
  const updated =
    updatedAtMs > 0
      ? new Date(updatedAtMs).toLocaleTimeString(ru ? "ru-RU" : "en-US", {
          hour: "2-digit",
          minute: "2-digit",
        })
      : null;

  return (
    <div className="ip-press-masthead">
      <div className="ip-press-line">
        <span>{ru ? "№" : "No."} {pad(issueNumber(today))}</span>
        <span>{longDate(today, ru)}</span>
        <span>
          {updated
            ? `${ru ? "Обновлено в" : "Updated at"} ${updated}`
            : ru ? "Популярное в Vessel" : "Popular on Vessel"}
        </span>
      </div>
      <div className="ip-press-name">{ru ? "Музыкальная пресса" : "The Music Press"}</div>
    </div>
  );
}

function compact(count: number, ru: boolean): string {
  const trim = (v: number) => v.toFixed(1).replace(/\.0$/, "").replace(".", ru ? "," : ".");
  if (count >= 1_000_000) return ru ? `${trim(count / 1_000_000)} млн` : `${trim(count / 1_000_000)}M`;
  if (count >= 1_000) return ru ? `${trim(count / 1_000)} тыс.` : `${trim(count / 1_000)}K`;
  return String(Math.max(0, Math.floor(count)));
}

/** Прослушивания и сдвиг позиции — те же числа, что пришли с сервера. */
export function ChartEntryNote({
  rankDelta,
  playCount,
}: {
  rank: number;
  rankDelta?: number | null;
  playCount: number;
}) {
  const { lang } = useSession();
  const ru = lang === "ru";
  const plays = compact(playCount, ru);
  const up = (rankDelta ?? 0) > 0;

  return (
    <div className="ip-chart-note">
      {rankDelta ? (
        <span
          className={up ? "ip-chart-delta up" : "ip-chart-delta"}
          title={
            ru
              ? `${up ? "Поднялся" : "Опустился"} на ${Math.abs(rankDelta)}`
              : `${up ? "Up" : "Down"} ${Math.abs(rankDelta)}`
          }
        >
          {up ? "▲" : "▼"} {Math.abs(rankDelta)}
        </span>
      ) : null}
      <span
        className="ip-chart-plays"
        title={ru ? `Прослушиваний: ${playCount}` : `${playCount} plays`}
      >
        {plays}
      </span>
    </div>
  );
}
