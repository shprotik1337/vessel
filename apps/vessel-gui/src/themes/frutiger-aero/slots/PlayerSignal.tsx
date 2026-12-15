import type { ThemeSlotProps } from "../../slots";

/** Знак воспроизведения: столбики движутся, пока идёт музыка. Уровень звука не показывает. */
export function PlayerSignal({ playing }: ThemeSlotProps["player.signal"]) {
  return (
    <span className="fa-signal" data-live={playing || undefined} aria-hidden="true">
      <i />
      <i />
      <i />
      <i />
      <i />
    </span>
  );
}
