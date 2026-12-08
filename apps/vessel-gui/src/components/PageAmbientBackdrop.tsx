import { useEffect, useState, useRef, memo } from "react";
import { createPortal } from "react-dom";
import { useCustomization } from "../customization/CustomizationContext";
import { isLightColor } from "../customization/colorUtils";
import { resolveArtworkUrl } from "../lib/utils";

export const LIBRARY_AMBIENT_SVG = `data:image/svg+xml;utf8,${encodeURIComponent(
  `<svg width="1000" height="1000" viewBox="0 0 1000 1000" fill="none" xmlns="http://www.w3.org/2000/svg">
    <rect width="1000" height="1000" fill="#0b1536"/>
    <circle cx="240" cy="220" r="380" fill="#2563eb" fill-opacity="0.72"/>
    <circle cx="720" cy="240" r="390" fill="#4f46e5" fill-opacity="0.62"/>
    <circle cx="480" cy="540" r="360" fill="#1d4ed8" fill-opacity="0.58"/>
  </svg>`
)}`;

interface PageAmbientBackdropProps {
  url?: string | null;
  fallbackClass?: string;
  fallbackColors?: [string, string] | null;
  className?: string;
  disableInLight?: boolean;
}

interface Layer {
  id: number;
  src: string | null;
  isTheme?: boolean;
  isLibraryFallback?: boolean;
  palette?: [string, string] | null;
}

const FADE_MS = 380;
let nextLayerId = 1;

export const PageAmbientBackdrop = memo(function PageAmbientBackdrop({
  url,
  fallbackClass,
  fallbackColors = null,
  className,
  disableInLight = false,
}: PageAmbientBackdropProps) {
  const { config } = useCustomization();
  const [mounted, setMounted] = useState(false);

  const hasWallpaper = Boolean(config.theme?.wallpaperData);
  const isLightTheme = isLightColor(config.theme?.appBgColor || "#000000");
  const ambientMode = config.theme?.ambientMode ?? "dynamic";
  const isOff = hasWallpaper || ambientMode === "off" || (disableInLight && isLightTheme);
  const isTheme = ambientMode === "theme";

  const isLibraryFallback =
    !isTheme && !url && !isLightTheme && fallbackClass === "page-ambient-glow-fav";
  const effectiveSrc = isTheme ? null : (resolveArtworkUrl(url) ?? null);
  const paletteKey = !isTheme && !effectiveSrc && !isLibraryFallback && fallbackColors
    ? `${fallbackColors[0]}|${fallbackColors[1]}`
    : "";

  const [layers, setLayers] = useState<Layer[]>(() =>
    isOff
      ? []
      : [{ id: nextLayerId++, src: effectiveSrc, isTheme, isLibraryFallback, palette: paletteKey ? fallbackColors : null }]
  );
  const [visibleId, setVisibleId] = useState<number | null>(layers[0]?.id ?? null);
  const cleanupTimerRef = useRef<number | null>(null);

  useEffect(() => {
    setMounted(true);
  }, []);

  useEffect(() => {
    if (isOff) {
      setVisibleId(null);
      if (cleanupTimerRef.current) clearTimeout(cleanupTimerRef.current);
      cleanupTimerRef.current = window.setTimeout(() => {
        cleanupTimerRef.current = null;
        setLayers([]);
      }, FADE_MS + 50);
      return;
    }

    const current = layers[layers.length - 1];
    const currentPaletteKey = current?.palette
      ? `${current.palette[0]}|${current.palette[1]}`
      : "";
    if (
      current &&
      current.src === effectiveSrc &&
      current.isTheme === isTheme &&
      Boolean(current.isLibraryFallback) === isLibraryFallback &&
      currentPaletteKey === paletteKey
    ) {
      setVisibleId(current.id);
      return;
    }

    const newLayer: Layer = {
      id: nextLayerId++,
      src: effectiveSrc,
      isTheme,
      isLibraryFallback,
      palette: paletteKey ? fallbackColors : null,
    };

    setLayers((prev) => [...prev.slice(-1), newLayer]);
    setVisibleId(newLayer.id);

    if (cleanupTimerRef.current) clearTimeout(cleanupTimerRef.current);
    cleanupTimerRef.current = window.setTimeout(() => {
      cleanupTimerRef.current = null;
      setLayers([newLayer]);
    }, FADE_MS + 50);

    return () => {
      if (cleanupTimerRef.current) clearTimeout(cleanupTimerRef.current);
    };
  }, [effectiveSrc, isOff, isTheme, isLibraryFallback, paletteKey]);

  if (!mounted || typeof document === "undefined" || isOff) return null;
  const container = document.getElementById("vessel-glow-root");
  if (!container) return null;

  const containerClasses = [
    "page-ambient-container",
    isLibraryFallback ? "page-ambient-library" : "",
    className || "",
  ]
    .filter(Boolean)
    .join(" ");

  return createPortal(
    <div className={containerClasses} aria-hidden="true">
      <div className="page-ambient-mask-area">
        {layers.map((layer) => {
          const isVisible = visibleId === layer.id;
          if (layer.isTheme) {
            return (
              <div
                key={layer.id}
                className="page-ambient-layer-theme"
                style={{
                  opacity: isVisible ? (isLightTheme ? 0.3 : 0.48) : 0,
                  transition: `opacity ${FADE_MS}ms ease-out`,
                }}
              />
            );
          }
          if (layer.isLibraryFallback) {
            return (
              <div
                key={layer.id}
                className={`page-ambient-layer-palette ${isVisible ? "visible" : ""}`}
                style={{
                  background:
                    "radial-gradient(circle 380px at 24% 22%, rgba(37, 99, 235, 0.72) 0%, transparent 72%), radial-gradient(circle 390px at 72% 24%, rgba(79, 70, 229, 0.62) 0%, transparent 72%), radial-gradient(circle 360px at 48% 54%, rgba(29, 78, 216, 0.58) 0%, transparent 72%), #0b1536",
                  opacity: isVisible ? (isLightTheme ? 0.34 : 0.6) : 0,
                  transition: `opacity ${FADE_MS}ms ease-out`,
                }}
              />
            );
          }
          if (layer.src) {
            const safeSrc = resolveArtworkUrl(layer.src);
            if (!safeSrc) return null;
            return (
              <img
                key={layer.id}
                src={safeSrc}
                alt=""
                draggable={false}
                decoding="async"
                className={`page-ambient-layer-img ${isVisible ? "visible" : ""}`}
                style={{
                  opacity: isVisible ? (isLightTheme ? 0.34 : 0.6) : 0,
                  transition: `opacity ${FADE_MS}ms ease-out`,
                }}
              />
            );
          }
          if (layer.palette) {
            const [c1, c2] = layer.palette;
            return (
              <div
                key={layer.id}
                className="page-ambient-layer-palette"
                style={{
                  background: `radial-gradient(ellipse 62% 88% at 64% 24%, rgba(${c1}, ${isLightTheme ? 0.28 : 0.46}) 0%, transparent 72%), radial-gradient(ellipse 54% 76% at 24% 18%, rgba(${c2}, ${isLightTheme ? 0.2 : 0.34}) 0%, transparent 74%)`,
                  opacity: isVisible ? 1 : 0,
                  transition: `opacity ${FADE_MS}ms ease-out`,
                }}
              />
            );
          }
          return null;
        })}
        <div className="page-ambient-scrim" />
        <div className="page-ambient-grain" />
      </div>
    </div>,
    container
  );
});
