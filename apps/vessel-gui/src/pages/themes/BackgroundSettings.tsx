import type { ReactNode } from "react";
import { useApp } from "../../store";
import { useCustomization } from "../../customization";
import { IconBackground, IconDisc } from "../../components/Icons";
import * as api from "../../api/commands";
import { resolveArtworkUrl } from "../../lib/utils";

const IMAGE_EXTENSIONS = ["png", "jpg", "jpeg", "webp", "gif", "bmp"];

interface ImageRowProps {
  lang: string;
  url: string | undefined;
  placeholder: ReactNode;
  title: string;
  desc: string;
  onPick: () => void;
  onReset: () => void;
}

function ImageRow({ lang, url, placeholder, title, desc, onPick, onReset }: ImageRowProps) {
  return (
    <div className="sett-row">
      <div className="sett-wallpaper-row-left">
        <div className="sett-wallpaper-thumb">{url ? <img src={url} alt="" /> : placeholder}</div>
        <div className="sett-row-info">
          <div className="sett-row-title">{title}</div>
          <div className="sett-row-desc">{desc}</div>
        </div>
      </div>
      <div style={{ display: "flex", gap: 8, flexShrink: 0 }}>
        <button type="button" className="sett-btn-primary" onClick={onPick}>
          {lang === "ru" ? "Выбрать файл" : "Choose file"}
        </button>
        {url && (
          <button type="button" className="sett-btn-secondary" onClick={onReset}>
            {lang === "ru" ? "Сбросить" : "Reset"}
          </button>
        )}
      </div>
    </div>
  );
}

/** Обои окна и своя обложка трека. */
export function BackgroundSettings() {
  const { lang, showToast } = useApp();
  const { savedTheme, updateThemeDirectly, setCustomTrackArt, setWallpaperData } = useCustomization();
  const ru = lang === "ru";

  const pickImage = async (apply: (url: string) => void, message: string) => {
    try {
      const filePath = await api.pickFile(IMAGE_EXTENSIONS);
      if (!filePath) return;
      apply(await api.saveCustomWallpaper(filePath));
      showToast(message);
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const wallpaperUrl = resolveArtworkUrl(savedTheme.wallpaperData);
  const sliders = [
    { key: "wallpaperBlur" as const, title: ru ? "Размытие фона" : "Wallpaper blur", max: 40, unit: "px" },
    { key: "wallpaperDim" as const, title: ru ? "Затемнение фона" : "Wallpaper dim", max: 90, unit: "%" },
  ];

  return (
    <div className="sett-group-card">
      <ImageRow
        lang={lang}
        url={wallpaperUrl}
        placeholder={<IconBackground size={20} />}
        title={ru ? "Фоновое изображение" : "Background image"}
        desc={
          wallpaperUrl
            ? ru ? "Пользовательский фон активен (динамическое свечение приглушено)." : "Custom wallpaper active (dynamic glow dimmed)."
            : ru ? "Выберите изображение или GIF с компьютера. Без обоев активен динамический фон." : "Choose an image or GIF from your PC. Without wallpaper, the dynamic ambient background is active."
        }
        onPick={() => void pickImage(setWallpaperData, ru ? "Фон приложения установлен!" : "Wallpaper set!")}
        onReset={() => {
          setWallpaperData(null);
          showToast(ru ? "Фон приложения сброшен" : "Wallpaper reset");
        }}
      />

      {wallpaperUrl &&
        sliders.map(({ key, title, max, unit }) => (
          <div className="sett-row" key={key}>
            <div className="sett-row-info">
              <div className="sett-row-title">{title}</div>
            </div>
            <div className="sett-slider-control-wrap">
              <input
                type="range"
                min={0}
                max={max}
                value={savedTheme[key]}
                aria-label={title}
                onChange={(e) => updateThemeDirectly({ [key]: Number(e.target.value) })}
                className="sett-range-input"
              />
              <span className="sett-slider-value">{savedTheme[key]}{unit}</span>
            </div>
          </div>
        ))}

      <ImageRow
        lang={lang}
        url={resolveArtworkUrl(savedTheme.customTrackArt)}
        placeholder={<IconDisc size={20} />}
        title={ru ? "Кастомная обложка трека" : "Custom track artwork"}
        desc={ru ? "Подменяет обложку текущего трека в плеере. Работает в любой теме." : "Overrides the current track artwork in the player. Works in every theme."}
        onPick={() => void pickImage(setCustomTrackArt, ru ? "Обложка трека установлена!" : "Track artwork set!")}
        onReset={() => {
          setCustomTrackArt(null);
          showToast(ru ? "Обложка сброшена к оригиналу" : "Track artwork reset");
        }}
      />
    </div>
  );
}
