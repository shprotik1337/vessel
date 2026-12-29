import { useState, useEffect, useRef } from "react";
import { resolveArtworkUrl } from "../lib/utils";
import { CoverImage } from "./CoverImage";

// Доля цвета текста на фоне: заглушка светлая в светлых темах и тёмная в тёмных
const TONES = [15, 19, 13, 17, 12, 21].map(
  (percent) => `color-mix(in srgb, var(--text) ${percent}%, var(--app-bg))`,
);

export function tone(n: number): string {
  const index = ((n % TONES.length) + TONES.length) % TONES.length;
  return TONES[index];
}

// Глобальный реестр уже загруженных обложек (мгновенный показ без скелетона и без очереди)
// + мягкий ограничитель одновременных загрузок (6 параллельно), чтобы длинные списки
// не отправляли залп из 80+ запросов в сервер и YouTube/Deezer CDN.
const MAX_CONCURRENT_LOADS = 6;
const MAX_LOADED_CACHE = 2000;
const loadedArtworkUrls = new Set<string>();
let activeLoads = 0;
const pendingQueue: Array<() => void> = [];

function rememberLoadedUrl(url: string) {
  if (loadedArtworkUrls.size >= MAX_LOADED_CACHE) {
    const first = loadedArtworkUrls.values().next().value;
    if (first !== undefined) loadedArtworkUrls.delete(first);
  }
  loadedArtworkUrls.add(url);
}

function acquireArtworkSlot(onGranted: () => void): () => void {
  let cancelled = false;
  let granted = false;

  const grant = () => {
    if (cancelled) return;
    granted = true;
    activeLoads++;
    onGranted();
  };

  if (activeLoads < MAX_CONCURRENT_LOADS) {
    grant();
  } else {
    pendingQueue.push(grant);
  }

  return () => {
    if (cancelled) return;
    cancelled = true;
    if (granted) {
      granted = false;
      activeLoads = Math.max(0, activeLoads - 1);
      while (activeLoads < MAX_CONCURRENT_LOADS && pendingQueue.length > 0) {
        const next = pendingQueue.shift();
        if (next) next();
      }
    } else {
      const idx = pendingQueue.indexOf(grant);
      if (idx >= 0) pendingQueue.splice(idx, 1);
    }
  };
}

interface ArtworkProps {
  url: string | null | undefined;
  alt: string;
  size?: number;
  className?: string;
  seed?: number;
  square?: boolean;
  style?: React.CSSProperties;
  onClick?: (e: React.MouseEvent) => void;
  onPlayClick?: () => void;
  isPlaying?: boolean;
}

