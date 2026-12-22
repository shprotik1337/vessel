import { useLayoutEffect } from "react";
import { usePlaybackState } from "../../../store";

/** Грубая печать — для крупных надписей и плашек, тонкая — для мелкого текста. ink: больше — меньше пропусков. */
const PRINTS = [
  { name: "rough", tear: 3.6, grain: 0.055, ink: 6.9 },
  { name: "fine", tear: 1.5, grain: 0.07, ink: 7.7 },
];

/**
 * Стена под афишами: копировальная чернота, грязь поверх окна и фильтры печати.
 * Пока играет музыка, у корня стоит data-ip-live — по нему покачиваются вырезки и плывёт пыль.
 */
export function Wall() {
  const { player } = usePlaybackState();
  const playing = player?.status === "playing";

  useLayoutEffect(() => {
    const root = document.documentElement;
    root.toggleAttribute("data-ip-live", playing);
    return () => root.removeAttribute("data-ip-live");
  }, [playing]);

  return (
    <>
      <div className="ip-wall" aria-hidden="true" />
      <div className="ip-dust" aria-hidden="true">
        <i />
      </div>
      <svg className="ip-filters" width="0" height="0" aria-hidden="true" focusable="false">
        <defs>
          {PRINTS.map(({ name, tear, grain, ink }) => (
            <filter key={name} id={`ip-${name}`} x="-4%" y="-12%" width="108%" height="124%">
              {/* Рваный край */}
              <feTurbulence type="fractalNoise" baseFrequency={grain} numOctaves="2" seed="4" result="edge" />
              <feDisplacementMap in="SourceGraphic" in2="edge" scale={tear} xChannelSelector="R" yChannelSelector="G" result="torn" />
              {/* Непропечатанные места */}
              <feTurbulence type="fractalNoise" baseFrequency="0.5" numOctaves="2" seed="44" />
              <feColorMatrix values={`0 0 0 0 0  0 0 0 0 0  0 0 0 0 0  -9 0 0 0 ${ink}`} result="holes" />
              <feComposite in="torn" in2="holes" operator="in" />
            </filter>
          ))}
        </defs>
      </svg>
    </>
  );
}
