/**
 * Пока страница открывается впервые, React рисует её в низком приоритете, и любое срочное
 * обновление начинает эту работу заново. Позиция трека приходит 5 раз в секунду, поэтому
 * тяжёлая страница на слабом компьютере во время игры могла не открыться вовсе.
 * На это время полоса трека ждёт, а после открытия сразу встаёт на место.
 */
const MAX_HOLD_MS = 4000;

let opening = 0;
const listeners = new Set<() => void>();

export const isPageOpening = () => opening > 0;

export function onPageOpened(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** Возвращает функцию «страница открылась»; если её не позвать, пауза снимется сама. */
export function markPageOpening(): () => void {
  opening += 1;
  let active = true;
  const done = () => {
    if (!active) return;
    active = false;
    window.clearTimeout(timer);
    opening -= 1;
    if (opening === 0) for (const listener of [...listeners]) listener();
  };
  const timer = window.setTimeout(done, MAX_HOLD_MS);
  return done;
}
