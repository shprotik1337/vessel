import { useEffect } from "react";
import { createPortal } from "react-dom";
import type { Lang } from "../../../../i18n";
import type {
  ProfileLink,
  ProfileShowcaseItem,
  ProfileStyle,
} from "../../../../api/types";
import { ProfileMediaControls } from "./ProfileMediaControls";
import { ProfileStylePicker } from "./ProfileStylePicker";
import { ProfileLinksEditor } from "./ProfileLinksEditor";
import { ProfileFavoriteArtistsEditor } from "./ProfileFavoriteArtistsEditor";
import { ProfileShowcaseEditor } from "./ProfileShowcaseEditor";
import styles from "./ProfileStudioDrawer.module.css";

export type ProfileStudioTab = "identity" | "media" | "style" | "showcase";

export interface ProfileStudioDraft {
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

interface ProfileStudioDrawerProps {
  lang: Lang;
  username: string;
  draft: ProfileStudioDraft;
  isDirty: boolean;
  saving: boolean;
  activeTab: ProfileStudioTab;
  collapsed: boolean;
  croppingBanner: boolean;
  canCustomProfile: boolean;
  canAnimatedAvatar: boolean;
  canAnimatedBanner: boolean;
  maxProfileLinks: number;
  maxShowcaseItems: number;
  maxFavoriteArtists: number;
  onLockedClick: (featureRu: string, featureEn: string) => void;
  onChangeTab: (tab: ProfileStudioTab) => void;
  onToggleCollapsed: () => void;
  onToggleCropBanner: (active: boolean) => void;
  onChangeDraft: (patch: Partial<ProfileStudioDraft>) => void;
  onChangeStyle: (patch: Partial<ProfileStyle>) => void;
  onSave: () => void;
  onDiscard: () => void;
  onRequestClose: () => void;
  showToast: (msg: string, isError?: boolean) => void;
}

export function ProfileStudioDrawer({
  lang,
  username,
  draft,
  isDirty,
  saving,
  activeTab,
  collapsed,
  croppingBanner,
  canCustomProfile,
  canAnimatedAvatar,
  canAnimatedBanner,
  maxProfileLinks,
  maxShowcaseItems,
  maxFavoriteArtists,
  onLockedClick,
  onChangeTab,
  onToggleCollapsed,
  onToggleCropBanner,
  onChangeDraft,
  onChangeStyle,
  onSave,
  onDiscard,
  onRequestClose,
  showToast,
}: ProfileStudioDrawerProps) {
  const ru = lang === "ru";

  // Escape закрывает кадрирование, либо сворачивает/закрывает редактор
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      const target = e.target as HTMLElement | null;
      if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA")) {
        target.blur();
        return;
      }
      if (croppingBanner) {
        onToggleCropBanner(false);
        return;
      }
      onRequestClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [croppingBanner, onToggleCropBanner, onRequestClose]);

  const tabs: readonly { id: ProfileStudioTab; ru: string; en: string }[] = [
    { id: "identity", ru: "Основное", en: "Info" },
    { id: "media", ru: "Медиа", en: "Media" },
    { id: "style", ru: "Стиль", en: "Style" },
    { id: "showcase", ru: "Витрина", en: "Showcase" },
  ];

  return createPortal(
    <>
      <div
        className={`${styles.peekPill}${collapsed ? ` ${styles.peekPillVisible}` : ""}`}
        aria-hidden={!collapsed}
      >
        <span className={styles.peekLabel}>
          {ru ? "Предпросмотр профиля" : "Profile Preview"}
        </span>
        <button type="button" className={styles.btn} onClick={onToggleCollapsed}>
          {ru ? "Вернуть панель" : "Show editor"}
        </button>
        {isDirty && (
          <button
            type="button"
            className={`${styles.btn} ${styles.btnPrimary}`}
            disabled={saving}
            onClick={onSave}
          >
            {saving ? (ru ? "Сохранение..." : "Saving...") : ru ? "Сохранить" : "Save"}
          </button>
        )}
      </div>

      <aside
        className={`${styles.drawer}${collapsed ? ` ${styles.drawerCollapsed}` : ""}`}
        role="region"
        aria-hidden={collapsed}
        aria-label={ru ? "Редактор профиля" : "Profile Studio"}
      >
      <div className={styles.header}>
        <div className={styles.headerTitleGroup}>
          <span className={styles.title}>
            {ru ? "Редактор профиля" : "Profile Studio"}
          </span>
          <span className={styles.subtitle}>
            {ru ? "Изменения сразу видны слева" : "Live preview updates on the left"}
          </span>
        </div>
        <div className={styles.headerActions}>
          <button
            type="button"
            className={styles.iconAction}
            onClick={onToggleCollapsed}
            title={ru ? "Скрыть панель и посмотреть во весь экран" : "Hide panel to preview full screen"}
            aria-label={ru ? "Скрыть панель" : "Hide panel"}
          >
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
              <path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z" />
              <circle cx="12" cy="12" r="3" />
            </svg>
          </button>
          <button
            type="button"
            className={styles.iconAction}
            onClick={onRequestClose}
            title={ru ? "Закрыть редактор" : "Close editor"}
            aria-label={ru ? "Закрыть редактор" : "Close editor"}
          >
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round">
              <line x1="18" y1="6" x2="6" y2="18" />
              <line x1="6" y1="6" x2="18" y2="18" />
            </svg>
          </button>
        </div>
      </div>

      <div className={styles.tabBar} role="tablist">
        {tabs.map((tab) => (
          <button
            key={tab.id}
            type="button"
            role="tab"
            aria-selected={activeTab === tab.id}
            className={`${styles.tabBtn} ${activeTab === tab.id ? styles.tabBtnActive : ""}`}
            onClick={() => onChangeTab(tab.id)}
          >
            {ru ? tab.ru : tab.en}
          </button>
        ))}
      </div>

      <div className={styles.body} data-studio-compact="1">
        {activeTab === "identity" && (
          <>
            <div className="sett-group-card">
              <div className="sett-row-col">
                <div className="sett-field-head">
                  <label className="sett-row-title">{ru ? "Никнейм" : "Display Name"}</label>
                  <span className="sett-field-counter">{draft.displayName.length}/32</span>
                </div>
                <input
                  type="text"
                  maxLength={32}
                  className="sett-input"
                  value={draft.displayName}
                  onChange={(e) => onChangeDraft({ displayName: e.target.value.slice(0, 32) })}
                  placeholder={ru ? "Отображаемое имя" : "Display name"}
                />
              </div>

              <div className="sett-row-col">
                <div className="sett-field-head">
                  <label className="sett-row-title">{ru ? "Имя пользователя" : "Username"}</label>
                </div>
                <input
                  type="text"
                  readOnly
                  className="sett-input sett-input-disabled"
                  value={username.startsWith("@") ? username : `@${username}`}
                />
              </div>

              <div className="sett-row-col">
                <div className="sett-field-head">
                  <label className="sett-row-title">{ru ? "Статус" : "Status"}</label>
                  <span className="sett-field-counter">{draft.status.length}/60</span>
                </div>
                <input
                  type="text"
                  maxLength={60}
                  className="sett-input"
                  value={draft.status}
                  onChange={(e) => onChangeDraft({ status: e.target.value.slice(0, 60) })}
                  placeholder={ru ? "Короткий статус в профиле" : "Short status"}
                />
              </div>

              <div className="sett-row-col">
                <div className="sett-field-head">
                  <label className="sett-row-title">{ru ? "О себе" : "About"}</label>
                  <span className="sett-field-counter">{draft.bio.length}/200</span>
                </div>
                <textarea
                  maxLength={200}
                  rows={3}
                  className="sett-textarea"
                  value={draft.bio}
                  onChange={(e) => onChangeDraft({ bio: e.target.value.slice(0, 200) })}
                  placeholder={
                    ru
                      ? "Расскажите немного о себе или музыкальных предпочтениях"
                      : "Tell a bit about yourself or your music taste"
                  }
                />
              </div>

              <ProfileLinksEditor
                lang={lang}
                links={draft.links.slice(0, maxProfileLinks)}
                maxLinks={maxProfileLinks}
                locked={maxProfileLinks === 0}
                onLockedClick={onLockedClick}
                onChangeLinks={(links) => onChangeDraft({ links })}
              />
            </div>
          </>
        )}

        {activeTab === "media" && (
          <>
            {croppingBanner && (
              <div className={styles.cropNotice}>
                <div className={styles.cropNoticeHead}>
                  <span>{ru ? "Кадрирование баннера" : "Banner framing"}</span>
                  <button
                    type="button"
                    className={`${styles.btn} ${styles.btnPrimary}`}
                    onClick={() => onToggleCropBanner(false)}
                  >
                    {ru ? "Готово" : "Done"}
                  </button>
                </div>
                <span className={styles.cropNoticeHint}>
                  {ru
                    ? "Тяните мышкой прямо по баннеру профиля слева, чтобы выровнять кадр."
                    : "Drag directly on the profile banner on the left to adjust framing."}
                </span>
                <label className={styles.cropZoomRow}>
                  <span>{ru ? "Масштаб" : "Zoom"}</span>
                  <input
                    type="range"
                    min={1}
                    max={2.2}
                    step={0.02}
                    value={draft.style.banner_zoom}
                    onChange={(e) =>
                      onChangeStyle({ banner_zoom: parseFloat(e.target.value) || 1 })
                    }
                    className={styles.cropZoomSlider}
                  />
                  <span>{Math.round(draft.style.banner_zoom * 100)}%</span>
                </label>
              </div>
            )}

            <ProfileMediaControls
              lang={lang}
              avatarUrl={draft.avatarUrl}
              bannerUrl={draft.bannerUrl}
              style={draft.style}
              canCustomProfile={canCustomProfile}
              canAnimatedAvatar={canAnimatedAvatar}
              canAnimatedBanner={canAnimatedBanner}
              onLockedClick={onLockedClick}
              onChangeAvatar={(avatarUrl) => onChangeDraft({ avatarUrl })}
              onChangeBanner={(bannerUrl) => onChangeDraft({ bannerUrl })}
              onChangeStyle={onChangeStyle}
              onStartBannerCrop={() => onToggleCropBanner(true)}
              showToast={showToast}
            />
          </>
        )}

        {activeTab === "style" && (
          <ProfileStylePicker
            lang={lang}
            sampleName={draft.displayName || username}
            style={draft.style}
            locked={!canCustomProfile}
            onLockedClick={onLockedClick}
            onChangeStyle={onChangeStyle}
          />
        )}

        {activeTab === "showcase" && (
          <>
            <ProfileFavoriteArtistsEditor
              lang={lang}
              items={draft.favoriteArtists.slice(0, maxFavoriteArtists)}
              maxItems={maxFavoriteArtists}
              onLockedClick={onLockedClick}
              onChangeItems={(favoriteArtists) => onChangeDraft({ favoriteArtists })}
            />
            <ProfileShowcaseEditor
              lang={lang}
              items={draft.showcase.slice(0, maxShowcaseItems)}
              maxItems={maxShowcaseItems}
              onLockedClick={onLockedClick}
              onChangeItems={(showcase) => onChangeDraft({ showcase })}
            />
          </>
        )}
      </div>

      <div className={styles.footer}>
        <div className={styles.statusText}>
          <span>
            {isDirty
              ? ru
                ? "Не сохранено"
                : "Unsaved changes"
              : ru
                ? "Изменений нет"
                : "Up to date"}
          </span>
        </div>
        <div className={styles.footerActions}>
          {isDirty && (
            <button
              type="button"
              className={styles.btn}
              disabled={saving}
              onClick={onDiscard}
            >
              {ru ? "Сбросить" : "Reset"}
            </button>
          )}
          <button
            type="button"
            className={`${styles.btn} ${styles.btnPrimary}`}
            disabled={!isDirty || saving}
            onClick={onSave}
          >
            {saving ? (ru ? "Сохранение..." : "Saving...") : ru ? "Сохранить" : "Save"}
          </button>
        </div>
      </div>
      </aside>
    </>,
    document.body,
  );
}
