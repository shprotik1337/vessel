import { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import {
  PRIVACY_POLICY,
  SITE_URL,
  SUPPORT_TELEGRAM_HANDLE,
  SUPPORT_TELEGRAM_URL,
  TERMS_OF_SERVICE,
  type LegalDocKind,
} from "../data/legalDocs";
import { openExternal } from "../services/updater";
import styles from "./LegalDocModal.module.css";

interface LegalDocModalProps {
  doc: LegalDocKind | null;
  lang: string;
  onClose: () => void;
}

export function LegalDocModal({ doc, lang, onClose }: LegalDocModalProps) {
  const [activeDoc, setActiveDoc] = useState<LegalDocKind>(doc ?? "terms");
  const ru = lang === "ru";

  useEffect(() => {
    if (doc) setActiveDoc(doc);
  }, [doc]);

  useEffect(() => {
    if (!doc) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [doc, onClose]);

  if (!doc) return null;

  const content = activeDoc === "privacy" ? PRIVACY_POLICY : TERMS_OF_SERVICE;
  const webUrl = `${SITE_URL}/#${activeDoc}`;

  return createPortal(
    <div
      className={styles.backdrop}
      role="dialog"
      aria-modal="true"
      aria-label={content.title}
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className={styles.card}>
        <div className={styles.header}>
          <div className={styles.tabs} role="tablist">
            <button
              type="button"
              role="tab"
              aria-selected={activeDoc === "terms"}
              className={`${styles.tab} ${activeDoc === "terms" ? styles.tabActive : ""}`}
              onClick={() => setActiveDoc("terms")}
            >
              {ru ? "Пользовательское соглашение" : "Terms of Service"}
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={activeDoc === "privacy"}
              className={`${styles.tab} ${activeDoc === "privacy" ? styles.tabActive : ""}`}
              onClick={() => setActiveDoc("privacy")}
            >
              {ru ? "Политика конфиденциальности" : "Privacy Policy"}
            </button>
          </div>
          <button
            type="button"
            className={styles.closeBtn}
            onClick={onClose}
            aria-label={ru ? "Закрыть" : "Close"}
          >
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round">
              <line x1="6" y1="6" x2="18" y2="18" />
              <line x1="18" y1="6" x2="6" y2="18" />
            </svg>
          </button>
        </div>

        <div className={styles.body}>
          <h2 className={styles.title}>{content.title}</h2>
          <p className={styles.date}>
            {ru ? `Редакция от ${content.updatedAt}` : `Effective ${content.updatedAt}`}
          </p>

          {content.lead && <p className={styles.lead}>{content.lead}</p>}

          {content.sections.map((section) => (
            <div key={section.heading} className={styles.section}>
              <h3 className={styles.heading}>{section.heading}</h3>
              {section.paragraphs.map((item, idx) =>
                typeof item === "string" ? (
                  <p key={idx} className={styles.paragraph}>{item}</p>
                ) : (
                  <ul key={idx} className={styles.list}>
                    {item.list.map((li) => (
                      <li key={li}>{li}</li>
                    ))}
                  </ul>
                ),
              )}
            </div>
          ))}

          {content.closing && <p className={styles.closing}>{content.closing}</p>}
        </div>

        <div className={styles.footer}>
          <button
            type="button"
            className={styles.linkBtn}
            onClick={() => void openExternal(SUPPORT_TELEGRAM_URL)}
          >
            {ru ? `Поддержка: Telegram ${SUPPORT_TELEGRAM_HANDLE}` : `Support: Telegram ${SUPPORT_TELEGRAM_HANDLE}`}
          </button>
          <div className={styles.footerActions}>
            <button
              type="button"
              className={styles.secondaryBtn}
              onClick={() => void openExternal(webUrl)}
            >
              {ru ? "Открыть на сайте" : "Open on web"}
            </button>
            <button
              type="button"
              className={styles.primaryBtn}
              onClick={onClose}
            >
              {ru ? "Понятно" : "Done"}
            </button>
          </div>
        </div>
      </div>
    </div>,
    document.body,
  );
}
