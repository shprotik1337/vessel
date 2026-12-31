import { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import * as api from "../api/commands";
import { subscribeTauriEvent } from "../api/events";
import {
  UpdateInfo,
  UpdateProgressEvent,
  installVerifiedUpdate,
  isAllowedReleasePageUrl,
  openExternal,
} from "../services/updater";

interface UpdateModalProps {
  isOpen: boolean;
  updateInfo: UpdateInfo | null;
}

const GITHUB_ICON = (
  <svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor">
    <path d="M12 0C5.37 0 0 5.37 0 12c0 5.31 3.435 9.795 8.205 11.385.6.105.825-.255.825-.57 0-.285-.015-1.23-.015-2.235-3.015.555-3.795-.735-4.035-1.41-.135-.345-.72-1.41-1.23-1.695-.42-.225-1.02-.78-.015-.795.945-.015 1.62.87 1.845 1.23 1.08 1.815 2.805 1.305 3.495.99.105-.78.42-1.305.765-1.605-2.67-.3-5.46-1.335-5.46-5.925 0-1.305.465-2.385 1.23-3.225-.12-.3-.54-1.53.12-3.18 0 0 1.005-.315 3.3 1.23.96-.27 1.98-.405 3-.405s2.04.135 3 .405c2.295-1.56 3.3-1.23 3.3-1.23.66 1.65.24 2.88.12 3.18.765.84 1.23 1.905 1.23 3.225 0 4.605-2.805 5.625-5.475 5.925.435.375.81 1.095.81 2.22 0 1.605-.015 2.895-.015 3.3 0 .315.225.69.825.57A12.02 12.02 0 0024 12c0-6.63-5.37-12-12-12z" />
  </svg>
);

const DOWNLOAD_ICON = (
  <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round">
    <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" />
    <polyline points="7 10 12 15 17 10" />
    <line x1="12" y1="15" x2="12" y2="3" />
  </svg>
);

function formatMegabytes(bytes: number): string {
  return (bytes / (1024 * 1024)).toFixed(1);
}

/**
 * Простой и безопасный рендерер для Markdown заметок релиза
 */
function renderMarkdownNotes(rawNotes: string) {
  if (!rawNotes || !rawNotes.trim()) {
    return <p className="update-notes-empty">Описание изменений пока не добавлено.</p>;
  }

  const lines = rawNotes.split(/\r?\n/);
  return lines.map((line, idx) => {
    const trimmed = line.trim();
    if (!trimmed) {
      return <div key={idx} className="update-notes-space" />;
    }

    if (trimmed.startsWith("### ")) {
      return (
        <h4 key={idx} className="update-notes-h3">
          {trimmed.slice(4)}
        </h4>
      );
    }
    if (trimmed.startsWith("## ")) {
      return (
        <h3 key={idx} className="update-notes-h2">
          {trimmed.slice(3)}
        </h3>
      );
    }
    if (trimmed.startsWith("# ")) {
      return (
        <h2 key={idx} className="update-notes-h1">
          {trimmed.slice(2)}
        </h2>
      );
    }

    if (trimmed.startsWith("- ") || trimmed.startsWith("* ")) {
      const text = trimmed.slice(2);
      return (
        <div key={idx} className="update-notes-li">
          <span className="update-notes-bullet">•</span>
          <span>{renderFormattedText(text)}</span>
        </div>
      );
    }

    return (
      <p key={idx} className="update-notes-p">
        {renderFormattedText(trimmed)}
      </p>
    );
  });
}

function renderFormattedText(text: string) {
  const parts = text.split(/(\*\*.*?\*\*)/g);
  return parts.map((part, i) => {
    if (part.startsWith("**") && part.endsWith("**")) {
      return <strong key={i}>{part.slice(2, -2)}</strong>;
    }
    return part;
  });
}

export function UpdateModal({ isOpen, updateInfo }: UpdateModalProps) {
  const [installing, setInstalling] = useState(false);
  const [progress, setProgress] = useState<UpdateProgressEvent | null>(null);
  const [installError, setInstallError] = useState<string | null>(null);

  useEffect(() => {
    if (!isOpen) {
      setInstalling(false);
      setProgress(null);
      setInstallError(null);
      return;
    }
    // Обязательное обновление: блокируем Escape и фоновые хоткеи приложения, закрыть окно нельзя.
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        return;
      }
      if (!e.altKey && !e.metaKey && e.key !== "Tab" && e.key !== "Enter") {
        e.stopPropagation();
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [isOpen]);

  useEffect(() => {
    if (!isOpen) return;
    return subscribeTauriEvent("vessel://update-progress", (payload) => {
      setProgress(payload);
    });
  }, [isOpen]);

  if (!isOpen || !updateInfo) return null;

  const handleInstall = async () => {
    if (installing) return;
    setInstalling(true);
    setInstallError(null);
    setProgress({
      downloaded: 0,
      total: updateInfo.installerSize ?? null,
      percent: 0,
      stage: "downloading",
    });
    try {
      await installVerifiedUpdate(updateInfo);
    } catch (err: unknown) {
      const msg = err instanceof Error ? err.message : String(err ?? "Не удалось установить обновление");
      setInstallError(msg || "Не удалось установить обновление");
      setInstalling(false);
    }
  };

  const handleOpenReleasePage = () => {
    if (isAllowedReleasePageUrl(updateInfo.releaseUrl)) {
      void openExternal(updateInfo.releaseUrl);
    }
  };

  const percentValue =
    progress?.percent != null ? Math.max(0, Math.min(100, Math.round(progress.percent))) : 0;

  const progressLabel = (() => {
    if (!progress) return "";
    if (progress.stage === "launching") {
      return "Подпись и SHA-256 подтверждены — запуск установщика…";
    }
    if (progress.stage === "verifying") {
      return "Проверка контрольной суммы SHA-256…";
    }
    if (progress.total && progress.total > 0) {
      return `Загрузка обновления… ${percentValue}% (${formatMegabytes(progress.downloaded)} / ${formatMegabytes(progress.total)} МБ)`;
    }
    return `Загрузка обновления… ${formatMegabytes(progress.downloaded)} МБ`;
  })();

  return createPortal(
    <div
      className="update-modal-backdrop"
      role="alertdialog"
      aria-modal="true"
      aria-labelledby="mandatory-update-title"
    >
      <div className="update-modal-winbar">
        <div
          className="update-modal-drag"
          onMouseDown={(e) => {
            if (e.button === 0 && e.detail === 1) {
              void api.windowStartDragging();
            }
          }}
        />
        <div className="update-modal-winbtns">
          <button
            type="button"
            className="titlebar-btn minimize"
            onClick={() => void api.windowMinimize()}
            title="Свернуть"
            aria-label="Свернуть"
          >
            <svg width="10" height="1" viewBox="0 0 10 1">
              <line x1="0" y1="0.5" x2="10" y2="0.5" stroke="currentColor" strokeWidth="1" />
            </svg>
          </button>
          <button
            type="button"
            className="titlebar-btn close"
            onClick={() => void api.windowClose()}
            title="Закрыть приложение"
            aria-label="Закрыть приложение"
          >
            <svg width="10" height="10" viewBox="0 0 10 10" stroke="currentColor" strokeWidth="1.2">
              <line x1="1" y1="1" x2="9" y2="9" />
              <line x1="9" y1="1" x2="1" y2="9" />
            </svg>
          </button>
        </div>
      </div>

      <div className="update-modal-card" onClick={(e) => e.stopPropagation()}>
        <div className="update-modal-header">
          <span className="update-modal-required-pill">Обязательное обновление</span>
          <div className="update-modal-title-row">
            <span id="mandatory-update-title" className="update-modal-app-name">
              Vessel {updateInfo.latestVersion}
            </span>
            <span className="update-modal-old-version">(v{updateInfo.currentVersion})</span>
          </div>
          <p className="update-modal-subtitle">
            Для продолжения работы необходимо установить актуальную версию Vessel.
          </p>
          {updateInfo.signatureVerified && (
            <div
              style={{
                marginTop: 8,
                display: "inline-flex",
                alignItems: "center",
                gap: 6,
                padding: "4px 10px",
                borderRadius: 999,
                background: "var(--elev)",
                border: "1px solid var(--border)",
                color: "var(--text2)",
                fontSize: 12,
              }}
              title={updateInfo.installerSha256 ? `SHA-256: ${updateInfo.installerSha256}` : undefined}
            >
              <span style={{ color: "var(--accent)", fontWeight: 700 }}>✓</span>
              <span>
                Подпись релиза подтверждена (Ed25519)
                {updateInfo.installerSha256
                  ? ` · ${updateInfo.installerSha256.slice(0, 12)}…`
                  : ""}
              </span>
            </div>
          )}
        </div>

        <div className="update-changelog-box">
          <div className="update-changelog-header">ЧТО НОВОГО</div>
          <div className="update-changelog-content">
            {renderMarkdownNotes(updateInfo.releaseNotes)}
          </div>
        </div>

        {installing && progress && (
          <div
            style={{
              marginBottom: 14,
              padding: "10px 12px",
              borderRadius: 12,
              background: "var(--elev)",
              border: "1px solid var(--border)",
            }}
          >
            <div
              style={{
                display: "flex",
                justifyContent: "space-between",
                alignItems: "center",
                fontSize: 12,
                color: "var(--text2)",
                marginBottom: 8,
              }}
            >
              <span>{progressLabel}</span>
              <span style={{ color: "var(--text)", fontWeight: 600 }}>{percentValue}%</span>
            </div>
            <div
              style={{
                width: "100%",
                height: 6,
                borderRadius: 999,
                background: "var(--card-bg)",
                border: "1px solid var(--border)",
                overflow: "hidden",
              }}
            >
              <div
                style={{
                  width: `${percentValue}%`,
                  height: "100%",
                  borderRadius: 999,
                  background: "var(--accent)",
                  transition: "width 0.15s ease",
                }}
              />
            </div>
          </div>
        )}

        {installError && (
          <div
            style={{
              marginBottom: 14,
              padding: "10px 12px",
              borderRadius: 12,
              background: "var(--elev)",
              border: "1px solid var(--border)",
              color: "var(--text)",
              fontSize: 12.5,
              lineHeight: 1.45,
            }}
          >
            {installError}
          </div>
        )}

        <div className="update-modal-actions">
          {!updateInfo.manualOnly && (
            <button
              className="update-modal-btn-primary"
              onClick={() => void handleInstall()}
              disabled={installing || !updateInfo.signatureVerified}
            >
              {DOWNLOAD_ICON}
              <span>
                {installing
                  ? `Обновление (${percentValue}%)…`
                  : installError
                    ? "Повторить установку"
                    : "Обновить сейчас"}
              </span>
            </button>
          )}

          <button
            className="update-modal-btn-secondary"
            onClick={handleOpenReleasePage}
            disabled={installing}
            title="Открыть страницу релиза на GitHub"
          >
            {GITHUB_ICON}
            <span>{updateInfo.manualOnly ? "Скачать обновление на GitHub" : "Скачать вручную с GitHub"}</span>
          </button>
        </div>
      </div>
    </div>,
    document.body,
  );
}
