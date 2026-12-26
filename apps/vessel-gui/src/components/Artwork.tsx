import { useState, useEffect } from "react";
import { resolveArtworkUrl } from "../lib/utils";

// Доля цвета текста на фоне: заглушка светлая в светлых темах и тёмная в тёмных
const TONES = [15, 19, 13, 17, 12, 21].map(
  (percent) => `color-mix(in srgb, var(--text) ${percent}%, var(--app-bg))`,
);

export function tone(n: number): string {
  const index = ((n % TONES.length) + TONES.length) % TONES.length;
  return TONES[index];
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
  const [hover, setHover] = useState(false);
  const [loadError, setLoadError] = useState(false);
  const showOverlay = onPlayClick && hover;

  const style: React.CSSProperties = {
    background: tone(seed ?? 0),
    position: "relative",
    ...(square ? { width: size, height: size } : {}),
    ...(onPlayClick ? { cursor: "pointer" } : {}),
    ...extraStyle,
  };

  const resolvedUrl = resolveArtworkUrl(url);

  useEffect(() => {
    setLoadError(false);
  }, [resolvedUrl]);

  const img = resolvedUrl && !loadError ? (
    <img
      src={resolvedUrl}
      alt={alt}
      loading="lazy"
      decoding="async"
      onError={() => setLoadError(true)}
      style={{ width: "100%", height: "100%", objectFit: "cover", display: "block" }}
    />
  ) : null;

  return (
    <div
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
      {img ? (
        <div style={{ width: "100%", height: "100%", overflow: "hidden" }}>{img}</div>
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