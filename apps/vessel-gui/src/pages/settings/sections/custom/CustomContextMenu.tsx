import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import type { ImageLibraryItem, SavedCustomPreset } from "../../../../customization";

export interface CustomContextMenuAnchor {
  x: number;
  y: number;
  kind: "file" | "preset";
  file?: ImageLibraryItem;
  preset?: SavedCustomPreset;
}

interface CustomContextMenuProps {
  ru: boolean;
  anchor: CustomContextMenuAnchor | null;
  onClose: () => void;
  onSetWallpaper: (url: string) => void;
  onSetArtwork: (url: string) => void;
  onSetCursor: (url: string) => void;
  onSetThumb: (url: string) => void;
  onRemoveFile: (file: ImageLibraryItem) => void;
  onApplyPreset: (preset: SavedCustomPreset) => void;
  onPublishPreset: (preset: SavedCustomPreset) => void;
  onRenamePreset: (preset: SavedCustomPreset) => void;
  onExportPreset: (preset: SavedCustomPreset) => void;
  onDeletePreset: (preset: SavedCustomPreset) => void;
}

export function CustomContextMenu({
  ru,
  anchor,
  onClose,
  onSetWallpaper,
  onSetArtwork,
  onSetCursor,
  onSetThumb,
  onRemoveFile,
  onApplyPreset,
  onPublishPreset,
  onRenamePreset,
  onExportPreset,
  onDeletePreset,
}: CustomContextMenuProps) {
  const menuRef = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState<{ left: number; top: number }>({ left: 0, top: 0 });

  useLayoutEffect(() => {
    if (!anchor || !menuRef.current) return;
    const rect = menuRef.current.getBoundingClientRect();
    const pad = 12;
    const left = Math.max(pad, Math.min(anchor.x, window.innerWidth - rect.width - pad));
    const top =
      anchor.y + rect.height + pad > window.innerHeight
        ? Math.max(pad, anchor.y - rect.height)
        : Math.max(pad, anchor.y);
    setPos({ left, top });
  }, [anchor]);

  useEffect(() => {
    if (!anchor) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        onClose();
      }
    };
    const onMouseDown = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        onClose();
      }
    };
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("mousedown", onMouseDown, true);
    window.addEventListener("resize", onClose);
    return () => {
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("mousedown", onMouseDown, true);
      window.removeEventListener("resize", onClose);
    };
  }, [anchor, onClose]);

  if (!anchor) return null;

  return createPortal(
    <div
      ref={menuRef}
      className="mini-ctx-menu show"
      style={{
        left: pos.left,
        top: pos.top,
        width: "auto",
        minWidth: 224,
        zIndex: "var(--z-ctx-menu)",
      }}
    >
      {anchor.kind === "file" && anchor.file && (
        <>
          <div
            role="menuitem"
            tabIndex={0}
            className="mini-ctx-item"
            style={{ whiteSpace: "nowrap" }}
            onClick={() => {
              onSetWallpaper(anchor.file!.url);
              onClose();
            }}
          >
            <span>{ru ? "Поставить как Фон" : "Set as Wallpaper"}</span>
          </div>
          <div
            role="menuitem"
            tabIndex={0}
            className="mini-ctx-item"
            style={{ whiteSpace: "nowrap" }}
            onClick={() => {
              onSetArtwork(anchor.file!.url);
              onClose();
            }}
          >
            <span>{ru ? "Поставить как Обложку" : "Set as Artwork"}</span>
          </div>
          <div
            role="menuitem"
            tabIndex={0}
            className="mini-ctx-item"
            style={{ whiteSpace: "nowrap" }}
            onClick={() => {
              const url = anchor.file!.url;
              onClose();
              onSetCursor(url);
            }}
          >
            <span>{ru ? "Поставить как Курсор" : "Set as Cursor"}</span>
          </div>
          <div
            role="menuitem"
            tabIndex={0}
            className="mini-ctx-item"
            style={{ whiteSpace: "nowrap" }}
            onClick={() => {
              const url = anchor.file!.url;
              onClose();
              onSetThumb(url);
            }}
          >
            <span>{ru ? "Поставить на Ползунок" : "Set as Slider Thumb"}</span>
          </div>
          <div className="mini-ctx-sep" />
          <div
            role="menuitem"
            tabIndex={0}
            className="mini-ctx-item danger"
            style={{ whiteSpace: "nowrap" }}
            onClick={() => {
              onRemoveFile(anchor.file!);
              onClose();
            }}
          >
            <span>{ru ? "Удалить файл" : "Remove file"}</span>
          </div>
        </>
      )}

      {anchor.kind === "preset" && anchor.preset && (
        <>
          <div
            role="menuitem"
            tabIndex={0}
            className="mini-ctx-item"
            style={{ whiteSpace: "nowrap" }}
            onClick={() => {
              onApplyPreset(anchor.preset!);
              onClose();
            }}
          >
            <span>{ru ? "Применить" : "Apply"}</span>
          </div>
          <div
            role="menuitem"
            tabIndex={0}
            className="mini-ctx-item"
            style={{ whiteSpace: "nowrap" }}
            onClick={() => {
              const target = anchor.preset!;
              onClose();
              onPublishPreset(target);
            }}
          >
            <span>{ru ? "Опубликовать в Мастерскую" : "Publish to Workshop"}</span>
          </div>
          <div
            role="menuitem"
            tabIndex={0}
            className="mini-ctx-item"
            style={{ whiteSpace: "nowrap" }}
            onClick={() => {
              onRenamePreset(anchor.preset!);
              onClose();
            }}
          >
            <span>{ru ? "Переименовать" : "Rename"}</span>
          </div>
          <div
            role="menuitem"
            tabIndex={0}
            className="mini-ctx-item"
            style={{ whiteSpace: "nowrap" }}
            onClick={() => {
              onExportPreset(anchor.preset!);
              onClose();
            }}
          >
            <span>{ru ? "Экспорт JSON" : "Export JSON"}</span>
          </div>
          <div className="mini-ctx-sep" />
          <div
            role="menuitem"
            tabIndex={0}
            className="mini-ctx-item danger"
            style={{ whiteSpace: "nowrap" }}
            onClick={() => {
              onDeletePreset(anchor.preset!);
              onClose();
            }}
          >
            <span>{ru ? "Удалить пресет" : "Delete preset"}</span>
          </div>
        </>
      )}
    </div>,
    document.body,
  );
}
