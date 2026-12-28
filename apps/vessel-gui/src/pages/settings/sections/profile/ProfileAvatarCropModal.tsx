import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import type { Lang } from "../../../../i18n";
import css from "./ProfileEditor.module.css";

interface Props {
  lang: Lang;
  sourceDataUrl: string;
  onConfirm: (croppedDataUrl: string) => void | Promise<void>;
  onClose: () => void;
}

const STAGE_SIZE = 260;
const CROP_DIAMETER = 232; // STAGE_SIZE - 28 (inset 14px)
const OUTPUT_SIZE = 512;

export function ProfileAvatarCropModal({ lang, sourceDataUrl, onConfirm, onClose }: Props) {
  const [imgSize, setImgSize] = useState<{ w: number; h: number } | null>(null);
  const [zoom, setZoom] = useState(1);
  const [offset, setOffset] = useState({ x: 0, y: 0 });
  const [busy, setBusy] = useState(false);
  const imgRef = useRef<HTMLImageElement | null>(null);
  const dragRef = useRef<{ startX: number; startY: number; ox: number; oy: number } | null>(null);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !busy) {
        e.stopPropagation();
        onClose();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [busy, onClose]);

  const baseScale = imgSize
    ? Math.max(CROP_DIAMETER / imgSize.w, CROP_DIAMETER / imgSize.h)
    : 1;
  const totalScale = baseScale * zoom;
  const renderedW = (imgSize?.w ?? STAGE_SIZE) * totalScale;
  const renderedH = (imgSize?.h ?? STAGE_SIZE) * totalScale;
  const maxOffsetX = Math.max(0, (renderedW - CROP_DIAMETER) / 2);
  const maxOffsetY = Math.max(0, (renderedH - CROP_DIAMETER) / 2);

  const clampOffset = (x: number, y: number, z: number) => {
    if (!imgSize) return { x: 0, y: 0 };
    const s = Math.max(CROP_DIAMETER / imgSize.w, CROP_DIAMETER / imgSize.h) * z;
    const mx = Math.max(0, (imgSize.w * s - CROP_DIAMETER) / 2);
    const my = Math.max(0, (imgSize.h * s - CROP_DIAMETER) / 2);
    return {
      x: Math.min(mx, Math.max(-mx, x)),
      y: Math.min(my, Math.max(-my, y)),
    };
  };

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    e.preventDefault();
    e.currentTarget.setPointerCapture(e.pointerId);
    dragRef.current = { startX: e.clientX, startY: e.clientY, ox: offset.x, oy: offset.y };
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const drag = dragRef.current;
    if (!drag) return;
    const nx = drag.ox + (e.clientX - drag.startX);
    const ny = drag.oy + (e.clientY - drag.startY);
    setOffset(clampOffset(nx, ny, zoom));
  };

  const handlePointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    if (dragRef.current) {
      dragRef.current = null;
      if (e.currentTarget.hasPointerCapture(e.pointerId)) {
        e.currentTarget.releasePointerCapture(e.pointerId);
      }
    }
  };

  const handleApply = async () => {
    const img = imgRef.current;
    if (!img || !imgSize || busy) return;
    setBusy(true);
    try {
      const canvas = document.createElement("canvas");
      canvas.width = OUTPUT_SIZE;
      canvas.height = OUTPUT_SIZE;
      const ctx = canvas.getContext("2d");
      if (!ctx) throw new Error("Canvas unavailable");

      const clampedX = Math.min(maxOffsetX, Math.max(-maxOffsetX, offset.x));
      const clampedY = Math.min(maxOffsetY, Math.max(-maxOffsetY, offset.y));
      const ratio = OUTPUT_SIZE / CROP_DIAMETER;
      const drawW = renderedW * ratio;
      const drawH = renderedH * ratio;
      const drawX = (OUTPUT_SIZE - drawW) / 2 + clampedX * ratio;
      const drawY = (OUTPUT_SIZE - drawH) / 2 + clampedY * ratio;

      ctx.imageSmoothingEnabled = true;
      ctx.imageSmoothingQuality = "high";
      ctx.drawImage(img, drawX, drawY, drawW, drawH);

      let dataUrl = canvas.toDataURL("image/webp", 0.9);
      if (!dataUrl.startsWith("data:image/webp")) {
        dataUrl = canvas.toDataURL("image/png");
      }
      await onConfirm(dataUrl);
    } finally {
      setBusy(false);
    }
  };

  return createPortal(
    <div
      className="ov vessel-dialog-ov show"
      onMouseDown={(e) => {
        e.stopPropagation();
        if (e.target === e.currentTarget && !busy) onClose();
      }}
    >
      <div
        className="ov-card vessel-dialog-card"
        style={{ width: 340 }}
        onMouseDown={(e) => e.stopPropagation()}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="vessel-dialog-title">
          {lang === "ru" ? "Кадрирование аватара" : "Crop Avatar"}
        </div>
        <div className="vessel-dialog-desc">
          {lang === "ru"
            ? "Перетащите картинку и выберите масштаб. Бесплатно для всех."
            : "Drag to frame your avatar and adjust zoom."}
        </div>

        <div
          className={css.cropStage}
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          onPointerCancel={handlePointerUp}
        >
          <img
            ref={imgRef}
            src={sourceDataUrl}
            alt=""
            draggable={false}
            onLoad={(e) => {
              const el = e.currentTarget;
              setImgSize({ w: el.naturalWidth || 1, h: el.naturalHeight || 1 });
            }}
            style={{
              position: "absolute",
              left: "50%",
              top: "50%",
              width: renderedW,
              height: renderedH,
              transform: `translate(-50%, -50%) translate(${offset.x}px, ${offset.y}px)`,
              pointerEvents: "none",
              maxWidth: "none",
            }}
          />
          <div className={css.cropCircleMask} />
        </div>

        <div className={css.cropZoomRow}>
          <span>{lang === "ru" ? "Зум" : "Zoom"}</span>
          <input
            type="range"
            min={1}
            max={3}
            step={0.05}
            value={zoom}
            onChange={(e) => {
              const nextZoom = parseFloat(e.target.value) || 1;
              setZoom(nextZoom);
              setOffset((prev) => clampOffset(prev.x, prev.y, nextZoom));
            }}
            style={{ flex: 1 }}
          />
          <span>{zoom.toFixed(1)}×</span>
        </div>

        <div className="btns" style={{ justifyContent: "flex-end", marginTop: 4 }}>
          <button type="button" className="btn btn-outline" onClick={onClose} disabled={busy}>
            {lang === "ru" ? "Отмена" : "Cancel"}
          </button>
          <button
            type="button"
            className="btn btn-primary"
            onClick={() => void handleApply()}
            disabled={busy || !imgSize}
          >
            {busy
              ? lang === "ru"
                ? "Загрузка..."
                : "Uploading..."
              : lang === "ru"
                ? "Применить"
                : "Apply"}
          </button>
        </div>
      </div>
    </div>,
    document.body,
  );
}
