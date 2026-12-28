import { useRef, useState } from "react";
import type { Lang } from "../../../../i18n";
import type { ProfileLink, ProfileStyle } from "../../../../api/types";
import { AccountPlanBadge } from "../../../../components/AccountPlanBadge";
import { resolveArtworkUrl, safeCssUrl } from "../../../../lib/utils";
import {
  isValidHexColor,
  profileAccentCssVar,
  profileBannerImgStyle,
  profileNameClassNames,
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
  croppingBanner: boolean;
  onToggleCropBanner: (active: boolean) => void;
  onChangeBannerFrame: (patch: { banner_pos_x?: number; banner_pos_y?: number; banner_zoom?: number }) => void;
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
  croppingBanner,
  onToggleCropBanner,
  onChangeBannerFrame,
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
  const safeCustomBg =
    style.background_mode === "custom" ? resolveArtworkUrl(style.background_url?.trim()) : undefined;
  const shownName = displayName.trim() || username;
  const hasAccent = isValidHexColor(style.accent_color);
  const accentStyle = profileAccentCssVar(style.accent_color);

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
    // Перетаскивание вправо двигает изображение вправо -> object-position X уменьшается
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
  const bodyLayoutClass =
    style.layout === "centered"
      ? css.previewBodyCentered
      : style.layout === "editorial"
        ? css.previewBodyEditorial
        : "";

  const nameClasses = `${css.previewDisplayName} ${profileNameClassNames(
    style.name_font,
    style.name_effect,
    hasAccent,
  )}`;

  return (
    <div
      className={`${css.previewCard}${isImmersive ? ` ${css.previewCardImmersive}` : ""}`}
      style={accentStyle}
    >
      {safeCustomBg && (
        <div
          className={css.previewCardBg}
          style={{ backgroundImage: safeCssUrl(safeCustomBg) }}
        />
      )}

      <div
        ref={bannerBoxRef}
        className={`${css.previewBanner}${croppingBanner && safeBanner ? ` ${css.previewBannerCropping}` : ""}`}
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
        <div className={css.previewBannerFade} />

        {safeBanner && !bannerErr && (
          <div
            className={css.previewCropToolbar}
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
              onClick={() => onToggleCropBanner(!croppingBanner)}
            >
              {croppingBanner
                ? lang === "ru"
                  ? "Готово"
                  : "Done"
                : lang === "ru"
                  ? "Настроить кадр"
                  : "Adjust frame"}
            </button>
          </div>
        )}

        {croppingBanner && safeBanner && (
          <div className={css.previewCropHint}>
            {lang === "ru"
              ? "Перетаскивайте баннер мышкой и крутите зум"
              : "Drag banner to reposition and adjust zoom"}
          </div>
        )}
      </div>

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
    </div>
  );
}
