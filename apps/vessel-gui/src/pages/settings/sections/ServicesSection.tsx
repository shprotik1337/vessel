import { useEffect, useState } from "react";
import { useApp } from "../../../store";
import { PlatformIcon } from "../../../components/PlatformIcon";
import {
  SERVICE_META,
  BROWSER_LOGIN,
  type BrowserLoginKind,
  type SettingsTab,
} from "../types";
import * as api from "../../../api/commands";

/** Сетевая/транспортная ошибка (сервер недоступен) — в отличие от явного отказа «ключ невалиден». */
function isNetworkError(err: unknown): boolean {
  const msg = String(err ?? "").toLowerCase();
  return /error sending request|connect|timed? ?out|timeout|dns|network|unreachable|resolve|tls|certificate|socket|connection|http 5\d\d|\b50[234]\b|недоступ|нет связи|офлайн|offline/.test(msg);
}

interface ServicesSectionProps {
  activeTab: SettingsTab;
}

export function ServicesSection({ activeTab }: ServicesSectionProps) {
  const { state, refresh, showToast, lang } = useApp();

  const [tokenInputs, setTokenInputs] = useState<Record<string, string>>({});
  const [savingService, setSavingService] = useState<string | null>(null);
  const [authPollingService, setAuthPollingService] = useState<BrowserLoginKind | null>(null);
  const [credProbeStatus, setCredProbeStatus] = useState<"idle" | "valid" | "invalid">("idle");

  const serviceKey = activeTab.replace("service_", "");
  const meta = SERVICE_META[serviceKey] || {
    key: serviceKey,
    hint: lang === "ru" ? "Токен авторизации сервиса" : "Service authorization token",
    bg: "var(--accent)",
    brandColor: "var(--accent)",
  };
  const providerStatus = state?.providers.find((p) => p.kind === serviceKey);
  const isYt = serviceKey === "youtube_music";
  const isSpotify = serviceKey === "spotify";
  const isYandex = serviceKey === "yandex";
  const isVk = serviceKey === "vk_music";
  const isGuestCapable =
    isYt || isYandex || isVk || serviceKey === "soundcloud" || serviceKey === "deezer";
  const hasCredentials = Boolean(providerStatus?.has_credentials);
  const isGuest = !hasCredentials && (Boolean(providerStatus?.guest) || isGuestCapable);
  const hasBrowserLogin = serviceKey in BROWSER_LOGIN;

  const isOffline = Boolean(state?.server_offline);

  useEffect(() => {
    setCredProbeStatus("idle");
    if (!hasCredentials || isYt || isOffline) return;
    let cancelled = false;
    const providerKey = serviceKey === "youtube_music" ? "you_tube_music" : serviceKey;
    void api
      .probeSavedCredential(providerKey)
      .then((ok) => {
        // false = для провайдера нет сохранённого ключа (не «битый»); отказ сервера приходит ошибкой.
        if (!cancelled) setCredProbeStatus(ok ? "valid" : "idle");
      })
      .catch((err) => {
        // Нет связи с сервером — не утверждаем ни «активен», ни «недействителен».
        if (!cancelled) setCredProbeStatus(isNetworkError(err) ? "idle" : "invalid");
      });
    return () => {
      cancelled = true;
    };
  }, [serviceKey, hasCredentials, isYt, isOffline]);

  useEffect(() => {
    if (!authPollingService) return;
    const svc = authPollingService;
    const timer = window.setInterval(async () => {
      try {
        const stillOpen = await BROWSER_LOGIN[svc].open();
        if (!stillOpen) {
          setAuthPollingService(null);
          await refresh();
        }
      } catch {
        setAuthPollingService(null);
      }
    }, 900);
    return () => window.clearInterval(timer);
  }, [authPollingService, refresh]);

  const displayName =
    serviceKey === "youtube_music"
      ? "YouTube"
      : isYandex
      ? "Yandex Music"
      : isVk
      ? (lang === "ru" ? "VK Музыка" : "VK Music")
      : providerStatus?.label || serviceKey;

  const statusTitle = isOffline
    ? (lang === "ru" ? "Сервер недоступен (офлайн-режим)" : "Server unavailable (offline mode)")
    : hasCredentials
    ? credProbeStatus === "invalid"
      ? (lang === "ru" ? "Сессия недействительна — войдите заново" : "Session is no longer valid — please sign in again")
      : (lang === "ru" ? "Вход выполнен" : "Signed in")
    : isYt || isGuest
    ? (lang === "ru" ? "Серверный пул Vessel" : "Vessel Server access")
    : (lang === "ru" ? "Вход не выполнен" : "Not signed in");

  const statusSub = isOffline
    ? (lang === "ru"
        ? "Нет подключения к серверу Vessel. Проверка и обновление сессий сервисов недоступны в офлайн-режиме."
        : "No connection to Vessel Server. Verifying or refreshing service sessions is unavailable offline.")
    : hasCredentials
    ? credProbeStatus === "invalid"
      ? isSpotify
        ? (lang === "ru"
            ? "Сохранённая сессия Spotify устарела (импорт плейлистов работает через сервер Vessel). Нажмите «Выйти» или войдите заново."
            : "Saved Spotify session expired (playlist import falls back to Vessel Server). Click Sign out or sign in again.")
        : (lang === "ru"
            ? `Сохранённый ключ ${displayName} устарел и не работает (для поиска и музыки используется пул сервера). Нажмите «Выйти» или войдите заново.`
            : `Saved ${displayName} credentials expired (server pool active for search/playback). Click Sign out or sign in again.`)
      : (lang === "ru"
          ? `Аккаунт ${displayName} подключён и активен.`
          : `${displayName} account is connected and active.`)
    : isYt
    ? (lang === "ru"
        ? "Работает через сервер Vessel без личного входа. Вход нужен только для переноса лайков."
        : "Works via Vessel Server without personal sign-in. Sign-in is only needed to transfer liked tracks.")
    : isYandex && isGuest
    ? (lang === "ru"
        ? "Активен серверный пул. Поиск, прослушивание и импорт плейлистов (включая «Мне нравится» по ссылке) работают без входа."
        : "Server pool active. Search, playback and playlist import (including liked playlist links) work without signing in.")
    : isVk
    ? (lang === "ru"
        ? "Работает через серверный пул Vessel. Личный вход в аккаунт ВКонтакте не требуется — нет риска блокировок."
        : "Works via Vessel Server pool. No personal VK sign-in required.")
    : isYandex
    ? (lang === "ru"
        ? "Войдите в свой аккаунт Яндекса или используйте пул официального сервера."
        : "Sign in to your Yandex account or use the official server pool.")
    : isSpotify && isGuest
    ? (lang === "ru"
        ? "Активен серверный пул. Импорт плейлистов и альбомов работает без входа — вход в Spotify нужен только для переноса лайков."
        : "Server pool active. Playlist and album import work without signing in — Spotify sign-in is only needed to transfer liked tracks.")
    : isSpotify
    ? (lang === "ru"
        ? "Подключение аккаунта Spotify нужно для переноса лайков и импорта плейлистов/альбомов."
        : "Spotify sign-in is needed to transfer liked tracks and import playlists/albums.")
    : isGuest
    ? (lang === "ru"
        ? `Активен серверный пул. Вход в ${displayName} нужен только для переноса лайков.`
        : `Server pool active. Sign in to ${displayName} only to transfer liked tracks.`)
    : (lang === "ru"
        ? `Вход в ${displayName} нужен только для переноса лайков (плейлисты работают без входа).`
        : `Sign in to ${displayName} only to transfer liked tracks (playlists work without signing in).`);

  const saveServiceToken = async (sKey: string) => {
    const val = tokenInputs[sKey]?.trim() || "";
    // Пустое поле никогда не разлогинивает — выход только через явную кнопку «Выйти».
    if (!val) return;
    setSavingService(sKey);
    try {
      const providerKey = sKey === "youtube_music" ? "you_tube_music" : sKey;
      let probeErr: unknown = null;
      try {
        await api.probeCredential(providerKey, val);
      } catch (err) {
        probeErr = err;
      }
      if (probeErr !== null && !isNetworkError(probeErr)) {
        // Сервер явно отверг ключ — не сохраняем невалидный токен, поле оставляем для правки.
        showToast(
          lang === "ru"
            ? "Токен не подошёл. Проверьте значение и попробуйте ещё раз."
            : "This token didn't work. Please check the value and try again.",
          true,
        );
        return;
      }
      await api.saveCredential(providerKey, val);
      setTokenInputs((prev) => ({ ...prev, [sKey]: "" }));
      if (probeErr !== null) {
        showToast(
          lang === "ru"
            ? "Не удалось проверить токен: нет связи с сервером. Токен сохранён."
            : "Couldn't verify the token: no connection to the server. The token has been saved.",
          true,
        );
      } else {
        showToast(lang === "ru" ? "Токен сохранён и проверен" : "Token saved and verified");
      }
      await refresh();
    } catch (e) {
      showToast(String(e), true);
    } finally {
      setSavingService(null);
    }
  };

  const disconnectService = async (sKey: string) => {
    try {
      const providerKey = sKey === "youtube_music" ? "you_tube_music" : sKey;
      await api.removeCredential(providerKey);
      setTokenInputs((prev) => ({ ...prev, [sKey]: "" }));
      await refresh();
      showToast(lang === "ru" ? "Вход отключён" : "Signed out");
    } catch (e) {
      showToast(String(e), true);
    }
  };

  return (
    <div>
      <div className="sett-page-header">
        <h1 className="sett-page-title">{displayName}</h1>
        <p className="sett-page-sub">
          {isSpotify
            ? (lang === "ru"
                ? "Подключение аккаунта Spotify нужно только для переноса лайков — импорт плейлистов и альбомов работает через пул официального сервера."
                : "Spotify sign-in is only needed to transfer liked tracks — playlists and albums work via the official server pool.")
            : isYt
            ? (lang === "ru"
                ? "Подключение аккаунта YouTube нужно только для переноса лайков — поиск, воспроизведение и плейлисты работают без входа."
                : "YouTube sign-in is only needed to transfer liked tracks — search, playback and playlists work without signing in.")
            : isYandex
            ? (lang === "ru"
                ? "Поиск, прослушивание и импорт плейлистов и альбомов из Yandex Music (лайки можно импортировать по ссылке на плейлист)."
                : "Search, playback and playlist/album import from Yandex Music (liked tracks can be imported via playlist URL).")
            : isVk
            ? (lang === "ru"
                ? "Поиск, прослушивание, рекомендации и перенос треков из VK Музыки без входа в ваш аккаунт ВКонтакте."
                : "Search, playback, recommendations and track transfer from VK Music without signing into your VK account.")
            : (lang === "ru"
                ? `Подключение аккаунта ${displayName} нужно только для переноса лайков — плейлисты работают без входа.`
                : `Connecting your ${displayName} account is only needed to transfer liked tracks — playlists work without signing in.`)}
        </p>
      </div>

      {/* Status Card */}
      <div className="sett-integration-banner">
        <div className="sett-integration-banner-left">
          <div className="sett-integration-icon-box">
            <PlatformIcon kind={serviceKey} size={22} color={meta.brandColor} />
          </div>
          <div className="sett-row-info">
            <div className="sett-row-title">{statusTitle}</div>
            <div className="sett-row-desc">{statusSub}</div>
          </div>
        </div>

        {hasCredentials && (
          <div className="sett-integration-actions">
            <button
              type="button"
              className="sett-btn-secondary"
              onClick={() => void disconnectService(serviceKey)}
            >
              {lang === "ru" ? "Выйти" : "Sign out"}
            </button>
          </div>
        )}
      </div>

      {/* Login / Token Cards (VK Музыка работает без личного входа) */}
      {isVk ? (
        <div className="sett-group-card" style={{ marginTop: 14 }}>
          <div className="sett-row-col">
            <div className="sett-row-info">
              <div className="sett-row-title">
                {lang === "ru" ? "Как перенести лайки и плейлисты из ВК" : "How to transfer VK likes & playlists"}
              </div>
              <div className="sett-row-desc" style={{ marginTop: 6, lineHeight: 1.55 }}>
                {lang === "ru"
                  ? "Вход в личный аккаунт ВКонтакте не нужен. Чтобы перенести «Мою музыку», откройте «Плейлисты → + → Импорт → Перенос лайков → VK» и введите свой юзернейм (например, durov) — предварительно на минуту откройте список аудиозаписей в настройках приватности ВК. Для импорта плейлиста просто вставьте прямую ссылку на него в «Импорт по ссылке»."
                  : "No personal VK sign-in is required. To transfer your likes, open Playlists → + → Import → Transfer likes → VK and enter your VK username (temporarily set VK audio privacy to Everyone for 1 minute). To import a playlist, paste its direct VK link into Import by URL."}
              </div>
            </div>
          </div>
        </div>
      ) : (
        <div className="sett-group-card" style={{ marginTop: 14 }}>
          {hasBrowserLogin && (
            <div className="sett-row">
              <div className="sett-row-info">
                <div className="sett-row-title">
                  {lang === "ru" ? "Войти через браузер" : "Sign in via Browser"}
                </div>
                <div className="sett-row-desc">
                  {lang === "ru"
                    ? "Откроет окно авторизации и автоматически сохранит сессию."
                    : "Opens sign-in window and captures session automatically."}
                </div>
              </div>
              <button
                type="button"
                className="sett-btn-primary"
                onClick={async () => {
                  try {
                    const kind = serviceKey as BrowserLoginKind;
                    await BROWSER_LOGIN[kind].login();
                    setAuthPollingService(kind);
                    showToast(
                      lang === "ru"
                        ? "Окно авторизации открыто. Выполните вход в браузере."
                        : "Login window opened. Sign in via browser.",
                    );
                  } catch (e) {
                    setAuthPollingService(null);
                    showToast(String(e), true);
                  }
                }}
              >
                {lang === "ru" ? "Открыть окно входа" : "Open Login"}
              </button>
            </div>
          )}

          <div className="sett-row-col">
            <div className="sett-row-info" style={{ marginBottom: 10 }}>
              <div className="sett-row-title">
                {lang === "ru" ? "Вставить токен / cookies / URL" : "Paste Token / Cookies / URL"}
              </div>
              <div className="sett-row-desc">{meta.hint}</div>
            </div>

            <div className="sett-inline-form">
              <input
                type="password"
                autoComplete="off"
                spellCheck={false}
                className="sett-input"
                placeholder={
                  isYt
                    ? (lang === "ru" ? "Опционально: cookies браузера..." : "Optional: browser cookies...")
                    : (lang === "ru" ? "Вставьте токен, cookie или URL..." : "Paste token, cookie or URL...")
                }
                value={tokenInputs[serviceKey] ?? ""}
                onChange={(e) =>
                  setTokenInputs((prev) => ({ ...prev, [serviceKey]: e.target.value }))
                }
              />
              <button
                type="button"
                className="sett-btn-primary"
                disabled={savingService === serviceKey || !(tokenInputs[serviceKey] ?? "").trim()}
                onClick={() => void saveServiceToken(serviceKey)}
              >
                {savingService === serviceKey ? "…" : (lang === "ru" ? "Сохранить" : "Save")}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
