import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useNavigation, useSession, useToastActions } from "../../../store";
import { usePaywall } from "../../../lib/usePaywall";
import { PaywallDiamond } from "../../../components/PaywallLock";
import { IconUser } from "../../../components/Icons";
import * as api from "../../../api/commands";
import type {
  ActiveSessionInfo,
  ProfileLink,
  ProfileShowcaseItem,
  ProfileStyle,
} from "../../../api/types";
import {
  areProfileStatesEqual,
  DEFAULT_PROFILE_STYLE,
  normalizeLinkUrlInput,
  normalizeProfileStyle,
  type ProfileLinkKind,
} from "../../../lib/profileStyle";
import { ProfilePreviewCard } from "./profile/ProfilePreviewCard";
import { ProfileMediaControls } from "./profile/ProfileMediaControls";
import { ProfileStylePicker } from "./profile/ProfileStylePicker";
import { ProfileLinksEditor } from "./profile/ProfileLinksEditor";
import { ProfileFavoriteArtistsEditor } from "./profile/ProfileFavoriteArtistsEditor";
import { ProfileShowcaseEditor } from "./profile/ProfileShowcaseEditor";
import { UnsavedChangesBar } from "./profile/UnsavedChangesBar";
import css from "./profile/ProfileEditor.module.css";

interface UsersSectionProps {
  onClose?: () => void;
  onProfileLoadedOrSaved?: (profile: {
    displayName: string;
    username: string;
    avatarUrl: string;
  }) => void;
}

interface ProfileSnapshot {
  displayName: string;
  avatarUrl: string;
  bannerUrl: string;
  status: string;
  bio: string;
  style: ProfileStyle;
  links: ProfileLink[];
  showcase: ProfileShowcaseItem[];
  favoriteArtists: ProfileShowcaseItem[];
}

const EMPTY_SNAPSHOT: ProfileSnapshot = {
  displayName: "",
  avatarUrl: "",
  bannerUrl: "",
  status: "",
  bio: "",
  style: { ...DEFAULT_PROFILE_STYLE },
  links: [],
  showcase: [],
  favoriteArtists: [],
};

