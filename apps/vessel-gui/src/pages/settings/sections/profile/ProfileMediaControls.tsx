import { useRef, useState } from "react";
import type { Lang } from "../../../../i18n";
import type { ProfileStyle } from "../../../../api/types";
import { IconBackground } from "../../../../components/Icons";
import { resolveArtworkUrl } from "../../../../lib/utils";
import {
  fileToDataUrl,
  isAnimatedImageFile,
  isAnimatedWebpBytes,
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
  onChangeAvatar: (url: string) => void;
  onChangeBanner: (url: string) => void;
  onChangeStyle: (patch: Partial<ProfileStyle>) => void;
  onStartBannerCrop: () => void;
  showToast: (msg: string, isError?: boolean) => void;
}

const BG_MODES: readonly { id: ProfileBackgroundMode; ru: string; en: string }[] = [
  { id: "banner", ru: "Как баннер", en: "From banner" },
  { id: "ambient_track", ru: "Живой трек", en: "Live track" },
  { id: "custom", ru: "Свой файл", en: "Custom image" },
  { id: "none", ru: "Без фона", en: "None" },
];

export function ProfileMediaControls({
  lang,
  avatarUrl,
  bannerUrl,
  style,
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
      const dataUrl = await fileToDataUrl(file);

      // Для статичного аватара открываем бесплатный интерактивный 1:1 кроппер;
      // для анимированного GIF/WebP загружаем напрямую, чтобы сохранить анимацию!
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
        onChangeStyle({ background_mode: "custom", background_url: uploadedUrl });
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

        {/* Banner Row */}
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
        </div>

        {/* Profile Page Background Mode & Custom File */}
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
                ? "Определяет атмосферную подложку, когда кто-то открывает твой профиль."
                : "Sets the atmospheric backdrop shown behind your public profile."}
            </div>
          </div>
          <div className={css.bgModeRow}>
            {BG_MODES.map((m) => (
              <button
                key={m.id}
                type="button"
                className={`${css.chipBtn}${style.background_mode === m.id ? ` ${css.chipBtnActive}` : ""}`}
                onClick={() => onChangeStyle({ background_mode: m.id })}
              >
                {lang === "ru" ? m.ru : m.en}
              </button>
            ))}
          </div>

          {style.background_mode === "custom" && (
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
