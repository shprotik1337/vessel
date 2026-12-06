import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import * as api from "../api/commands";
import { t, type Lang } from "../i18n";
import type { TrackRef } from "../api/types";
import { PlaylistCover } from "./PlaylistCover";

interface PlaylistCoverModalProps {
  lang: Lang;
  playlistTitle: string;
  tracks: TrackRef[];
  initialUrl?: string | null;
  onSave: (coverUrl: string | null) => Promise<void> | void;
  onClose: () => void;
}

const MAX_COVER_DIM = 512;
const MAX_ANIMATED_GIF_BYTES = 450_000;

async function compressImageDataUrl(rawDataUrl: string): Promise<string> {
  if (rawDataUrl.startsWith("data:image/gif") && rawDataUrl.length <= MAX_ANIMATED_GIF_BYTES * 1.4) {
    return rawDataUrl;
  }
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => {
      const side = Math.min(img.naturalWidth || img.width, img.naturalHeight || img.height);
      if (!side) {
        resolve(rawDataUrl);
        return;
      }
      const target = Math.min(MAX_COVER_DIM, side);
      const sx = Math.floor(((img.naturalWidth || img.width) - side) / 2);
      const sy = Math.floor(((img.naturalHeight || img.height) - side) / 2);
      const canvas = document.createElement("canvas");
      canvas.width = target;
      canvas.height = target;
      const ctx = canvas.getContext("2d");
      if (!ctx) {
        resolve(rawDataUrl);
        return;
      }
      ctx.drawImage(img, sx, sy, side, side, 0, 0, target, target);
      const webp = canvas.toDataURL("image/webp", 0.86);
      if (webp.startsWith("data:image/webp") && webp.length < 350_000) {
        resolve(webp);
        return;
      }
      resolve(canvas.toDataURL("image/jpeg", 0.85));
    };
    img.onerror = () => reject(new Error("Не удалось декодировать изображение"));
    img.src = rawDataUrl;
  });
}

export function PlaylistCoverModal({
  lang,
  playlistTitle,
  tracks,
  initialUrl,
  onSave,
  onClose,
}: PlaylistCoverModalProps) {
  const [urlValue, setUrlValue] = useState(
    initialUrl && !initialUrl.startsWith("data:") ? initialUrl : "",
  );
  const [previewUrl, setPreviewUrl] = useState<string | null>(initialUrl ?? null);
  const [picking, setPicking] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        onCloseRef.current();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);

  const handlePickFile = async () => {
    if (picking || saving) return;
    setError(null);
    setPicking(true);
    try {
      const filePath = await api.pickFile(["png", "jpg", "jpeg", "webp", "gif", "bmp"]);
      if (!filePath) return;
      const raw = await api.loadImageAsDataUrl(filePath);
      const compressed = await compressImageDataUrl(raw);
      setPreviewUrl(compressed);
      setUrlValue("");
    } catch (err) {
      setError(String(err));
    } finally {
      setPicking(false);
    }
  };

  const handleUrlChange = (next: string) => {
    setError(null);
    setUrlValue(next);
    const trimmed = next.trim();
    setPreviewUrl(trimmed || null);
  };

  const handleSave = async () => {
    if (saving || picking) return;
    const trimmed = previewUrl?.trim() || null;
    if (
      trimmed &&
      !trimmed.startsWith("https://") &&
      !trimmed.startsWith("http://") &&
      !trimmed.startsWith("data:image/")
    ) {
      setError(
        lang === "ru"
          ? "Введите корректную ссылку http(s):// или выберите файл с ПК"
          : "Enter a valid http(s):// URL or pick an image file",
      );
      return;
    }
    setSaving(true);
    setError(null);
    try {
      await onSave(trimmed);
    } catch (err) {
      setError(String(err));
    } finally {
      setSaving(false);
    }
  };

  const handleReset = async () => {
    if (saving || picking) return;
    setSaving(true);
    setError(null);
    try {
      setPreviewUrl(null);
      setUrlValue("");
      await onSave(null);
    } catch (err) {
      setError(String(err));
    } finally {
      setSaving(false);
    }
  };

  return createPortal(
    <div
      className="ov vessel-dialog-ov show"
      onMouseDown={(e) => {
        e.stopPropagation();
        if (e.target === e.currentTarget && !saving) onClose();
      }}
    >
      <div
        className="ov-card vessel-dialog-card cover-picker-card"
        style={{ width: 460, gap: 16 }}
        onMouseDown={(e) => e.stopPropagation()}
        onClick={(e) => e.stopPropagation()}
      >
        <div>
          <div className="vessel-dialog-title">
            {lang === "ru" ? "Обложка плейлиста" : "Playlist cover"}
          </div>
          <div className="vessel-dialog-desc" style={{ marginTop: 4 }}>
            {playlistTitle}
          </div>
        </div>

        <div className="cover-picker-row">
          <div className="cover-picker-preview">
            <PlaylistCover
              tracks={tracks}
              coverUrl={previewUrl}
              size={108}
              borderRadius={12}
              border={false}
            />
          </div>
          <div className="cover-picker-controls">
            <button
              type="button"
              className="btn btn-outline"
              onClick={() => void handlePickFile()}
              disabled={picking || saving}
            >
              {picking
                ? lang === "ru"
                  ? "Загрузка…"
                  : "Loading…"
                : lang === "ru"
                  ? "Выбрать файл с ПК"
                  : "Choose from computer"}
            </button>
            <div className="vessel-dialog-desc" style={{ fontSize: 11.5 }}>
              {lang === "ru"
                ? "PNG, JPG, WebP или GIF (автообрезка до 512×512)"
                : "PNG, JPG, WebP, or GIF (auto-cropped to 512×512)"}
            </div>
            {(previewUrl || initialUrl) && (
              <button
                type="button"
                className="btn btn-danger btn-sm"
                style={{ alignSelf: "flex-start" }}
                onClick={() => void handleReset()}
                disabled={saving || picking}
              >
                {lang === "ru" ? "Сбросить обложку" : "Reset cover"}
              </button>
            )}
          </div>
        </div>

        <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          <div className="vessel-dialog-desc" style={{ fontSize: 12 }}>
            {lang === "ru" ? "Или вставьте ссылку на изображение:" : "Or paste an image URL:"}
          </div>
          <div className="input-row">
            <input
              type="text"
              placeholder="https://…"
              value={urlValue}
              onChange={(e) => handleUrlChange(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") void handleSave();
              }}
            />
          </div>
        </div>

        {error && (
          <div style={{ fontSize: 12, color: "var(--red)", wordBreak: "break-word" }}>
            {error}
          </div>
        )}

        <div className="btns" style={{ justifyContent: "flex-end", marginTop: 2 }}>
          <button type="button" className="btn btn-outline" onClick={onClose} disabled={saving}>
            {t(lang, "common.cancel")}
          </button>
          <button
            type="button"
            className="btn btn-primary"
            onClick={() => void handleSave()}
            disabled={saving || picking}
          >
            {saving
              ? lang === "ru"
                ? "Сохранение…"
                : "Saving…"
              : t(lang, "common.save")}
          </button>
        </div>
      </div>
    </div>,
    document.body,
  );
}
