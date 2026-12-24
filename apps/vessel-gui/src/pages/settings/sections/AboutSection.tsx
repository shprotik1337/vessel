import { useEffect, useState } from "react";
import { subscribeTauriEvent } from "../../../api/events";
import { useSession, useToastActions } from "../../../store";
import {
  APP_CURRENT_VERSION,
  GITHUB_REPO,
  checkForUpdates,
  installVerifiedUpdate,
  openExternal,
  type UpdateInfo,
} from "../../../services/updater";
import type { ConfirmTarget } from "../types";

interface AboutSectionProps {
  onResetApp: (target: ConfirmTarget) => void;
}

export function AboutSection({ onResetApp }: AboutSectionProps) {
  const { lang } = useSession();
  const { showToast } = useToastActions();
  const [checking, setChecking] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [installPct, setInstallPct] = useState<number | null>(null);
  const [updateResult, setUpdateResult] = useState<UpdateInfo | null>(null);
  const [checkedOnce, setCheckedOnce] = useState(false);

  useEffect(() => {
    return subscribeTauriEvent("vessel://update-progress", (payload) => {
      if (payload.percent != null) {
        setInstallPct(Math.round(payload.percent));
      }
    });
  }, []);

  const handleCheckUpdates = async () => {
    if (checking || installing) return;
    setChecking(true);
    try {
      const info = await checkForUpdates(APP_CURRENT_VERSION);
      if (!info) {
        showToast(
          lang === "ru"
            ? "Не удалось проверить или подтвердить подпись обновления"
            : "Failed to check or verify update signature",
          true,
        );
        return;
      }
      setUpdateResult(info);
      setCheckedOnce(true);
      if (!info.hasUpdate) {
        showToast(lang === "ru" ? "У вас установлена последняя версия" : "You have the latest version");
      }
    } finally {
      setChecking(false);
    }
  };

  const handleInstallUpdate = async () => {
    if (!updateResult || installing) return;
    setInstalling(true);
    setInstallPct(0);
    try {
      await installVerifiedUpdate(updateResult);
    } catch (err: unknown) {
      const msg = err instanceof Error ? err.message : String(err);
      showToast(msg, true);
      setInstalling(false);
      setInstallPct(null);
    }
  };

  return (
    <div>
      <div className="sett-page-header">
        <h1 className="sett-page-title">
          {lang === "ru" ? "О приложении" : "About"}
        </h1>
        <p className="sett-page-sub">
          {lang === "ru"
            ? "Прост приложение прост"
            : "Just an app, just simple."}
        </p>
      </div>

      {/* App Info & Updates */}
      <div className="sett-group-card">
        <div className="sett-row">
          <div className="sett-row-info">
            <div className="sett-row-title">Vessel Desktop</div>
            <div className="sett-row-desc">
              {lang === "ru" ? `Версия ${APP_CURRENT_VERSION}` : `Version ${APP_CURRENT_VERSION}`}
            </div>
          </div>

          <button
            type="button"
            className="sett-btn-primary"
            disabled={checking}
            onClick={() => void handleCheckUpdates()}
          >
            {checking
              ? (lang === "ru" ? "Проверка…" : "Checking…")
              : (lang === "ru" ? "Проверить обновления" : "Check for Updates")}
          </button>
        </div>

        {checkedOnce && updateResult && !updateResult.hasUpdate && (
          <div className="sett-row">
            <div className="sett-update-status-pill">
              <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                <circle cx="12" cy="12" r="10" />
                <line x1="12" y1="16" x2="12" y2="12" />
                <line x1="12" y1="8" x2="12.01" y2="8" />
              </svg>
              <span>
                {lang === "ru"
                  ? `У вас установлена последняя версия (v${APP_CURRENT_VERSION})`
                  : `You are running the latest version (v${APP_CURRENT_VERSION})`}
              </span>
            </div>
          </div>
        )}

        {checkedOnce && updateResult && updateResult.hasUpdate && (
          <div className="sett-row">
            <div className="sett-row-info">
              <div className="sett-row-title">
                {lang === "ru"
                  ? `Доступна новая версия ${updateResult.latestVersion}`
                  : `New version ${updateResult.latestVersion} available`}
              </div>
              <div className="sett-row-desc">
                {updateResult.manualOnly
                  ? lang === "ru"
                    ? "Автоустановка на этой системе недоступна — обновите вручную."
                    : "Auto-install is not available on this system — please update manually."
                  : lang === "ru"
                    ? "Подпись Ed25519 подтверждена. Обновление скачается и проверится автоматически."
                    : "Ed25519 signature verified. The update will download and verify automatically."}
              </div>
            </div>
            <button
              type="button"
              className="sett-btn-primary"
              disabled={installing}
              onClick={() =>
                void (updateResult.manualOnly
                  ? openExternal(updateResult.releaseUrl)
                  : handleInstallUpdate())
              }
            >
              {updateResult.manualOnly
                ? (lang === "ru" ? "Открыть релиз" : "Open release")
                : installing
                  ? `${installPct ?? 0}%…`
                  : (lang === "ru" ? "Установить" : "Install")}
            </button>
          </div>
        )}

        <div className="sett-row">
          <div className="sett-row-info">
            <div className="sett-row-title">GitHub</div>
            <div className="sett-row-desc">{`https://github.com/${GITHUB_REPO}`}</div>
          </div>
          <button
            type="button"
            className="sett-btn-secondary"
            onClick={() => void openExternal(`https://github.com/${GITHUB_REPO}`)}
          >
            {lang === "ru" ? "Открыть" : "Open"}
          </button>
        </div>
      </div>

      {/* Reset / Danger Zone */}
      <div className="sett-section-label">
        {lang === "ru" ? "Сброс данных" : "Reset"}
      </div>
      <div className="sett-group-card">
        <div className="sett-row">
          <div className="sett-row-info">
            <div className="sett-row-title" style={{ color: "#ef4444" }}>
              {lang === "ru" ? "Сброс приложения" : "Reset Application"}
            </div>
            <div className="sett-row-desc">
              {lang === "ru"
                ? "Сбросить настройки интерфейса или полностью очистить локальные данные."
                : "Reset interface settings or purge local application databases."}
            </div>
          </div>
          <div style={{ display: "flex", gap: 8, flexShrink: 0 }}>
            <button
              type="button"
              className="sett-btn-secondary"
              onClick={() => onResetApp("settings")}
            >
              {lang === "ru" ? "Сброс настроек" : "Reset Settings"}
            </button>
            <button
              type="button"
              className="sett-btn-danger"
              onClick={() => onResetApp("data")}
            >
              {lang === "ru" ? "Очистить данные" : "Purge Data"}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
