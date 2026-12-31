import { useRef, useState, type CSSProperties } from "react";
import type { Lang } from "../../../../i18n";
import type { ProfileStyle } from "../../../../api/types";
import { IconBackground } from "../../../../components/Icons";
import { PaywallDiamond } from "../../../../components/PaywallLock";
import { resolveArtworkUrl } from "../../../../lib/utils";
import {
  fileToDataUrl,
  isAnimatedImageFile,
  isAnimatedWebpBytes,
  isValidHexColor,
  PROFILE_BG_COLOR_SWATCHES,
  type ProfileBackgroundMode,
} from "../../../../lib/profileStyle";
import * as api from "../../../../api/commands";
import { ProfileAvatarCropModal } from "./ProfileAvatarCropModal";
import css from "./ProfileEditor.module.css";

interface Props {
  lang: Lang;
  avatarUrl: string;
  bannerUrl: string;
  style: ProfileStyle;
  canCustomProfile?: boolean;
  canAnimatedAvatar?: boolean;
  canAnimatedBanner?: boolean;
  onLockedClick?: (featureRu: string, featureEn: string) => void;
  onChangeAvatar: (url: string) => void;
  onChangeBanner: (url: string) => void;
  onChangeStyle: (patch: Partial<ProfileStyle>) => void;
  onStartBannerCrop: () => void;
  showToast: (msg: string, isError?: boolean) => void;
}

const BG_MODES: readonly { id: ProfileBackgroundMode; ru: string; en: string }[] = [
  { id: "color", ru: "Цвет / Градиент", en: "Color / Gradient" },
  { id: "custom", ru: "Свой файл", en: "Custom image" },
  { id: "banner", ru: "Как баннер", en: "From banner" },
  { id: "ambient_track", ru: "Живой трек", en: "Live track" },
  { id: "none", ru: "Без фона", en: "None" },
];

