import { pad, recordSide } from "../edition";

/** Табло студии и этикетка записи: номер в очереди и сторона пластинки. */
export function PlayerSignal({ playing, position }: { playing: boolean; position: number | null }) {
  return (
    <>
      <span className="ip-onair" data-live={playing || undefined}>
        {playing ? "On air" : "Off air"}
      </span>
      {position !== null && (
        <span className="ip-record">
          <span>Record No. {pad(position + 1, 2)}</span>
          <span>Side {recordSide(position)}</span>
        </span>
      )}
    </>
  );
}
