import { useEffect, useRef } from "react";

/**
 * Главная: луна, перед ней собор, по бокам двое безликих, вороны и дым.
 * Слои расходятся вслед за указателем.
 */
export function Scene() {
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const node = ref.current;
    const page = node?.parentElement;
    if (!node || !page || window.matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    let frame = 0;
    const onMove = (e: PointerEvent) => {
      if (frame) return;
      frame = requestAnimationFrame(() => {
        frame = 0;
        const rect = node.getBoundingClientRect();
        if (e.clientY > rect.bottom) return;
        node.style.setProperty("--oa-x", ((e.clientX - rect.left) / rect.width - 0.5).toFixed(3));
        node.style.setProperty("--oa-y", ((e.clientY - rect.top) / rect.height - 0.5).toFixed(3));
      });
    };
    page.addEventListener("pointermove", onMove, { passive: true });
    return () => {
      cancelAnimationFrame(frame);
      page.removeEventListener("pointermove", onMove);
    };
  }, []);

  return (
    <div className="oa-scene" ref={ref} aria-hidden="true">
      <i className="oa-layer oa-layer-fog" />
      <i className="oa-layer oa-layer-moon" />
      <i className="oa-layer oa-layer-dom" />
      <i className="oa-layer oa-layer-crow oa-layer-crow-far" />
      <i className="oa-layer oa-layer-crow" />
      <i className="oa-layer oa-layer-smoke" />
      <i className="oa-layer oa-layer-monk" />
      <i className="oa-layer oa-layer-monk oa-layer-monk-right" />
      <i className="oa-layer oa-layer-smoke oa-layer-smoke-near" />
      <span className="oa-sign">Opium Archive</span>
    </div>
  );
}
