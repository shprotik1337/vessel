import { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import type { WorkshopItem } from "../../api/commands/workshop";
import { formatDownloadsCount } from "./workshopApply";
import { WorkshopMediaPreview } from "./WorkshopVisuals";
import { ConfirmModal } from "../../components/Modal";
import styles from "./Workshop.module.css";

interface WorkshopDetailModalProps {
  item: WorkshopItem;
  lang: "ru" | "en";
  busy: boolean;
  onClose: () => void;
  onPreview: (item: WorkshopItem) => void;
  onInstall: (item: WorkshopItem) => void;
  onUninstall: (item: WorkshopItem) => void;
  onDelete: (item: WorkshopItem) => void;
  onReport: (item: WorkshopItem, reason: string) => void;
  onTagClick: (tag: string) => void;
}

export function WorkshopDetailModal({
  item,
  lang,
  busy,
  onClose,
  onPreview,
  onInstall,
  onUninstall,
  onDelete,
  onReport,
  onTagClick,
}: WorkshopDetailModalProps) {
  const ru = lang === "ru";
  const [reportOpen, setReportOpen] = useState(false);
  const [reportReason, setReportReason] = useState("");
  const [confirmDeleteOpen, setConfirmDeleteOpen] = useState(false);

  useEffect(() => {
    // Пока открыт диалог подтверждения, Escape закрывает только его.
    if (confirmDeleteOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        onClose();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [onClose, confirmDeleteOpen]);

  return createPortal(
    <div
      className={styles.modalBackdrop}
      data-workshop-portal="true"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget && !busy && !confirmDeleteOpen) onClose();
      }}
    >
      <div className={`ws-modal ${styles.modalCard}`} role="dialog" aria-modal="true">
        <div className={styles.modalHeader}>
          <h2 className={`ws-heading ${styles.modalTitle}`}>{item.title}</h2>
          <button type="button" className={styles.closeBtn} onClick={onClose} aria-label="Close">
            ✕
          </button>
        </div>

        <div className={`ws-media ${styles.mediaBox}`} style={{ cursor: "default" }}>
          <WorkshopMediaPreview item={item} showKindBadge lang={lang} />
        </div>

        <div className={styles.detailMeta}>
          <span>
            @{item.author_username}
            {item.author_display_name && item.author_display_name !== item.author_username
              ? ` (${item.author_display_name})`
              : ""}
          </span>
          <span>{formatDownloadsCount(item.downloads_count, lang)}</span>
        </div>

        {item.description && <p className={styles.detailDesc}>{item.description}</p>}

        {item.tags.length > 0 && (
          <div className={styles.tagChips}>
            {item.tags.map((tag) => (
              <button
                key={tag}
                type="button"
                className={styles.tagChip}
                onClick={() => {
                  onTagClick(tag);
                  onClose();
                }}
              >
                #{tag}
              </button>
            ))}
          </div>
        )}

        {reportOpen && (
          <div className={styles.field}>
            <span className={styles.fieldLabel}>
              {ru ? "Причина жалобы" : "Report reason"}
            </span>
            <input
              type="text"
              className={`ws-search ${styles.input}`}
              value={reportReason}
              maxLength={240}
              placeholder={ru ? "Спам, неприемлемый контент..." : "Spam, inappropriate content..."}
              onChange={(e) => setReportReason(e.target.value)}
            />
            <div className={styles.modalFooter}>
              <button type="button" className={`ws-btn ${styles.btnSecondary}`} onClick={() => setReportOpen(false)}>
                {ru ? "Отмена" : "Cancel"}
              </button>
              <button
                type="button"
                className={styles.btnDanger}
                disabled={busy || reportReason.trim().length < 3}
                onClick={() => {
                  onReport(item, reportReason.trim());
                  setReportOpen(false);
                  setReportReason("");
                }}
              >
                {ru ? "Отправить жалобу" : "Submit report"}
              </button>
            </div>
          </div>
        )}

        <div className={styles.modalFooter} style={{ justifyContent: "space-between" }}>
          <div style={{ display: "flex", gap: 8 }}>
            {item.is_owner ? (
              <button
                type="button"
                className={styles.btnDanger}
                disabled={busy}
                onClick={() => setConfirmDeleteOpen(true)}
              >
                {ru ? "Удалить" : "Delete"}
              </button>
            ) : (
              <button
                type="button"
                className={`ws-btn ${styles.btnSecondary}`}
                disabled={busy}
                onClick={() => setReportOpen((v) => !v)}
              >
                {ru ? "Пожаловаться" : "Report"}
              </button>
            )}
          </div>

          <div style={{ display: "flex", gap: 8 }}>
            {item.installed ? (
              <>
                <button
                  type="button"
                  className={`ws-btn ws-done ${styles.btnInstalled}`}
                  disabled={busy}
                  onClick={() => onInstall(item)}
                >
                  {ru ? "Применить снова" : "Re-apply"}
                </button>
                <button
                  type="button"
                  className={`ws-btn ${styles.btnSecondary}`}
                  disabled={busy}
                  onClick={() => onUninstall(item)}
                >
                  {ru ? "Убрать" : "Remove"}
                </button>
              </>
            ) : (
              <>
                <button
                  type="button"
                  className={`ws-btn ${styles.btnSecondary}`}
                  disabled={busy}
                  onClick={() => onPreview(item)}
                >
                  {ru ? "Примерить" : "Preview"}
                </button>
                <button
                  type="button"
                  className={`ws-btn ws-primary ${styles.btnPrimary}`}
                  disabled={busy}
                  onClick={() => onInstall(item)}
                >
                  {ru ? "Установить" : "Install"}
                </button>
              </>
            )}
          </div>
        </div>
      </div>
      {confirmDeleteOpen && (
        <ConfirmModal
          lang={lang}
          title={ru ? `Удалить «${item.title}»?` : `Delete "${item.title}"?`}
          text={
            ru
              ? "Работа пропадёт из Мастерской у всех. Это нельзя отменить."
              : "It will disappear from the Workshop for everyone. This can't be undone."
          }
          confirmText={ru ? "Удалить" : "Delete"}
          onConfirm={() => {
            setConfirmDeleteOpen(false);
            onDelete(item);
          }}
          onClose={() => setConfirmDeleteOpen(false)}
        />
      )}
    </div>,
    document.body,
  );
}
