import { useEffect, useRef } from "react";
import { createRain, type Rain, type RainOptions } from "../rain";
import { onRipple } from "../ripple";

interface Props extends RainOptions {
  className: string;
  speed: number;
}

/** Холст с дождём. Круги света приходят сюда через ripple.ts. */
export function RainCanvas({ className, cell, density, floor, speed }: Props) {
  const ref = useRef<HTMLCanvasElement>(null);
  const rain = useRef<Rain | null>(null);
  const first = useRef(density);

  useEffect(() => {
    const canvas = ref.current!;
    const live = createRain(canvas, { cell, density: first.current, floor });
    rain.current = live;
    const offRipple = onRipple(({ x, y, tint }) => {
      const rect = canvas.getBoundingClientRect();
      live.ripple(x - rect.left, y - rect.top, tint);
    });

    return () => {
      offRipple();
      live.destroy();
    };
  }, [cell, floor]);

  // Стоит после создания холста: новому дождю тоже нужны текущие скорость и густота
  useEffect(() => {
    rain.current?.setSpeed(speed);
    rain.current?.setDensity(density);
  }, [speed, cell, density, floor]);

  return <canvas ref={ref} className={className} aria-hidden="true" />;
}
