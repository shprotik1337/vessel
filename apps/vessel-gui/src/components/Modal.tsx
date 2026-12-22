import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";

import * as api from "../api/commands";
import { t, type Lang } from "../i18n";

type ModalBase = {
  lang: Lang;
  onClose: () => void;
};

function stop(e: React.MouseEvent) {
  e.stopPropagation();
}

export function TextInputModal({
  lang,
  title,
  hint,
  placeholder,
  initial = "",
  confirmText,
  onSubmit,
  onClose,
}: ModalBase & {
  title: string;
  hint?: string;
  placeholder?: string;
  initial?: string;
  confirmText: string;
  onSubmit: (value: string) => void | Promise<void>;
}) {
  const [value, setValue] = useState(initial);
  const [submitting, setSubmitting] = useState(false);
  const submittingRef = useRef(false);
  submittingRef.current = submitting;
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        if (!submittingRef.current) onCloseRef.current();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);

  const handleSubmit = async () => {
    if (submitting) return;
    setSubmitting(true);
    try {
      await onSubmit(value);
    } finally {
      setSubmitting(false);
    }
  };

  return createPortal(
    <div
      className="ov vessel-dialog-ov show"
      onMouseDown={(e) => {
        e.stopPropagation();
        if (e.target === e.currentTarget && !submitting) onClose();
      }}
    >
      <div className="ov-card vessel-dialog-card" style={{ width: 380 }} onMouseDown={stop} onClick={stop}>
        <div className="vessel-dialog-title">{title}</div>
        {hint && <div className="vessel-dialog-desc">{hint}</div>}
        <div className="input-row">
          <input
            type="text"
            placeholder={placeholder}
            value={value}
            onChange={(e) => setValue(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") void handleSubmit();
            }}
            autoFocus
          />
        </div>
        <div className="btns" style={{ justifyContent: "flex-end", marginTop: 2 }}>
          <button type="button" className="btn btn-outline" onClick={onClose} disabled={submitting}>
            {t(lang, "common.cancel")}
          </button>
          <button type="button" className="btn btn-primary" onClick={() => void handleSubmit()} disabled={submitting}>
            {confirmText}
          </button>
        </div>
      </div>
    </div>,
    document.body
  );
}

export function ConfirmModal({
  lang,
  title,
  text,
  confirmText,
  onConfirm,
  onClose,
}: ModalBase & {
  title: string;
  text?: string;
  confirmText: string;
  onConfirm: () => void | Promise<void>;
}) {
  const [submitting, setSubmitting] = useState(false);
  const submittingRef = useRef(false);
  submittingRef.current = submitting;
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        if (!submittingRef.current) onCloseRef.current();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);

  const handleConfirm = async () => {
    if (submitting) return;
    setSubmitting(true);
    try {
      await onConfirm();
    } finally {
      setSubmitting(false);
    }
  };

  return createPortal(
    <div
      className="ov vessel-dialog-ov show"
      onMouseDown={(e) => {
        e.stopPropagation();
        if (e.target === e.currentTarget && !submitting) onClose();
      }}
    >
      <div className="ov-card vessel-dialog-card" style={{ width: 360 }} onMouseDown={stop} onClick={stop}>
        <div className="vessel-dialog-title">{title}</div>
        {text && <div className="vessel-dialog-desc">{text}</div>}
        <div className="btns" style={{ justifyContent: "flex-end", marginTop: 4 }}>
          <button type="button" className="btn btn-outline" onClick={onClose} disabled={submitting}>
            {t(lang, "common.cancel")}
          </button>
          <button
            type="button"
            className="btn btn-danger"
            disabled={submitting}
            onClick={() => void handleConfirm()}
          >
            {confirmText}
          </button>
        </div>
      </div>
    </div>,
    document.body
  );
}

export function PathModal({
  lang,
  title,
  hint,
  initial = "",
  placeholder,
  browseMode,
  extensions,
  confirmText,
  onSubmit,
  onClose,
}: ModalBase & {
  title: string;
  hint?: string;
  initial?: string;
  placeholder?: string;
  browseMode: "folder" | "open";
  extensions?: string[];
  confirmText: string;
  onSubmit: (value: string) => void | Promise<void>;
}) {
  const [value, setValue] = useState(initial);
  const [browsing, setBrowsing] = useState(false);
  const browsingRef = useRef(false);
  browsingRef.current = browsing;
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        if (!browsingRef.current) onCloseRef.current();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);

  const browse = async () => {
    setBrowsing(true);
    try {
      const picked =
        browseMode === "folder"
          ? await api.pickFolder()
          : await api.pickFile(extensions);
      if (picked) setValue(picked);
    } catch {
      // диалог мог не открыться — молча продолжаем
    } finally {
      setBrowsing(false);
    }
  };

  return createPortal(
    <div
      className="ov vessel-dialog-ov show"
      onMouseDown={(e) => {
        e.stopPropagation();
        if (e.target === e.currentTarget && !browsing) onClose();
      }}
    >
      <div className="ov-card vessel-dialog-card" style={{ width: 440 }} onMouseDown={stop} onClick={stop}>
        <div className="vessel-dialog-title">{title}</div>
        {hint && <div className="vessel-dialog-desc">{hint}</div>}
        <div className="input-row">
          <input
            type="text"
            placeholder={placeholder}
            value={value}
            onChange={(e) => setValue(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") void onSubmit(value);
            }}
            style={{ minWidth: 0, flex: 1 }}
          />
          <button type="button" className="btn btn-outline btn-sm" onClick={browse} disabled={browsing}>
            {browsing ? "…" : t(lang, "common.browse")}
          </button>
        </div>
        <div className="btns" style={{ justifyContent: "flex-end", marginTop: 2 }}>
          <button type="button" className="btn btn-outline" onClick={onClose}>
            {t(lang, "common.cancel")}
          </button>
          <button type="button" className="btn btn-primary" onClick={() => void onSubmit(value)}>
            {confirmText}
          </button>
        </div>
      </div>
    </div>,
    document.body
  );
}