export function Artwork({
  url,
  alt,
  size,
  className,
  seed,
  square = true,
  style: extraStyle,
  onClick,
  onPlayClick,
  isPlaying = false,
}: ArtworkProps) {
  const containerRef = useRef<HTMLDivElement>(null);
  const releaseSlotRef = useRef<(() => void) | null>(null);
  const resolvedUrl = resolveArtworkUrl(url);
  const alreadyCached = Boolean(resolvedUrl && loadedArtworkUrls.has(resolvedUrl));

  const [hover, setHover] = useState(false);
  const [loadError, setLoadError] = useState(false);
  const [isLoaded, setIsLoaded] = useState(alreadyCached);
  const [inViewport, setInViewport] = useState(
    alreadyCached || typeof IntersectionObserver === "undefined",
  );
  const [canLoad, setCanLoad] = useState(alreadyCached);
  const showOverlay = onPlayClick && hover;

  const style: React.CSSProperties = {
    background: tone(seed ?? 0),
    position: "relative",
    ...(square ? { width: size, height: size } : {}),
    ...(onPlayClick ? { cursor: "pointer" } : {}),
    ...extraStyle,
  };

  useEffect(() => {
    const cached = Boolean(resolvedUrl && loadedArtworkUrls.has(resolvedUrl));
    setLoadError(false);
    setIsLoaded(cached);
    setCanLoad(cached);
    if (cached) {
      setInViewport(true);
    }
  }, [resolvedUrl]);

  // Ленивая активация по зоне видимости с упреждением 220px (плавный скролл без «стены»)
  useEffect(() => {
    if (!resolvedUrl || isLoaded || typeof IntersectionObserver === "undefined") {
      return;
    }
    const el = containerRef.current;
    if (!el) return;

    const observer = new IntersectionObserver(
      (entries) => {
        const entry = entries[0];
        if (!entry) return;
        setInViewport(entry.isIntersecting);
      },
      { rootMargin: "220px 0px" },
    );
    observer.observe(el);
    return () => observer.disconnect();
  }, [resolvedUrl, isLoaded]);

  // Запрос слота из очереди только когда элемент в зоне видимости (быстрый скролл не тратит сеть)
  useEffect(() => {
    if (!resolvedUrl || loadError || isLoaded) return;
    if (!inViewport) {
      releaseSlotRef.current?.();
      releaseSlotRef.current = null;
      return;
    }
    const release = acquireArtworkSlot(() => {
      setCanLoad(true);
    });
    releaseSlotRef.current = release;
    return () => {
      release();
      if (releaseSlotRef.current === release) {
        releaseSlotRef.current = null;
      }
    };
  }, [resolvedUrl, inViewport, loadError, isLoaded]);

  const handleLoad = () => {
    if (resolvedUrl) rememberLoadedUrl(resolvedUrl);
    setIsLoaded(true);
    releaseSlotRef.current?.();
    releaseSlotRef.current = null;
  };

  const handleError = () => {
    setLoadError(true);
    releaseSlotRef.current?.();
    releaseSlotRef.current = null;
  };

  const shouldRenderImg = Boolean(resolvedUrl && !loadError && canLoad);
  const showSkeleton = Boolean(resolvedUrl && !loadError && !isLoaded);

  return (
    <div
      ref={containerRef}
      className={className}
      style={style}
      aria-label={alt}
      onClick={(e) => {
        if (onPlayClick) {
          e.stopPropagation();
          onPlayClick();
        } else if (onClick) {
          onClick(e);
        }
      }}
      onMouseEnter={() => onPlayClick && setHover(true)}
      onMouseLeave={() => setHover(false)}
    >
      {resolvedUrl && !loadError ? (
        <div style={{ width: "100%", height: "100%", overflow: "hidden" }}>
          {showSkeleton && inViewport && (
            <div
              className="skel"
              aria-hidden="true"
              style={{
                position: "absolute",
                inset: 0,
                width: "100%",
                height: "100%",
                marginBottom: 0,
                borderRadius: 0,
              }}
            />
          )}
          {url && shouldRenderImg && (
            <CoverImage
              url={url}
              alt={alt}
              loading="lazy"
              decoding="async"
              onLoad={handleLoad}
              onError={handleError}
              style={{
                width: "100%",
                height: "100%",
                objectFit: "cover",
                display: "block",
                opacity: isLoaded ? 1 : 0,
                transition: "opacity .18s ease",
              }}
            />
          )}
        </div>
      ) : square ? null : (
        <span
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            height: "100%",
            fontSize: size ? size * 0.4 : 18,
            color: "var(--text3)",
            fontWeight: 600,
          }}
        >
          {alt.charAt(0).toUpperCase()}
        </span>
      )}
      {showOverlay && (
        <div
          style={{
            position: "absolute",
            inset: 0,
            background: "rgba(8,8,9,.45)",
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            cursor: "pointer",
          }}
          onClick={(e) => {
            e.stopPropagation();
            if (onPlayClick) onPlayClick();
          }}
        >
          <div
            style={{
              width: size ? Math.max(20, size * 0.4) : 28,
              height: size ? Math.max(20, size * 0.4) : 28,
              borderRadius: "50%",
              background: "#ffffff",
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
              color: "#0B0B0C",
              boxShadow: "0 2px 8px rgba(0, 0, 0, 0.35)",
            }}
          >
            {isPlaying ? (
              <span style={{ display: "flex", gap: 2 }}>
                <span style={{ width: 2, height: 10, background: "#0B0B0C", borderRadius: 1 }} />
                <span style={{ width: 2, height: 10, background: "#0B0B0C", borderRadius: 1 }} />
              </span>
            ) : (
              <span
                style={{
                  width: 0,
                  height: 0,
                  borderTop: "5px solid transparent",
                  borderBottom: "5px solid transparent",
                  borderLeft: "8px solid #0B0B0C",
                  marginLeft: 2,
                }}
              />
            )}
          </div>
        </div>
      )}
    </div>
  );
}
