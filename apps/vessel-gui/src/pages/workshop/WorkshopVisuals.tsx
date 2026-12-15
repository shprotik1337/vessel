import { useId, useMemo, useState } from "react";
import type { WorkshopItem } from "../../api/commands/workshop";
import { workshopMediaUrl } from "../../api/commands/workshop";
import {
  EQ_FREQ_MAX,
  EQ_FREQ_MIN,
} from "../../components/player/equalizerData";
import {
  equalizerResponseDb,
  type EqBand,
} from "../../components/player/equalizerResponse";
import { extractEqBandsFromPayload } from "./workshopApply";
import styles from "./Workshop.module.css";

interface WorkshopMediaPreviewProps {
  item: WorkshopItem;
  showKindBadge?: boolean;
  lang: "ru" | "en";
}

const SAMPLE_RATE = 48000;
const AXIS_DB = 15;
const OCTAVES = Math.log2(EQ_FREQ_MAX / EQ_FREQ_MIN);
const GRID_DB = [12, 6, 0, -6, -12];
const EQ_SLIDE_TOKEN = "__eq_curve__";

const FULL_SAMPLES = Array.from(
  { length: 96 },
  (_, i) => EQ_FREQ_MIN * Math.pow(2, (i / 95) * OCTAVES),
);
const COMPACT_SAMPLES = Array.from(
  { length: 44 },
  (_, i) => EQ_FREQ_MIN * Math.pow(2, (i / 43) * OCTAVES),
);

export function EqResponseSvg({
  bands,
  compact = false,
}: {
  bands: EqBand[];
  compact?: boolean;
}) {
  const uid = useId().replace(/:/g, "");
  const gradId = `wsEqGrad_${uid}`;
  const clipId = `wsEqClip_${uid}`;

  const width = compact ? 84 : 320;
  const height = compact ? 48 : 168;
  const padX = compact ? 6 : 16;
  const padY = compact ? 5 : 14;
  const plotW = width - padX * 2;
  const plotH = height - padY * 2;

  const freqToX = (hz: number) => {
    const clamped = Math.max(EQ_FREQ_MIN, Math.min(EQ_FREQ_MAX, hz));
    return padX + (Math.log2(clamped / EQ_FREQ_MIN) / OCTAVES) * plotW;
  };
  const dbToY = (db: number) => {
    const clamped = Math.max(-AXIS_DB, Math.min(AXIS_DB, db));
    return padY + ((AXIS_DB - clamped) / (2 * AXIS_DB)) * plotH;
  };

  const samples = compact ? COMPACT_SAMPLES : FULL_SAMPLES;

  const { linePath, areaPath, dots } = useMemo(() => {
    const response = equalizerResponseDb(bands, SAMPLE_RATE, samples);
    const y0 = dbToY(0);
    const lp = response
      .map((db, i) => {
        const x = padX + (i / (response.length - 1)) * plotW;
        return `${i === 0 ? "M" : "L"}${x.toFixed(1)} ${dbToY(db).toFixed(2)}`;
      })
      .join(" ");
    const ap = `${lp} L${(padX + plotW).toFixed(1)} ${y0.toFixed(2)} L${padX.toFixed(1)} ${y0.toFixed(2)} Z`;
    const bandDots = bands.map((b) => ({
      x: freqToX(b.frequency),
      y: dbToY(b.gainDb),
      idle: Math.abs(b.gainDb) < 0.05,
    }));
    return { linePath: lp, areaPath: ap, dots: bandDots };
  }, [bands, samples, padX, padY, plotW, plotH]);

  const y0 = dbToY(0);

  const svg = (
    <svg
      viewBox={`0 0 ${width} ${height}`}
      width="100%"
      height="100%"
      preserveAspectRatio="xMidYMid meet"
      aria-hidden="true"
    >
      <defs>
        <linearGradient id={gradId} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="var(--accent)" stopOpacity="0.34" />
          <stop offset="50%" stopColor="var(--accent)" stopOpacity="0.10" />
          <stop offset="100%" stopColor="var(--accent)" stopOpacity="0.28" />
        </linearGradient>
        <clipPath id={clipId}>
          <rect x={padX} y={padY} width={plotW} height={plotH} />
        </clipPath>
      </defs>

      {!compact &&
        GRID_DB.map((db) => (
          <line
            key={db}
            x1={padX}
            x2={padX + plotW}
            y1={dbToY(db)}
            y2={dbToY(db)}
            stroke="var(--border)"
            strokeOpacity={db === 0 ? 0.65 : 0.28}
            strokeDasharray={db === 0 ? undefined : "3 3"}
            strokeWidth={db === 0 ? 1 : 0.8}
          />
        ))}

      {compact && (
        <line
          x1={padX}
          x2={padX + plotW}
          y1={y0}
          y2={y0}
          stroke="var(--border)"
          strokeOpacity="0.55"
          strokeWidth="0.9"
        />
      )}

      <g clipPath={`url(#${clipId})`}>
        <path d={areaPath} fill={`url(#${gradId})`} />
        <path
          d={linePath}
          fill="none"
          stroke="var(--accent)"
          strokeWidth={compact ? 1.7 : 2.3}
          strokeLinecap="round"
          strokeLinejoin="round"
        />
      </g>

      {dots.map((pt, idx) => (
        <circle
          key={idx}
          cx={pt.x}
          cy={pt.y}
          r={compact ? (pt.idle ? 1.45 : 2.15) : (pt.idle ? 3.4 : 4.6)}
          fill={pt.idle ? "var(--sett-surface-hover)" : "var(--accent)"}
          stroke={pt.idle ? "var(--text3)" : "var(--sett-card-bg)"}
          strokeWidth={compact ? (pt.idle ? 0.6 : 0.7) : 1.2}
        />
      ))}
    </svg>
  );

  if (compact) {
    return <div className={styles.eqVisualCompact}>{svg}</div>;
  }

  return <div className={styles.eqVisual}>{svg}</div>;
}

