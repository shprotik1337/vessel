/** Круги света, которые расходятся по дождю. Координаты — в точках окна. */
export interface Ripple {
  x: number;
  y: number;
  tint: "green" | "red" | "blue";
}

const listeners = new Set<(ripple: Ripple) => void>();

export function sendRipple(ripple: Ripple): void {
  for (const listener of listeners) listener(ripple);
}

export function onRipple(listener: (ripple: Ripple) => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}
