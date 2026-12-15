import { useCallback, useEffect, useRef, useState } from "react";
import { useApp } from "../../../store";
import { IconUser, IconBackground } from "../../../components/Icons";
import { AccountPlanBadge } from "../../../components/AccountPlanBadge";
import * as api from "../../../api/commands";
import type { ActiveSessionInfo } from "../../../api/types";
import { resolveArtworkUrl } from "../../../lib/utils";

interface UsersSectionProps {
  onClose?: () => void;
  onProfileLoadedOrSaved?: (profile: {
    displayName: string;
    username: string;
    avatarUrl: string;
  }) => void;
}

export function UsersSection({ onClose, onProfileLoadedOrSaved }: UsersSectionProps) {
  const { state, showToast, lang, logoutAccount } = useApp();

  const [profileLoading, setProfileLoading] = useState(false);
  const [profileSaving, setProfileSaving] = useState(false);
  const [profileAvatarUrl, setProfileAvatarUrl] = useState("");
  const [profileBannerUrl, setProfileBannerUrl] = useState("");
  const [avatarImgErr, setAvatarImgErr] = useState(false);
  const [bannerImgErr, setBannerImgErr] = useState(false);
  const [profileDisplayName, setProfileDisplayName] = useState("");
  const [profileStatus, setProfileStatus] = useState("");
  const [profileBio, setProfileBio] = useState("");
  const [profileLoaded, setProfileLoaded] = useState(false);

  useEffect(() => {
    setAvatarImgErr(false);
  }, [profileAvatarUrl]);

  useEffect(() => {
    setBannerImgErr(false);
  }, [profileBannerUrl]);

  const [sessions, setSessions] = useState<ActiveSessionInfo[]>([]);
  const [sessionsLoading, setSessionsLoading] = useState(false);
  const [revokingId, setRevokingId] = useState<string | null>(null);
  const [loggingOutAll, setLoggingOutAll] = useState(false);

  const loadSessions = useCallback(async () => {
    setSessionsLoading(true);
    try {
      const list = await api.authListSessions();
      setSessions(list);
    } catch (e) {
      console.warn("Failed to load active sessions:", e);
    } finally {
      setSessionsLoading(false);
    }
  }, []);

  useEffect(() => {
    if (state?.account_state?.kind !== "authenticated") {
      setSessions([]);
      return;
    }
    void loadSessions();
  }, [state?.account_state?.kind, loadSessions]);

  const formatSessionDate = (ms: number) => {
    try {
      return new Date(ms).toLocaleString(lang === "ru" ? "ru-RU" : "en-US", {
        day: "2-digit",
        month: "2-digit",
        year: "numeric",
        hour: "2-digit",
        minute: "2-digit",
      });
    } catch {
      return "";
    }
  };

  const handleRevokeSession = async (sessionId: string) => {
    if (revokingId) return;
    setRevokingId(sessionId);
    try {
      await api.authRevokeSession(sessionId);
      setSessions((prev) => prev.filter((s) => s.id !== sessionId));
      showToast(lang === "ru" ? "Сессия завершена" : "Session revoked");
    } catch (e) {
      showToast(String(e), true);
    } finally {
      setRevokingId(null);
    }
  };

  const handleLogoutAll = async () => {
    if (loggingOutAll) return;
    setLoggingOutAll(true);
    try {
      await api.authLogoutAll();
      await logoutAccount(true);
      onClose?.();
      showToast(
        lang === "ru"
          ? "Вы вышли со всех устройств"
          : "Logged out from all devices",
      );
    } catch (e) {
      showToast(String(e), true);
    } finally {
      setLoggingOutAll(false);
    }
  };

  const avatarFileInputRef = useRef<HTMLInputElement | null>(null);
  const bannerFileInputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (state?.account_state?.kind !== "authenticated") return;
    if (profileLoaded) return;
    let mounted = true;
    setProfileLoading(true);
    api
      .authGetProfile()
      .then((p) => {
        if (!mounted) return;
        const dn = p.display_name || p.username || "";
        const av = p.avatar_url || "";
        setProfileAvatarUrl(av);
        setProfileBannerUrl(p.banner_url || "");
        setProfileDisplayName(dn);
        setProfileStatus(p.status || "");
        setProfileBio(p.bio || "");
        setProfileLoaded(true);
        onProfileLoadedOrSaved?.({
          displayName: dn,
          username: p.username,
          avatarUrl: av,
        });
      })
      .catch((e) => {
        console.error("Failed to load profile:", e);
        if (!mounted) return;
        if (state.account_state?.kind === "authenticated") {
          setProfileDisplayName(state.account_state.username);
        }
      })
      .finally(() => {
        if (mounted) setProfileLoading(false);
      });
    return () => {
      mounted = false;
    };
  }, [state?.account_state, profileLoaded, onProfileLoadedOrSaved]);

  const handleImageFileSelect = async (
    file: File,
    maxWidth: number,
    maxHeight: number,
    maxDataUrlBytes: number,
    setter: (val: string) => void,
  ) => {
    if (!file || !file.type.startsWith("image/")) {
      showToast(lang === "ru" ? "Пожалуйста, выберите файл изображения" : "Please select an image file", true);
      return;
    }
    try {
      const dataUrl = await new Promise<string>((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => {
          const img = new Image();
          img.onload = () => {
            let baseW = img.width;
            let baseH = img.height;
            if (baseW > maxWidth || baseH > maxHeight) {
              const ratio = Math.min(maxWidth / baseW, maxHeight / baseH);
              baseW = Math.max(1, Math.round(baseW * ratio));
              baseH = Math.max(1, Math.round(baseH * ratio));
            }
            const encodeCanvas = (w: number, h: number, quality: number): string => {
              const canvas = document.createElement("canvas");
              canvas.width = w;
              canvas.height = h;
              const ctx = canvas.getContext("2d");
              if (!ctx) throw new Error("Canvas error");
              ctx.drawImage(img, 0, 0, w, h);
              try {
                const webp = canvas.toDataURL("image/webp", quality);
                if (webp.startsWith("data:image/webp")) {
                  return webp;
                }
              } catch {}
              return canvas.toDataURL("image/jpeg", quality);
            };

            const scales = [1, 0.85, 0.7, 0.55];
            const qualities = [0.85, 0.72, 0.58, 0.45];
            let best = "";
            for (const scale of scales) {
              const w = Math.max(1, Math.round(baseW * scale));
              const h = Math.max(1, Math.round(baseH * scale));
              for (const q of qualities) {
                const candidate = encodeCanvas(w, h, q);
                best = candidate;
                if (candidate.length <= maxDataUrlBytes) {
                  resolve(candidate);
                  return;
                }
              }
            }
            if (best && best.length <= maxDataUrlBytes) {
              resolve(best);
            } else {
              reject(
                new Error(
                  lang === "ru"
                    ? "Изображение слишком велико даже после сжатия — выберите файл поменьше"
                    : "Image is still too large after compression — please choose a smaller file",
                ),
              );
            }
          };
          img.onerror = () => reject(new Error(lang === "ru" ? "Ошибка декодирования изображения" : "Failed to decode image"));
          img.src = reader.result as string;
        };
        reader.onerror = () => reject(new Error(lang === "ru" ? "Ошибка чтения файла" : "Failed to read file"));
        reader.readAsDataURL(file);
      });
      setter(dataUrl);
      showToast(lang === "ru" ? "Изображение выбрано" : "Image selected");
    } catch (err: any) {
      showToast(err?.message || (lang === "ru" ? "Ошибка обработки изображения" : "Error processing image"), true);
    }
  };

  const handleSaveProfile = async () => {
    if (profileSaving) return;
    setProfileSaving(true);
    try {
      const updated = await api.authUpdateProfile({
        display_name: profileDisplayName.trim() || null,
        avatar_url: profileAvatarUrl.trim() || null,
        banner_url: profileBannerUrl.trim() || null,
        status: profileStatus.trim() || null,
        bio: profileBio.trim() || null,
      });
      const dn = updated.display_name || updated.username;
      const av = updated.avatar_url || "";
      setProfileAvatarUrl(av);
      setProfileBannerUrl(updated.banner_url || "");
      setProfileDisplayName(dn);
      setProfileStatus(updated.status || "");
      setProfileBio(updated.bio || "");
      onProfileLoadedOrSaved?.({
        displayName: dn,
        username: updated.username,
        avatarUrl: av,
      });
      window.dispatchEvent(new CustomEvent("vessel:profile-updated"));
      showToast(lang === "ru" ? "Профиль сохранён" : "Profile saved");
    } catch (e) {
      showToast(String(e), true);
    } finally {
      setProfileSaving(false);
    }
  };

  return (
    <div>
      <div className="sett-page-header">
        <h1 className="sett-page-title">
          {lang === "ru" ? "Профиль аккаунта" : "Account Profile"}
        </h1>
        <p className="sett-page-sub">
          {lang === "ru"
            ? "Настройка баннера, аватарки, отображаемого имени и информации о себе."
            : "Customize your banner, avatar, display name and bio."}
        </p>
      </div>

      {state?.account_state?.kind === "restoring" && (
        <div className="sett-group-card">
          <div className="sett-row">
            <div className="sett-integration-banner-left">
              <div className="sett-integration-icon-box">
                <IconUser size={20} />
              </div>
              <div className="sett-row-info">
                <div className="sett-row-title">
                  {lang === "ru" ? "Восстановление сессии..." : "Restoring session..."}
                </div>
                <div className="sett-row-desc">Vessel Account</div>
              </div>
            </div>
          </div>
        </div>
      )}

      {state?.account_state?.kind === "authenticated" && (
        <>
          {/* Profile Preview Card */}
          {(() => {
            const safeBannerUrl = resolveArtworkUrl(profileBannerUrl.trim());
            const safeAvatarUrl = resolveArtworkUrl(profileAvatarUrl.trim());
            return (
          <div className="sett-profile-preview-card">
            <div className="sett-profile-banner-box">
              {safeBannerUrl && !bannerImgErr && (
                <img
                  key={safeBannerUrl}
                  src={safeBannerUrl}
                  alt="Banner"
                  onError={() => setBannerImgErr(true)}
                />
              )}
              <div className="sett-profile-banner-overlay" />
            </div>

            <div className="sett-profile-preview-body">
              <div className="sett-profile-preview-avatar">
                {safeAvatarUrl && !avatarImgErr ? (
                  <img
                    key={safeAvatarUrl}
                    src={safeAvatarUrl}
                    alt="Avatar"
                    onError={() => setAvatarImgErr(true)}
                  />
                ) : (
                  <span>{(profileDisplayName || state.account_state.username || "U").slice(0, 1).toUpperCase()}</span>
                )}
              </div>

              <div className="sett-profile-preview-names">
                <div className="sett-profile-preview-display">
                  {profileDisplayName || state.account_state.username}
                </div>
                <div className="sett-profile-preview-handle" style={{ display: "flex", alignItems: "center", gap: "8px", flexWrap: "wrap" }}>
                  <span>@{state.account_state.username.replace(/^@+/, "")} · ID {state.account_state.user_id.slice(0, 8)}</span>
                  <AccountPlanBadge lang={lang} />
                </div>
                {profileStatus.trim() && (
                  <div className="sett-profile-preview-status">
                    {profileStatus}
                  </div>
                )}
                {profileBio.trim() && (
                  <div className="sett-profile-preview-bio">
                    {profileBio}
                  </div>
                )}
              </div>
            </div>
          </div>
            );
          })()}

          {/* Profile Form */}
          <div className="sett-section-label">
            {lang === "ru" ? "Данные профиля" : "Profile Details"}
          </div>
          <div className="sett-group-card">
            {/* Avatar */}
            <div className="sett-row-col">
              <div className="sett-row-info" style={{ marginBottom: 8 }}>
                <div className="sett-row-title">{lang === "ru" ? "Аватар" : "Avatar"}</div>
              </div>
              <input
                ref={avatarFileInputRef}
                type="file"
                accept="image/*"
                style={{ display: "none" }}
                onChange={(e) => {
                  const f = e.target.files?.[0];
                  if (f) void handleImageFileSelect(f, 256, 256, 90 * 1024, setProfileAvatarUrl);
                  e.target.value = "";
                }}
              />
              <div className="sett-input-with-actions">
                {profileAvatarUrl.startsWith("data:") ? (
                  <div className="sett-input sett-input-readonly-tag">
                    {lang === "ru" ? "Выбран локальный файл" : "Local image selected"}
                  </div>
                ) : (
                  <input
                    type="text"
                    className="sett-input"
                    value={profileAvatarUrl}
                    onChange={(e) => setProfileAvatarUrl(e.target.value)}
                    placeholder={lang === "ru" ? "Ссылка на аватарку или выбор файла" : "Avatar URL or local file"}
                  />
                )}
                <div className="sett-input-actions">
                  {profileAvatarUrl && (
                    <button
                      type="button"
                      className="sett-icon-btn"
                      onClick={() => setProfileAvatarUrl("")}
                      title={lang === "ru" ? "Удалить" : "Remove"}
                    >
                      ✕
                    </button>
                  )}
                  <button
                    type="button"
                    className="sett-icon-btn"
                    onClick={() => avatarFileInputRef.current?.click()}
                    title={lang === "ru" ? "Выбрать с компьютера" : "Choose file"}
                  >
                    <IconBackground size={15} />
                  </button>
                </div>
              </div>
            </div>

            {/* Banner */}
            <div className="sett-row-col">
              <div className="sett-row-info" style={{ marginBottom: 8 }}>
                <div className="sett-row-title">{lang === "ru" ? "Баннер" : "Banner"}</div>
              </div>
              <input
                ref={bannerFileInputRef}
                type="file"
                accept="image/*"
                style={{ display: "none" }}
                onChange={(e) => {
                  const f = e.target.files?.[0];
                  if (f) void handleImageFileSelect(f, 1200, 400, 240 * 1024, setProfileBannerUrl);
                  e.target.value = "";
                }}
              />
              <div className="sett-input-with-actions">
                {profileBannerUrl.startsWith("data:") ? (
                  <div className="sett-input sett-input-readonly-tag">
                    {lang === "ru" ? "Выбран локальный файл" : "Local image selected"}
                  </div>
                ) : (
                  <input
                    type="text"
                    className="sett-input"
                    value={profileBannerUrl}
                    onChange={(e) => setProfileBannerUrl(e.target.value)}
                    placeholder={lang === "ru" ? "Ссылка на баннер или выбор файла" : "Banner URL or local file"}
                  />
                )}
                <div className="sett-input-actions">
                  {profileBannerUrl && (
                    <button
                      type="button"
                      className="sett-icon-btn"
                      onClick={() => setProfileBannerUrl("")}
                      title={lang === "ru" ? "Удалить" : "Remove"}
                    >
                      ✕
                    </button>
                  )}
                  <button
                    type="button"
                    className="sett-icon-btn"
                    onClick={() => bannerFileInputRef.current?.click()}
                    title={lang === "ru" ? "Выбрать с компьютера" : "Choose file"}
                  >
                    <IconBackground size={15} />
                  </button>
                </div>
              </div>
            </div>

            {/* Display Name */}
            <div className="sett-row-col">
              <div className="sett-field-head">
                <label className="sett-row-title">{lang === "ru" ? "Никнейм" : "Display Name"}</label>
                <span className="sett-field-counter">{profileDisplayName.length}/32</span>
              </div>
              <input
                type="text"
                maxLength={32}
                className="sett-input"
                value={profileDisplayName}
                onChange={(e) => setProfileDisplayName(e.target.value.slice(0, 32))}
                placeholder={lang === "ru" ? "Отображаемое имя" : "Display name"}
              />
            </div>

            {/* Username */}
            <div className="sett-row-col">
              <div className="sett-field-head">
                <label className="sett-row-title">{lang === "ru" ? "Имя пользователя" : "Username"}</label>
                <span className="sett-field-counter">{state.account_state.username.length}/20</span>
              </div>
              <input
                type="text"
                readOnly
                className="sett-input sett-input-disabled"
                value={
                  state.account_state.username.startsWith("@")
                    ? state.account_state.username
                    : `@${state.account_state.username}`
                }
              />
            </div>

            {/* Status */}
            <div className="sett-row-col">
              <div className="sett-field-head">
                <label className="sett-row-title">{lang === "ru" ? "Статус" : "Status"}</label>
                <span className="sett-field-counter">{profileStatus.length}/60</span>
              </div>
              <input
                type="text"
                maxLength={60}
                className="sett-input"
                value={profileStatus}
                onChange={(e) => setProfileStatus(e.target.value.slice(0, 60))}
                placeholder={lang === "ru" ? "Короткий статус в профиле" : "Short status in profile"}
              />
            </div>

            {/* Bio */}
            <div className="sett-row-col">
              <div className="sett-field-head">
                <label className="sett-row-title">{lang === "ru" ? "О себе" : "About"}</label>
                <span className="sett-field-counter">{profileBio.length}/200</span>
              </div>
              <textarea
                maxLength={200}
                rows={3}
                className="sett-textarea"
                value={profileBio}
                onChange={(e) => setProfileBio(e.target.value.slice(0, 200))}
                placeholder={
                  lang === "ru"
                    ? "Расскажите немного о себе или музыкальных предпочтениях"
                    : "Tell a bit about yourself or your music taste"
                }
              />
            </div>

            {/* Actions */}
            <div className="sett-row" style={{ justifyContent: "space-between" }}>
              <button
                type="button"
                className="sett-btn-danger"
                onClick={async () => {
                  await logoutAccount();
                  onClose?.();
                  showToast(lang === "ru" ? "Вы вышли из аккаунта Vessel" : "Logged out from Vessel");
                }}
              >
                {lang === "ru" ? "Выйти из аккаунта" : "Log out"}
              </button>

              <button
                type="button"
                className="sett-btn-primary"
                disabled={profileSaving || profileLoading}
                onClick={() => void handleSaveProfile()}
              >
                {profileSaving
                  ? (lang === "ru" ? "Сохранение..." : "Saving...")
                  : profileLoading
                  ? (lang === "ru" ? "Загрузка..." : "Loading...")
                  : (lang === "ru" ? "Сохранить изменения" : "Save Changes")}
              </button>
            </div>
          </div>

          {/* Active Sessions & Security */}
          <div className="sett-section-label">
            {lang === "ru" ? "Безопасность и активные сессии" : "Security & Active Sessions"}
          </div>
          <div className="sett-group-card">
            <div className="sett-row" style={{ justifyContent: "space-between", gap: 12 }}>
              <div className="sett-row-info">
                <div className="sett-row-title">
                  {lang === "ru" ? "Активные устройства" : "Active Devices"}
                </div>
                <div className="sett-row-desc">
                  {lang === "ru"
                    ? "Каждое устройство использует собственный обновляемый токен. Вы можете завершить любую чужую сессию."
                    : "Each device uses its own rotating token. You can revoke any other session immediately."}
                </div>
              </div>
              <button
                type="button"
                className="sett-btn-secondary"
                disabled={sessionsLoading}
                onClick={() => void loadSessions()}
              >
                {sessionsLoading
                  ? (lang === "ru" ? "Обновление..." : "Refreshing...")
                  : (lang === "ru" ? "Обновить" : "Refresh")}
              </button>
            </div>

            {sessions.length === 0 && !sessionsLoading && (
              <div className="sett-row">
                <div className="sett-row-desc">
                  {lang === "ru" ? "Нет данных об активных сессиях." : "No active sessions found."}
                </div>
              </div>
            )}

            {sessions.map((s) => (
              <div
                key={s.id}
                className="sett-row"
                style={{ justifyContent: "space-between", gap: 12 }}
              >
                <div className="sett-row-info">
                  <div
                    className="sett-row-title"
                    style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}
                  >
                    <span>
                      {s.device_label || (lang === "ru" ? "Устройство Vessel" : "Vessel Device")}
                    </span>
                    {s.current && (
                      <span
                        style={{
                          fontSize: 11,
                          fontWeight: 600,
                          padding: "2px 8px",
                          borderRadius: 999,
                          background: "var(--accent)",
                          color: "var(--accent-contrast-text)",
                        }}
                      >
                        {lang === "ru" ? "Это устройство" : "This device"}
                      </span>
                    )}
                    {s.legacy && (
                      <span
                        style={{
                          fontSize: 11,
                          padding: "2px 7px",
                          borderRadius: 999,
                          background: "var(--elev)",
                          border: "1px solid var(--border)",
                          color: "var(--text2)",
                        }}
                      >
                        legacy
                      </span>
                    )}
                  </div>
                  <div className="sett-row-desc">
                    {lang === "ru" ? "Активность: " : "Last active: "}
                    {formatSessionDate(s.last_active_at_ms)}
                    {" · "}
                    {lang === "ru" ? "Вход: " : "Signed in: "}
                    {formatSessionDate(s.created_at_ms)}
                  </div>
                </div>
                {!s.current && (
                  <button
                    type="button"
                    className="sett-btn-danger"
                    disabled={revokingId === s.id}
                    onClick={() => void handleRevokeSession(s.id)}
                  >
                    {revokingId === s.id
                      ? "..."
                      : lang === "ru"
                      ? "Завершить"
                      : "Revoke"}
                  </button>
                )}
              </div>
            ))}

            <div className="sett-row" style={{ justifyContent: "space-between", gap: 12 }}>
              <div className="sett-row-info">
                <div className="sett-row-title">
                  {lang === "ru" ? "Выйти со всех устройств" : "Sign out everywhere"}
                </div>
                <div className="sett-row-desc">
                  {lang === "ru"
                    ? "Мгновенно отзовёт все активные токены аккаунта на всех ПК."
                    : "Immediately revokes every active session token across all devices."}
                </div>
              </div>
              <button
                type="button"
                className="sett-btn-danger"
                disabled={loggingOutAll}
                onClick={() => void handleLogoutAll()}
              >
                {loggingOutAll
                  ? (lang === "ru" ? "Выход..." : "Signing out...")
                  : (lang === "ru" ? "Выйти везде" : "Sign out all")}
              </button>
            </div>
          </div>
        </>
      )}
    </div>
  );
}
