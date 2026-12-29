import { useLayoutEffect, useRef } from "react";
import { sizedArtworkUrl } from "../lib/artworkSize";
import { resolveArtworkUrl } from "../lib/utils";

interface CoverImageProps extends Omit<React.ImgHTMLAttributes<HTMLImageElement>, "src" | "onError"> {
  /** Исходная ссылка из карточки трека, без resolveArtworkUrl. */
  url: string;
  onError?: () => void;
}

const resizeSubscribers = new Set<() => void>();
let resizeRafId: number | null = null;

function handleGlobalCoverResize() {
  if (resizeRafId !== null) return;
  resizeRafId = window.requestAnimationFrame(() => {
    resizeRafId = null;
    for (const cb of resizeSubscribers) cb();
  });
}

function subscribeCoverResize(cb: () => void): () => void {
  if (resizeSubscribers.size === 0) {
    window.addEventListener("resize", handleGlobalCoverResize, { passive: true });
  }
  resizeSubscribers.add(cb);
  return () => {
    resizeSubscribers.delete(cb);
    if (resizeSubscribers.size === 0) {
      window.removeEventListener("resize", handleGlobalCoverResize);
      if (resizeRafId !== null) {
        window.cancelAnimationFrame(resizeRafId);
        resizeRafId = null;
      }
    }
  };
}

/** Обложка, которая сама просит у площадки размер под своё место на экране. */
export function CoverImage({ url, onError, ...rest }: CoverImageProps) {
  const ref = useRef<HTMLImageElement>(null);
  const fullOnly = useRef<string | null>(null);

  useLayoutEffect(() => {
    const img = ref.current;
    if (!img) return;
    const full = resolveArtworkUrl(url);
    let shown = 0;
    const load = () => {
      const width = Math.max(img.offsetWidth, img.offsetHeight);
      // Место только растёт: на уменьшение окна новую картинку не качаем
      if (shown && width <= shown) return;
      // Пока место неизвестно (блок скрыт), берём исходную картинку
      shown = width || Infinity;
      const density = window.devicePixelRatio;
      const src = fullOnly.current === url ? full : resolveArtworkUrl(sizedArtworkUrl(url, width, density));
      if (src && img.src !== src) img.src = src;
    };
    load();
    return subscribeCoverResize(load);
  }, [url]);

  return (
    <img
      {...rest}
      ref={ref}
      onError={() => {
        const img = ref.current;
        const full = resolveArtworkUrl(url);
        // Нужного размера у площадки не нашлось: берём исходную картинку
        if (img && full && fullOnly.current !== url && img.src !== full) {
          fullOnly.current = url;
          img.src = full;
          return;
        }
        onError?.();
      }}
    />
  );
}
