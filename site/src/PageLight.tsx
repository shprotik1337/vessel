import { useEffect, useRef } from "react";
import { KawarpEngine } from "./kawarp";

/** Картинка мягкая и движется, полный размер холста ей не нужен. */
const SCALE = 0.75;

/** Фон всей страницы: обложка играющего трека течёт, как в полноэкранном плеере Vessel. */
export function PageLight({ cover }: { cover: string }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const engine = useRef<KawarpEngine | null>(null);

  useEffect(() => {
    const el = canvas.current;
    if (!el) return;
    const fit = () => {
      el.width = Math.max(1, Math.round(el.clientWidth * SCALE));
      el.height = Math.max(1, Math.round(el.clientHeight * SCALE));
    };
    fit();
    let made: KawarpEngine;
    try {
      made = new KawarpEngine(el);
    } catch {
      return; // Нет WebGL: остаётся цвет из .light
    }
    engine.current = made;
    const still = window.matchMedia("(prefers-reduced-motion: reduce)");
    const onStill = () => made.setMoving(!still.matches);
    const onHide = () => (document.hidden ? made.stop() : made.start());
    const onLost = (e: Event) => {
      e.preventDefault();
      made.handleContextLost();
    };
    const onRestored = () => made.handleContextRestored();
    onStill();
    const size = new ResizeObserver(() => {
      fit();
      made.resize();
    });
    size.observe(el);
    still.addEventListener("change", onStill);
    document.addEventListener("visibilitychange", onHide);
    el.addEventListener("webglcontextlost", onLost);
    el.addEventListener("webglcontextrestored", onRestored);
    return () => {
      size.disconnect();
      still.removeEventListener("change", onStill);
      document.removeEventListener("visibilitychange", onHide);
      el.removeEventListener("webglcontextlost", onLost);
      el.removeEventListener("webglcontextrestored", onRestored);
      made.dispose();
      engine.current = null;
    };
  }, []);

  useEffect(() => {
    void engine.current?.loadImage(cover);
  }, [cover]);

  return (
    <div className="light" aria-hidden="true">
      <canvas ref={canvas} />
    </div>
  );
}