export function WorkshopMediaPreview({
  item,
  showKindBadge = false,
  lang,
}: WorkshopMediaPreviewProps) {
  const [slideIdx, setSlideIdx] = useState(0);
  const [imgFailed, setImgFailed] = useState<Record<string, boolean>>({});

  const eqBands = useMemo(
    () => (item.kind === "equalizer" ? (extractEqBandsFromPayload(item.payload)?.bands ?? null) : null),
    [item.kind, item.payload],
  );

  const slides: string[] = useMemo(() => {
    const rawImages =
      item.preview_media_ids.length > 0
        ? item.preview_media_ids
        : item.wallpaper_media_id
          ? [item.wallpaper_media_id]
          : [];
    const validImages = rawImages.filter((mid) => !imgFailed[mid]);
    if (item.kind === "equalizer") {
      return [...validImages, EQ_SLIDE_TOKEN];
    }
    return validImages;
  }, [item.kind, item.preview_media_ids, item.wallpaper_media_id, imgFailed]);

  const safeIdx = slideIdx < slides.length ? slideIdx : 0;
  const activeSlide = slides[safeIdx];

  const kindLabel =
    item.kind === "preset"
      ? (lang === "ru" ? "Пресет" : "Preset")
      : item.kind === "wallpaper"
        ? (lang === "ru" ? "Фон" : "Wallpaper")
        : (lang === "ru" ? "Эквалайзер" : "Equalizer");

  const renderPresetFallback = () => {
    const cust = (item.payload?.customization ?? item.payload) as Record<string, unknown> | undefined;
    const theme = (cust?.theme ?? {}) as Record<string, unknown>;
    const bg = typeof theme.appBgColor === "string" ? theme.appBgColor : "#121216";
    const card = typeof theme.cardBgColor === "string" ? theme.cardBgColor : "#1e1e26";
    const accent = typeof theme.accentColor === "string" ? theme.accentColor : "#7c5cff";
    const text = typeof theme.textColor === "string" ? theme.textColor : "#ffffff";

    return (
      <div
        className={styles.presetVisual}
        style={{
          background: `linear-gradient(135deg, ${bg} 0%, ${card} 100%)`,
          color: text,
        }}
      >
        <div style={{ fontSize: 13, fontWeight: 700, opacity: 0.9 }}>{item.title}</div>
        <div className={styles.presetSwatches}>
          <span className={styles.swatch} style={{ background: bg }} />
          <span className={styles.swatch} style={{ background: card }} />
          <span className={styles.swatch} style={{ background: accent }} />
          <span className={styles.swatch} style={{ background: text }} />
        </div>
      </div>
    );
  };

  return (
    <>
      <div key={activeSlide ?? "fallback"} className={styles.slideAnim}>
        {activeSlide === EQ_SLIDE_TOKEN && eqBands ? (
          <EqResponseSvg bands={eqBands} />
        ) : activeSlide ? (
          <img
            src={workshopMediaUrl(activeSlide)}
            alt={item.title}
            className={styles.mediaImg}
            loading="lazy"
            onError={() => setImgFailed((prev) => ({ ...prev, [activeSlide]: true }))}
          />
        ) : eqBands ? (
          <EqResponseSvg bands={eqBands} />
        ) : (
          renderPresetFallback()
        )}
      </div>

      {showKindBadge && <span className={styles.kindTag}>{kindLabel}</span>}

      {slides.length > 1 && (
        <div className={styles.dots} onClick={(e) => e.stopPropagation()}>
          {slides.map((sid, idx) => (
            <button
              key={sid}
              type="button"
              className={`${styles.dotBtn} ${idx === safeIdx ? styles.dotBtnActive : ""}`}
              aria-label={`Slide ${idx + 1}`}
              onClick={() => setSlideIdx(idx)}
            />
          ))}
        </div>
      )}
    </>
  );
}
