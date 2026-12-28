import { useRef, useState } from "react";
import type { Lang } from "../../../../i18n";
import type { ProfileLink, ProfileShowcaseItem, ProfileStyle } from "../../../../api/types";
import { AccountPlanBadge } from "../../../../components/AccountPlanBadge";
import { resolveArtworkUrl } from "../../../../lib/utils";
import {
  isValidHexColor,
  profileBannerImgStyle,
  profileNameClassNames,
  profileStyleCssVars,
} from "../../../../lib/profileStyle";
import { ProfileLinkIcon } from "./ProfileLinkIcon";
import css from "./ProfileEditor.module.css";

interface Props {
  lang: Lang;
  username: string;
  userId: string;
  displayName: string;
  avatarUrl: string;
  bannerUrl: string;
  status: string;
  bio: string;
  style: ProfileStyle;
  links: ProfileLink[];
  showcase?: ProfileShowcaseItem[];
  croppingBanner: boolean;
  saving?: boolean;
  onToggleCropBanner: (active: boolean) => void;
  onChangeBannerFrame: (patch: { banner_pos_x?: number; banner_pos_y?: number; banner_zoom?: number }) => void;
  onSaveBannerFrame: () => void;
}

export function ProfilePreviewCard({
  lang,
  username,
  userId,
  displayName,
  avatarUrl,
  bannerUrl,
  status,
  bio,
  style,
  links,
  showcase = [],
  croppingBanner,
  saving = false,
  onToggleCropBanner,
  onChangeBannerFrame,
  onSaveBannerFrame,
}: Props) {
  const [bannerErr, setBannerErr] = useState(false);
  const [avatarErr, setAvatarErr] = useState(false);
  const bannerBoxRef = useRef<HTMLDivElement | null>(null);
  const dragRef = useRef<{
    startX: number;
    startY: number;
    originPosX: number;
    originPosY: number;
  } | null>(null);

  const safeBanner = resolveArtworkUrl(bannerUrl.trim());
  const safeAvatar = resolveArtworkUrl(avatarUrl.trim());
  const shownName = displayName.trim() || username;
  const hasAccent = isValidHexColor(style.accent_color);
  const cssVars = profileStyleCssVars(style);

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!croppingBanner || !safeBanner) return;
    e.preventDefault();
    e.currentTarget.setPointerCapture(e.pointerId);
    dragRef.current = {
      startX: e.clientX,
      startY: e.clientY,
      originPosX: style.banner_pos_x,
      originPosY: style.banner_pos_y,
    };
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const drag = dragRef.current;
    const box = bannerBoxRef.current;
    if (!drag || !box) return;
    const rect = box.getBoundingClientRect();
    const dx = ((e.clientX - drag.startX) / Math.max(rect.width, 1)) * 100;
    const dy = ((e.clientY - drag.startY) / Math.max(rect.height, 1)) * 100;
    const nextX = Math.min(100, Math.max(0, drag.originPosX - dx));
    const nextY = Math.min(100, Math.max(0, drag.originPosY - dy));
    onChangeBannerFrame({
      banner_pos_x: Math.round(nextX * 10) / 10,
      banner_pos_y: Math.round(nextY * 10) / 10,
    });
  };

  const handlePointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    if (dragRef.current) {
      dragRef.current = null;
      if (e.currentTarget.hasPointerCapture(e.pointerId)) {
        e.currentTarget.releasePointerCapture(e.pointerId);
      }
    }
  };

  const isImmersive = style.layout === "immersive";
  const isSidebar = style.layout === "sidebar";
  const bodyLayoutClass =
    style.layout === "centered" ? css.previewBodyCentered : "";

  const nameClasses = `${css.previewDisplayName} ${profileNameClassNames(
    style.name_font,
    style.name_effect,
    hasAccent,
  )}`;

  const renderBannerBox = (extraClass = "", compactToolbar = false) => (
    <div
      ref={bannerBoxRef}
      className={`${css.previewBanner}${extraClass ? ` ${extraClass}` : ""}${
        croppingBanner && safeBanner ? ` ${css.previewBannerCropping}` : ""
      }`}
      onPointerDown={handlePointerDown}
      onPointerMove={handlePointerMove}
      onPointerUp={handlePointerUp}
      onPointerCancel={handlePointerUp}
    >
      {safeBanner && !bannerErr && (
        <img
          key={safeBanner}
          src={safeBanner}
          alt="Banner"
          className={css.previewBannerImg}
          style={profileBannerImgStyle(style)}
          onLoad={() => setBannerErr(false)}
          onError={() => setBannerErr(true)}
          draggable={false}
        />
      )}
      <div className={css.previewBannerDim} />
      <div className={css.previewBannerFade} />

      {safeBanner && !bannerErr && (
        <div
          className={`${css.previewCropToolbar}${compactToolbar ? ` ${css.previewCropToolbarCompact}` : ""}`}
          onPointerDown={(e) => e.stopPropagation()}
        >
          {croppingBanner && (
            <>
              <input
                type="range"
                min={1}
                max={2.2}
                step={0.05}
                value={style.banner_zoom}
                onChange={(e) =>
                  onChangeBannerFrame({ banner_zoom: parseFloat(e.target.value) || 1 })
                }
                className={css.previewCropSlider}
                aria-label={lang === "ru" ? "Масштаб баннера" : "Banner zoom"}
              />
              {!compactToolbar && (
                <span style={{ fontSize: 11, fontWeight: 700, color: "var(--text2)" }}>
                  {style.banner_zoom.toFixed(1)}×
                </span>
              )}
              <button
                type="button"
                className={css.previewCropBtn}
                onClick={() =>
                  onChangeBannerFrame({ banner_pos_x: 50, banner_pos_y: 50, banner_zoom: 1 })
                }
              >
                {lang === "ru" ? "Сброс" : "Reset"}
              </button>
            </>
          )}
          <button
            type="button"
            className={`${css.previewCropBtn}${croppingBanner ? ` ${css.previewCropBtnActive}` : ""}`}
            disabled={saving}
            onClick={() => {
              if (croppingBanner) {
                onSaveBannerFrame();
              } else {
                onToggleCropBanner(true);
              }
            }}
          >
            {croppingBanner
              ? saving
                ? lang === "ru"
                  ? "…"
                  : "…"
                : lang === "ru"
                  ? "Сохранить"
                  : "Save"
              : compactToolbar
                ? lang === "ru"
                  ? "Кадр"
                  : "Crop"
                : lang === "ru"
                  ? "Настроить кадр"
                  : "Adjust frame"}
          </button>
        </div>
      )}

      {croppingBanner && safeBanner && !compactToolbar && (
        <div className={css.previewCropHint}>
          {lang === "ru"
            ? `Фокус ${Math.round(style.banner_pos_x)}% / ${Math.round(style.banner_pos_y)}% · Перетащите баннер и нажмите «Сохранить»`
            : `Focus ${Math.round(style.banner_pos_x)}% / ${Math.round(style.banner_pos_y)}% · Drag and click Save`}
        </div>
      )}
    </div>
  );

  return (
    <div
      className={`${css.previewCard}${isImmersive ? ` ${css.previewCardImmersive}` : ""}${
        isSidebar ? ` ${css.previewCardSidebarMode}` : ""
      }`}
      style={cssVars}
    >
      {isSidebar ? (
        <div className={css.previewBodySidebar}>
          <div className={css.previewSidebarCard}>
            {renderBannerBox(css.previewSidebarBanner, true)}
            <div className={css.previewSidebarInner}>
              <div className={css.previewAvatar}>
                {safeAvatar && !avatarErr ? (
                  <img
                    key={safeAvatar}
                    src={safeAvatar}
                    alt="Avatar"
                    onLoad={() => setAvatarErr(false)}
                    onError={() => setAvatarErr(true)}
                  />
                ) : (
                  <span>{shownName.slice(0, 1).toUpperCase()}</span>
                )}
              </div>
              <span className={nameClasses} style={{ fontSize: 18 }}>
                {shownName}
              </span>
              <span className={css.previewHandle}>@{username.replace(/^@+/, "")}</span>
              <AccountPlanBadge lang={lang} />
              {status.trim() && <div className={css.previewStatus}>{status.trim()}</div>}
            </div>
          </div>

          <div className={css.previewSidebarRight}>
            <div className={css.previewSidebarStatsRow}>
              <div className={css.previewSidebarStatTile}>
                <span className={css.previewSidebarStatLbl}>
                  {lang === "ru" ? "Профиль" : "Profile"}
                </span>
                <span className={css.previewSidebarStatVal}>
                  {lang === "ru" ? "Боковая панель" : "Sidebar"}
                </span>
              </div>
              <div className={css.previewSidebarStatTile}>
                <span className={css.previewSidebarStatLbl}>
                  {lang === "ru" ? "Витрина" : "Showcase"}
                </span>
                <span className={css.previewSidebarStatVal}>
                  {showcase.length} {lang === "ru" ? "слотов" : "items"}
                </span>
              </div>
              <div className={css.previewSidebarStatTile}>
                <span className={css.previewSidebarStatLbl}>
                  {lang === "ru" ? "Ссылки" : "Links"}
                </span>
                <span className={css.previewSidebarStatVal}>{links.length}</span>
              </div>
            </div>

            {bio.trim() && <div className={css.previewBio}>{bio.trim()}</div>}

            {showcase.length > 0 ? (
              <div className={css.previewSidebarShowcaseRow}>
                {showcase.slice(0, 4).map((item, idx) => {
                  const art = resolveArtworkUrl(item.artwork_url);
                  return (
                    <div
                      key={`${item.kind}-${item.id}-${idx}`}
                      className={css.previewSidebarShowcaseCard}
                    >
                      {art && <img src={art} alt="" className={css.previewSidebarShowcaseImg} />}
                      <div className={css.previewSidebarShowcaseScrim} />
                      <span className={css.previewSidebarShowcaseTitle}>{item.title}</span>
                    </div>
                  );
                })}
              </div>
            ) : (
              <div className={css.previewSidebarEmptyHint}>
                {lang === "ru"
                  ? "Здесь появятся карточки твоей витрины и статистика прослушиваний"
                  : "Your showcase items and listening stats will appear here"}
              </div>
            )}

            {links.length > 0 && (
              <div className={css.previewLinksRow}>
                {links.map((lnk, idx) => (
                  <span key={`${lnk.kind}-${idx}`} className={css.previewLinkPill}>
                    <ProfileLinkIcon kind={lnk.kind} size={12} />
                    <span>{lnk.label || lnk.kind}</span>
                  </span>
                ))}
              </div>
            )}
          </div>
        </div>
      ) : (
        <>
          {renderBannerBox()}
          <div className={`${css.previewBody} ${bodyLayoutClass}`}>
            <div className={css.previewAvatar}>
              {safeAvatar && !avatarErr ? (
                <img
                  key={safeAvatar}
                  src={safeAvatar}
                  alt="Avatar"
                  onLoad={() => setAvatarErr(false)}
                  onError={() => setAvatarErr(true)}
                />
              ) : (
                <span>{shownName.slice(0, 1).toUpperCase()}</span>
              )}
            </div>

            <div className={css.previewIdentity}>
              <div className={css.previewNameRow}>
                <span className={nameClasses}>{shownName}</span>
                <span className={css.previewHandle}>
                  @{username.replace(/^@+/, "")} · ID {userId.slice(0, 8)}
                </span>
                <AccountPlanBadge lang={lang} />
              </div>

              {status.trim() && <div className={css.previewStatus}>{status.trim()}</div>}
              {bio.trim() && <div className={css.previewBio}>{bio.trim()}</div>}

              {links.length > 0 && (
                <div className={css.previewLinksRow}>
                  {links.map((lnk, idx) => (
                    <span key={`${lnk.kind}-${idx}`} className={css.previewLinkPill}>
                      <ProfileLinkIcon kind={lnk.kind} size={12} />
                      <span>{lnk.label || lnk.kind}</span>
                    </span>
                  ))}
                </div>
              )}
            </div>
          </div>
        </>
      )}
    </div>
  );
}