export function ProfileMediaControls({
  lang,
  avatarUrl,
  bannerUrl,
  style,
  canCustomProfile = true,
  canAnimatedAvatar = true,
  canAnimatedBanner = true,
  onLockedClick,
  onChangeAvatar,
  onChangeBanner,
  onChangeStyle,
  onStartBannerCrop,
  showToast,
}: Props) {
  const avatarRef = useRef<HTMLInputElement | null>(null);
  const bannerRef = useRef<HTMLInputElement | null>(null);
  const bgRef = useRef<HTMLInputElement | null>(null);

  const [uploadingSlot, setUploadingSlot] = useState<string | null>(null);
  const [cropAvatarSource, setCropAvatarSource] = useState<string | null>(null);

  const uploadToServer = async (
    slot: "avatar" | "banner" | "background",
    dataUrl: string,
  ): Promise<string> => {
    setUploadingSlot(slot);
    try {
      const resp = await api.authUploadProfileMedia(slot, dataUrl);
      return resp.url;
    } finally {
      setUploadingSlot(null);
    }
  };

  const handleFilePick = async (
    slot: "avatar" | "banner" | "background",
    file: File,
  ) => {
    if (!file.type.startsWith("image/") && !/\.(png|jpe?g|webp|gif)$/i.test(file.name)) {
      showToast(
        lang === "ru"
          ? "Поддерживаются только PNG, JPEG, WebP и GIF"
          : "Only PNG, JPEG, WebP and GIF images are supported",
        true,
      );
      return;
    }
    const maxBytes = 8 * 1024 * 1024;
    if (file.size > maxBytes) {
      showToast(
        lang === "ru" ? "Файл слишком велик (максимум 8 МБ)" : "File is too large (max 8 MB)",
        true,
      );
      return;
    }
    try {
      const buf = await file.arrayBuffer();
      const animated = isAnimatedImageFile(file) || (await isAnimatedWebpBytes(buf));
      if (animated) {
        if (slot === "avatar" && !canAnimatedAvatar) {
          onLockedClick?.("Анимированный аватар", "Animated avatar");
          return;
        }
        if (slot !== "avatar" && !canAnimatedBanner) {
          onLockedClick?.("Анимированный баннер и фон", "Animated banner & background");
          return;
        }
      }
      if (slot === "background" && !canCustomProfile) {
        onLockedClick?.("Свой фон страницы профиля", "Custom profile background");
        return;
      }
      const dataUrl = await fileToDataUrl(file);

      if (slot === "avatar" && !animated) {
        setCropAvatarSource(dataUrl);
        return;
      }

      const uploadedUrl = await uploadToServer(slot, dataUrl);
      if (slot === "avatar") {
        onChangeAvatar(uploadedUrl);
      } else if (slot === "banner") {
        onChangeBanner(uploadedUrl);
        onChangeStyle({ banner_pos_x: 50, banner_pos_y: 50, banner_zoom: 1 });
      } else {
        onChangeStyle({ background_mode: "custom", background_url: uploadedUrl, background_blur: 0 });
      }
      showToast(
        animated
          ? lang === "ru"
            ? "Анимированное изображение загружено"
            : "Animated image uploaded"
          : lang === "ru"
            ? "Изображение загружено"
            : "Image uploaded",
      );
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const formatUrlLabel = (u: string) => {
    if (u.startsWith("/api/v1/media/profile/")) {
      return lang === "ru" ? "Загружено на сервер Vessel" : "Uploaded to Vessel";
    }
    if (u.startsWith("data:")) {
      return lang === "ru" ? "Локальный файл" : "Local file";
    }
    return u;
  };

  const safeAvatar = resolveArtworkUrl(avatarUrl.trim());
  const safeBanner = resolveArtworkUrl(bannerUrl.trim());
  const safeBg = resolveArtworkUrl(style.background_url?.trim());
  const hasBgColor = isValidHexColor(style.background_color);

  return (
    <>
      <div className="sett-section-label">
        {lang === "ru" ? "Картинки и фон" : "Media & Background"}
      </div>
      <div className="sett-group-card">
        {/* Avatar Row */}
        <div className="sett-row-col">
          <input
            ref={avatarRef}
            type="file"
            accept="image/png,image/jpeg,image/webp,image/gif"
            style={{ display: "none" }}
            onChange={(e) => {
              const f = e.target.files?.[0];
              if (f) void handleFilePick("avatar", f);
              e.target.value = "";
            }}
          />
          <div className={css.mediaRow}>
            <div className={`${css.mediaThumb} ${css.mediaThumbRound}`}>
              {safeAvatar ? <img src={safeAvatar} alt="" /> : <IconBackground size={16} />}
            </div>
            <div className={css.mediaLabel}>{lang === "ru" ? "Аватар" : "Avatar"}</div>
            <div className={css.mediaInputWrap}>
              {avatarUrl.startsWith("/api/v1/media/profile/") || avatarUrl.startsWith("data:") ? (
                <div className="sett-input sett-input-readonly-tag">{formatUrlLabel(avatarUrl)}</div>
              ) : (
                <input
                  type="text"
                  className="sett-input"
                  value={avatarUrl}
                  onChange={(e) => onChangeAvatar(e.target.value)}
                  placeholder={lang === "ru" ? "Ссылка или PNG/JPG/WebP/GIF" : "URL or image file"}
                />
              )}
              {avatarUrl && (
                <button
                  type="button"
                  className="sett-icon-btn"
                  onClick={() => onChangeAvatar("")}
                  title={lang === "ru" ? "Удалить" : "Remove"}
                >
                  ✕
                </button>
              )}
              <button
                type="button"
                className="sett-icon-btn"
                disabled={uploadingSlot === "avatar"}
                onClick={() => avatarRef.current?.click()}
                title={lang === "ru" ? "Загрузить с диска (вкл. GIF)" : "Upload file"}
              >
                {uploadingSlot === "avatar" ? "…" : <IconBackground size={15} />}
              </button>
            </div>
          </div>
        </div>

        {/* Banner Row + Blur & Dim Controls */}
        <div className="sett-row-col">
          <input
            ref={bannerRef}
            type="file"
            accept="image/png,image/jpeg,image/webp,image/gif"
            style={{ display: "none" }}
            onChange={(e) => {
              const f = e.target.files?.[0];
              if (f) void handleFilePick("banner", f);
              e.target.value = "";
            }}
          />
          <div className={css.mediaRow}>
            <div className={`${css.mediaThumb} ${css.mediaThumbWide}`}>
              {safeBanner ? <img src={safeBanner} alt="" /> : <IconBackground size={16} />}
            </div>
            <div className={css.mediaLabel}>{lang === "ru" ? "Баннер" : "Banner"}</div>
            <div className={css.mediaInputWrap}>
              {bannerUrl.startsWith("/api/v1/media/profile/") || bannerUrl.startsWith("data:") ? (
                <div className="sett-input sett-input-readonly-tag">{formatUrlLabel(bannerUrl)}</div>
              ) : (
                <input
                  type="text"
                  className="sett-input"
                  value={bannerUrl}
                  onChange={(e) => onChangeBanner(e.target.value)}
                  placeholder={lang === "ru" ? "Ссылка или PNG/JPG/WebP/GIF" : "URL or image file"}
                />
              )}
              {safeBanner && (
                <button
                  type="button"
                  className={css.chipBtn}
                  onClick={onStartBannerCrop}
                >
                  {lang === "ru" ? "Кадр" : "Crop"}
                </button>
              )}
              {bannerUrl && (
                <button
                  type="button"
                  className="sett-icon-btn"
                  onClick={() => onChangeBanner("")}
                  title={lang === "ru" ? "Удалить" : "Remove"}
                >
                  ✕
                </button>
              )}
              <button
                type="button"
                className="sett-icon-btn"
                disabled={uploadingSlot === "banner"}
                onClick={() => bannerRef.current?.click()}
                title={lang === "ru" ? "Загрузить баннер (вкл. GIF)" : "Upload banner"}
              >
                {uploadingSlot === "banner" ? "…" : <IconBackground size={15} />}
              </button>
            </div>
          </div>

          {safeBanner && canCustomProfile && (
            <div className={css.sliderGrid}>
              <label className={css.sliderControl}>
                <span className={css.sliderHead}>
                  <span>{lang === "ru" ? "Размытие баннера" : "Banner blur"}</span>
                  <span>{Math.round(style.banner_blur)} px</span>
                </span>
                <input
                  type="range"
                  min={0}
                  max={16}
                  step={1}
                  value={style.banner_blur}
                  onChange={(e) => onChangeStyle({ banner_blur: parseFloat(e.target.value) || 0 })}
                  className={css.sliderInput}
                />
              </label>
              <label className={css.sliderControl}>
                <span className={css.sliderHead}>
                  <span>{lang === "ru" ? "Затемнение баннера" : "Banner dim"}</span>
                  <span>{Math.round(style.banner_dim)}%</span>
                </span>
                <input
                  type="range"
                  min={0}
                  max={75}
                  step={5}
                  value={style.banner_dim}
                  onChange={(e) => onChangeStyle({ banner_dim: parseFloat(e.target.value) || 0 })}
                  className={css.sliderInput}
                />
              </label>
            </div>
          )}
        </div>

        {/* Profile Page Background Mode, Color, Custom File + Blur & Dim */}
        <div className="sett-row-col">
          <input
            ref={bgRef}
            type="file"
            accept="image/png,image/jpeg,image/webp,image/gif"
            style={{ display: "none" }}
            onChange={(e) => {
              const f = e.target.files?.[0];
              if (f) void handleFilePick("background", f);
              e.target.value = "";
            }}
          />
          <div className="sett-row-info">
            <div className="sett-row-title">
              {lang === "ru" ? "Фон страницы профиля" : "Profile Page Background"}
            </div>
            <div className="sett-row-desc">
              {lang === "ru"
                ? "Полностью перекрывает обои клиента зрителя — каждый видит твой профиль одинаково."
                : "Replaces the viewer's wallpaper seamlessly across the entire window."}
            </div>
          </div>
          <div className={css.bgModeRow}>
            {BG_MODES.map((m) => {
              const modeLocked = !canCustomProfile && m.id !== "banner" && m.id !== "none";
              const active = !modeLocked && style.background_mode === m.id;
              return (
                <button
                  key={m.id}
                  type="button"
                  className={`${css.chipBtn}${active ? ` ${css.chipBtnActive}` : ""}${modeLocked ? ` ${css.chipBtnLocked}` : ""}`}
                  onClick={() => {
                    if (modeLocked) {
                      onLockedClick?.(`Фон профиля «${m.ru}»`, `${m.en} profile background`);
                      return;
                    }
                    onChangeStyle({ background_mode: m.id });
                  }}
                >
                  {modeLocked && <PaywallDiamond size={11} className={css.chipLockDiamond} />}
                  <span>{lang === "ru" ? m.ru : m.en}</span>
                </button>
              );
            })}
          </div>

          {canCustomProfile && style.background_mode === "color" && (
            <div style={{ marginTop: 12 }}>
              <div className={css.swatchRow}>
                <button
                  type="button"
                  className={`${css.swatchBtn} ${css.swatchResetBtn}${!hasBgColor ? ` ${css.swatchBtnActive}` : ""}`}
                  onClick={() => onChangeStyle({ background_color: null })}
                  title={lang === "ru" ? "От цвета акцента" : "Use accent color"}
                >
                  ∅
                </button>
                {PROFILE_BG_COLOR_SWATCHES.map((sw) => {
                  const active = style.background_color?.toLowerCase() === sw.hex;
                  return (
                    <button
                      key={sw.hex}
                      type="button"
                      className={`${css.swatchBtn}${active ? ` ${css.swatchBtnActive}` : ""}`}
                      style={{ "--swatch-color": sw.hex } as CSSProperties}
                      onClick={() => onChangeStyle({ background_color: sw.hex })}
                      title={lang === "ru" ? sw.labelRu : sw.labelEn}
                    >
                      {active ? "✓" : null}
                    </button>
                  );
                })}
                <label
                  className={`${css.swatchBtn} ${css.swatchResetBtn}${
                    hasBgColor &&
                    !PROFILE_BG_COLOR_SWATCHES.some(
                      (s) => s.hex === style.background_color?.toLowerCase(),
                    )
                      ? ` ${css.swatchBtnActive}`
                      : ""
                  }`}
                  style={
                    hasBgColor
                      ? ({ "--swatch-color": style.background_color } as CSSProperties)
                      : undefined
                  }
                  title={lang === "ru" ? "Свой цвет фона HEX" : "Custom background HEX"}
                >
                  <span>#</span>
                  <input
                    type="color"
                    className={css.swatchCustomInput}
                    value={hasBgColor ? style.background_color! : "#2e1065"}
                    onChange={(e) =>
                      onChangeStyle({ background_color: e.target.value.toLowerCase() })
                    }
                  />
                </label>
              </div>
            </div>
          )}

          {canCustomProfile && style.background_mode === "custom" && (
            <div className={css.mediaRow} style={{ marginTop: 10 }}>
              <div className={`${css.mediaThumb} ${css.mediaThumbWide}`}>
                {safeBg ? <img src={safeBg} alt="" /> : <IconBackground size={16} />}
              </div>
              <div className={css.mediaLabel}>{lang === "ru" ? "Фон" : "Backdrop"}</div>
              <div className={css.mediaInputWrap}>
                {style.background_url?.startsWith("/api/v1/media/profile/") ? (
                  <div className="sett-input sett-input-readonly-tag">
                    {formatUrlLabel(style.background_url)}
                  </div>
                ) : (
                  <input
                    type="text"
                    className="sett-input"
                    value={style.background_url || ""}
                    onChange={(e) => onChangeStyle({ background_url: e.target.value || null })}
                    placeholder={lang === "ru" ? "Ссылка или файл фона" : "Background URL or file"}
                  />
                )}
                {style.background_url && (
                  <button
                    type="button"
                    className="sett-icon-btn"
                    onClick={() => onChangeStyle({ background_url: null })}
                    title={lang === "ru" ? "Удалить" : "Remove"}
                  >
                    ✕
                  </button>
                )}
                <button
                  type="button"
                  className="sett-icon-btn"
                  disabled={uploadingSlot === "background"}
                  onClick={() => bgRef.current?.click()}
                  title={lang === "ru" ? "Загрузить фон (вкл. GIF)" : "Upload backdrop"}
                >
                  {uploadingSlot === "background" ? "…" : <IconBackground size={15} />}
                </button>
              </div>
            </div>
          )}

          {canCustomProfile &&
            (style.background_mode === "custom" ||
              style.background_mode === "banner" ||
              style.background_mode === "ambient_track") && (
            <div className={css.sliderGrid}>
              <label className={css.sliderControl}>
                <span className={css.sliderHead}>
                  <span>{lang === "ru" ? "Размытие фона" : "Background blur"}</span>
                  <span>{Math.round(style.background_blur)} px</span>
                </span>
                <input
                  type="range"
                  min={0}
                  max={24}
                  step={1}
                  value={style.background_blur}
                  onChange={(e) =>
                    onChangeStyle({ background_blur: parseFloat(e.target.value) || 0 })
                  }
                  className={css.sliderInput}
                />
              </label>
              <label className={css.sliderControl}>
                <span className={css.sliderHead}>
                  <span>{lang === "ru" ? "Затемнение фона" : "Background dim"}</span>
                  <span>{Math.round(style.background_dim)}%</span>
                </span>
                <input
                  type="range"
                  min={0}
                  max={85}
                  step={5}
                  value={style.background_dim}
                  onChange={(e) =>
                    onChangeStyle({ background_dim: parseFloat(e.target.value) || 0 })
                  }
                  className={css.sliderInput}
                />
              </label>
            </div>
          )}
        </div>
      </div>

      {cropAvatarSource && (
        <ProfileAvatarCropModal
          lang={lang}
          sourceDataUrl={cropAvatarSource}
          onClose={() => setCropAvatarSource(null)}
          onConfirm={async (croppedDataUrl) => {
            try {
              const url = await uploadToServer("avatar", croppedDataUrl);
              onChangeAvatar(url);
              setCropAvatarSource(null);
              showToast(lang === "ru" ? "Аватар загружен" : "Avatar uploaded");
            } catch (err) {
              showToast(String(err), true);
            }
          }}
        />
      )}
    </>
  );
}
