import { useSession } from "../../../store";
import { pad, recordSide } from "../edition";

/** Табло студии и этикетка записи: номер в очереди и сторона пластинки. */
export function PlayerSignal({ playing, position }: { playing: boolean; position: number | null }) {
  const { lang } = useSession();
  const ru = lang === "ru";
  return (
    <>
      <span className="ip-onair" data-live={playing || undefined}>
        {playing ? (ru ? "В эфире" : "On air") : ru ? "Пауза" : "Off air"}
      </span>
      {position !== null && (
        <span className="ip-record">
          <span>{ru ? "Запись №" : "Record No."} {pad(position + 1, 2)}</span>
          <span>{ru ? "Сторона" : "Side"} {recordSide(position)}</span>
        </span>
      )}
    </>
  );
}