export function UsersSection({ onClose, onProfileLoadedOrSaved }: UsersSectionProps) {
  const { accountState, lang, logoutAccount } = useSession();
  const { navigateTo } = useNavigation();
  const { showToast } = useToastActions();
  const paywall = usePaywall();

  const [profileLoading, setProfileLoading] = useState(false);
  const [profileSaving, setProfileSaving] = useState(false);
  const [profileLoaded, setProfileLoaded] = useState(false);
  const [savedSnap, setSavedSnap] = useState<ProfileSnapshot>(EMPTY_SNAPSHOT);

  const [profileAvatarUrl, setProfileAvatarUrl] = useState("");
  const [profileBannerUrl, setProfileBannerUrl] = useState("");
  const [profileDisplayName, setProfileDisplayName] = useState("");
  const [profileStatus, setProfileStatus] = useState("");
  const [profileBio, setProfileBio] = useState("");
  const [profileStyle, setProfileStyle] = useState<ProfileStyle>({ ...DEFAULT_PROFILE_STYLE });
  const [profileLinks, setProfileLinks] = useState<ProfileLink[]>([]);
  const [profileShowcase, setProfileShowcase] = useState<ProfileShowcaseItem[]>([]);
  const [profileFavoriteArtists, setProfileFavoriteArtists] = useState<ProfileShowcaseItem[]>([]);
  const [croppingBanner, setCroppingBanner] = useState(false);
  const previewWrapRef = useRef<HTMLDivElement | null>(null);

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
    if (accountState?.kind !== "authenticated") {
      setSessions([]);
      return;
    }
    void loadSessions();
  }, [accountState?.kind, loadSessions]);

  const applyProfileSnapshot = useCallback((snap: ProfileSnapshot) => {
    setProfileDisplayName(snap.displayName);
    setProfileAvatarUrl(snap.avatarUrl);
    setProfileBannerUrl(snap.bannerUrl);
    setProfileStatus(snap.status);
    setProfileBio(snap.bio);
    setProfileStyle({ ...snap.style });
    setProfileLinks(snap.links.map((l) => ({ ...l })));
    setProfileShowcase(snap.showcase.map((s) => ({ ...s })));
    setProfileFavoriteArtists(snap.favoriteArtists.map((a) => ({ ...a })));
  }, []);

  useEffect(() => {
    if (accountState?.kind !== "authenticated") return;
    if (profileLoaded) return;
    let mounted = true;
    setProfileLoading(true);
    api
      .authGetProfile()
      .then((p) => {
        if (!mounted) return;
        const dn = p.display_name || p.username || "";
        const av = p.avatar_url || "";
        const snap: ProfileSnapshot = {
          displayName: dn,
          avatarUrl: av,
          bannerUrl: p.banner_url || "",
          status: p.status || "",
          bio: p.bio || "",
          style: normalizeProfileStyle(p.profile_style),
          links: p.profile_links ?? [],
          showcase: p.profile_showcase ?? [],
          favoriteArtists: p.favorite_artists ?? [],
        };
        setSavedSnap(snap);
        applyProfileSnapshot(snap);
        setProfileLoaded(true);
        onProfileLoadedOrSaved?.({
          displayName: dn,
          username: p.username,
          avatarUrl: av,
        });
      })
      .catch((e) => {
        console.error("Failed to load profile:", e);
      })
      .finally(() => {
        if (mounted) setProfileLoading(false);
      });
    return () => {
      mounted = false;
    };
  }, [accountState?.kind, profileLoaded, onProfileLoadedOrSaved, applyProfileSnapshot]);

  const currentSnap = useMemo<ProfileSnapshot>(
    () => ({
      displayName: profileDisplayName,
      avatarUrl: profileAvatarUrl,
      bannerUrl: profileBannerUrl,
      status: profileStatus,
      bio: profileBio,
      style: profileStyle,
      links: profileLinks,
      showcase: profileShowcase,
      favoriteArtists: profileFavoriteArtists,
    }),
    [
      profileDisplayName,
      profileAvatarUrl,
      profileBannerUrl,
      profileStatus,
      profileBio,
      profileStyle,
      profileLinks,
      profileShowcase,
      profileFavoriteArtists,
    ],
  );

  const isDirty = useMemo(
    () => profileLoaded && !areProfileStatesEqual(currentSnap, savedSnap),
    [profileLoaded, currentSnap, savedSnap],
  );

  const patchStyle = useCallback((patch: Partial<ProfileStyle>) => {
    setProfileStyle((prev) => ({ ...prev, ...patch }));
  }, []);

  const handleSaveProfile = async (toastOverride?: string) => {
    if (profileSaving) return;
    setProfileSaving(true);
    try {
      const cleanedLinks: ProfileLink[] = profileLinks
        .map((lnk) => ({
          kind: lnk.kind,
          label: lnk.label.trim(),
          url: normalizeLinkUrlInput(lnk.kind as ProfileLinkKind, lnk.url),
        }))
        .filter((lnk) => lnk.url.length > 0 && lnk.url !== "https://");

      const updated = await api.authUpdateProfile({
        display_name: profileDisplayName.trim() || null,
        avatar_url: profileAvatarUrl.trim() || null,
        banner_url: profileBannerUrl.trim() || null,
        status: profileStatus.trim() || null,
        bio: profileBio.trim() || null,
        profile_style: normalizeProfileStyle(profileStyle),
        profile_links: cleanedLinks,
        profile_showcase: profileShowcase,
        favorite_artists: profileFavoriteArtists,
      });

      const dn = updated.display_name || updated.username || "";
      const av = updated.avatar_url || "";
      const nextSnap: ProfileSnapshot = {
        displayName: dn,
        avatarUrl: av,
        bannerUrl: updated.banner_url || "",
        status: updated.status || "",
        bio: updated.bio || "",
        style: normalizeProfileStyle(updated.profile_style),
        links: updated.profile_links ?? [],
        showcase: updated.profile_showcase ?? [],
        favoriteArtists: updated.favorite_artists ?? [],
      };
      setSavedSnap(nextSnap);
      applyProfileSnapshot(nextSnap);
      setCroppingBanner(false);
      onProfileLoadedOrSaved?.({
        displayName: dn,
        username: updated.username,
        avatarUrl: av,
      });
      window.dispatchEvent(new CustomEvent("vessel:profile-updated"));
      showToast(toastOverride || (lang === "ru" ? "Профиль сохранён" : "Profile saved"));
    } catch (e) {
      showToast(String(e), true);
    } finally {
      setProfileSaving(false);
    }
  };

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
        lang === "ru" ? "Вы вышли со всех устройств" : "Logged out from all devices",
      );
    } catch (e) {
      showToast(String(e), true);
    } finally {
      setLoggingOutAll(false);
    }
  };

  const hasFrozenPaidProfile = useMemo(() => {
    if (!paywall.enforced) return false;
    const hasPaidStyle =
      !paywall.canCustomProfile &&
      (Boolean(profileStyle.accent_color) ||
        profileStyle.layout !== "classic" ||
        profileStyle.name_font !== "default" ||
        profileStyle.name_effect !== "none" ||
        profileStyle.background_mode === "color" ||
        profileStyle.background_mode === "custom" ||
        profileStyle.background_mode === "ambient_track");
    const hasFrozenLinks = profileLinks.length > paywall.maxProfileLinks;
    const hasFrozenShowcase = profileShowcase.length > paywall.maxShowcaseItems;
    const hasFrozenArtists = profileFavoriteArtists.length > paywall.maxFavoriteArtists;
    return hasPaidStyle || hasFrozenLinks || hasFrozenShowcase || hasFrozenArtists;
  }, [paywall, profileStyle, profileLinks.length, profileShowcase.length, profileFavoriteArtists.length]);

  const effectivePreviewStyle = useMemo<ProfileStyle>(() => {
    if (paywall.canCustomProfile) return profileStyle;
    return {
      ...DEFAULT_PROFILE_STYLE,
      banner_pos_x: profileStyle.banner_pos_x,
      banner_pos_y: profileStyle.banner_pos_y,
      banner_zoom: profileStyle.banner_zoom,
    };
  }, [paywall.canCustomProfile, profileStyle]);

  const effectivePreviewLinks = useMemo(
    () => profileLinks.slice(0, paywall.maxProfileLinks),
    [profileLinks, paywall.maxProfileLinks],
  );

  const effectivePreviewShowcase = useMemo(
    () => profileShowcase.slice(0, paywall.maxShowcaseItems),
    [profileShowcase, paywall.maxShowcaseItems],
  );

  const effectivePreviewFavoriteArtists = useMemo(
    () => profileFavoriteArtists.slice(0, paywall.maxFavoriteArtists),
    [profileFavoriteArtists, paywall.maxFavoriteArtists],
  );

  return (
    <div className={css.editorRoot}>
      <div className="sett-page-header">
        <h1 className="sett-page-title">
          {lang === "ru" ? "Профиль аккаунта" : "Account Profile"}
        </h1>
        <p className="sett-page-sub">
          {lang === "ru"
            ? "Оформление шапки, кадрирование, цвета, шрифты, ссылки и витрина любимой музыки."
            : "Customize your profile header, framing, accent color, fonts, links and showcase."}
        </p>
      </div>

      {accountState?.kind === "restoring" && (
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

      {accountState?.kind === "authenticated" && (
        <>
          {hasFrozenPaidProfile && (
            <div className="pw-frozen-banner">
              <div className="pw-frozen-banner-text">
                <PaywallDiamond size={15} />
                <span>
                  {lang === "ru"
                    ? "Твоё оформление профиля, ссылки и слоты витрины сохранены — продли Vessel+, чтобы вернуть их."
                    : "Your saved profile styling, links and extra showcase slots are preserved — renew Vessel+ to restore them."}
                </span>
              </div>
              <button
                type="button"
                className="pw-inline-pill"
                onClick={() => paywall.openPaywall("Оформление профиля", "Profile styling")}
              >
                {lang === "ru" ? "Открыть Vessel+" : "Get Vessel+"}
              </button>
            </div>
          )}

          {/* 1. Живая карточка-превью с интерактивным кадрированием баннера (бесплатно для всех) */}
          <div ref={previewWrapRef}>
            <ProfilePreviewCard
              lang={lang}
              username={accountState.username}
              userId={accountState.user_id}
              displayName={profileDisplayName}
              avatarUrl={profileAvatarUrl}
              bannerUrl={profileBannerUrl}
              status={profileStatus}
              bio={profileBio}
              style={effectivePreviewStyle}
              links={effectivePreviewLinks}
              showcase={effectivePreviewShowcase}
              croppingBanner={croppingBanner}
              saving={profileSaving}
              onToggleCropBanner={setCroppingBanner}
              onChangeBannerFrame={patchStyle}
              onOpenProfile={() => {
                onClose?.();
                navigateTo("user-profile", { userId: accountState.user_id });
              }}
              onSaveBannerFrame={() =>
                void handleSaveProfile(
                  lang === "ru" ? "Кадр баннера сохранён" : "Banner frame saved",
                )
              }
            />
          </div>

          {/* 2. Картинки, GIF-анимация и фон страницы */}
          <ProfileMediaControls
            lang={lang}
            avatarUrl={profileAvatarUrl}
            bannerUrl={profileBannerUrl}
            style={effectivePreviewStyle}
            canCustomProfile={paywall.canCustomProfile}
            canAnimatedAvatar={paywall.canAnimatedAvatar}
            canAnimatedBanner={paywall.canAnimatedBanner}
            onLockedClick={paywall.openPaywall}
            onChangeAvatar={setProfileAvatarUrl}
            onChangeBanner={setProfileBannerUrl}
            onChangeStyle={patchStyle}
            onStartBannerCrop={() => {
              setCroppingBanner(true);
              previewWrapRef.current?.scrollIntoView({ behavior: "smooth", block: "start" });
            }}
            showToast={showToast}
          />

          {/* 3. Оформление: цвет, раскладка, 7 шрифтов, 6 эффектов */}
          <ProfileStylePicker
            lang={lang}
            sampleName={profileDisplayName || accountState.username}
            style={effectivePreviewStyle}
            locked={!paywall.canCustomProfile}
            onLockedClick={paywall.openPaywall}
            onChangeStyle={patchStyle}
            onOpenStudio={() => {
              try {
                sessionStorage.setItem("vessel:open_profile_studio", "1");
              } catch {
                // ignore
              }
              onClose?.();
              navigateTo("user-profile", { userId: accountState.user_id });
            }}
          />

          {/* 4. Имя, статус, описание и кликабельные ссылки */}
          <div className="sett-section-label">
            {lang === "ru" ? "Имя, статус и ссылки" : "Identity & Links"}
          </div>
          <div className="sett-group-card">
            <div className="sett-row-col">
              <div className="sett-field-head">
                <label className="sett-row-title">
                  {lang === "ru" ? "Никнейм" : "Display Name"}
                </label>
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

            <div className="sett-row-col">
              <div className="sett-field-head">
                <label className="sett-row-title">
                  {lang === "ru" ? "Имя пользователя" : "Username"}
                </label>
                <span className="sett-field-counter">{accountState.username.length}/20</span>
              </div>
              <input
                type="text"
                readOnly
                className="sett-input sett-input-disabled"
                value={
                  accountState.username.startsWith("@")
                    ? accountState.username
                    : `@${accountState.username}`
                }
              />
            </div>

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

            <ProfileLinksEditor
              lang={lang}
              links={effectivePreviewLinks}
              maxLinks={paywall.maxProfileLinks}
              locked={paywall.maxProfileLinks === 0}
              onLockedClick={paywall.openPaywall}
              onChangeLinks={setProfileLinks}
            />
          </div>

          {/* 5. Любимые артисты (2 на Free, до 5 с подпиской) */}
          <ProfileFavoriteArtistsEditor
            lang={lang}
            items={effectivePreviewFavoriteArtists}
            maxItems={paywall.maxFavoriteArtists}
            onLockedClick={paywall.openPaywall}
            onChangeItems={setProfileFavoriteArtists}
          />

          {/* 6. Музыкальная витрина (3 на Free, до 10 с подпиской) */}
          <ProfileShowcaseEditor
            lang={lang}
            items={effectivePreviewShowcase}
            maxItems={paywall.maxShowcaseItems}
            onLockedClick={paywall.openPaywall}
            onChangeItems={setProfileShowcase}
          />

          {/* 6. Аккаунт и действия */}
          <div className="sett-group-card">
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
                  ? lang === "ru"
                    ? "Сохранение..."
                    : "Saving..."
                  : profileLoading
                    ? lang === "ru"
                      ? "Загрузка..."
                      : "Loading..."
                    : lang === "ru"
                      ? "Сохранить изменения"
                      : "Save Changes"}
              </button>
            </div>
          </div>

          {/* 7. Активные сессии */}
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
                  ? lang === "ru"
                    ? "Обновление..."
                    : "Refreshing..."
                  : lang === "ru"
                    ? "Обновить"
                    : "Refresh"}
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
                    {revokingId === s.id ? "..." : lang === "ru" ? "Завершить" : "Revoke"}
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
                  ? lang === "ru"
                    ? "Выход..."
                    : "Signing out..."
                  : lang === "ru"
                    ? "Выйти везде"
                    : "Sign out all"}
              </button>
            </div>
          </div>

          {isDirty && (
            <UnsavedChangesBar
              lang={lang}
              saving={profileSaving}
              onReset={() => {
                applyProfileSnapshot(savedSnap);
                setCroppingBanner(false);
              }}
              onSave={() => void handleSaveProfile()}
            />
          )}
        </>
      )}
    </div>
  );
}
