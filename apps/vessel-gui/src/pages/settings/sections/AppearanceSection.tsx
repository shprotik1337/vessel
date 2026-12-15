import { useEffect, useRef, useState } from "react";
import { useApp } from "../../../store";
import { IconDevice } from "../../../components/Icons";
import * as api from "../../../api/commands";
import { resolveFontFamily } from "../../../lib/utils";
import { useCustomization } from "../../../customization";
import { THEME_LIBRARY } from "../../../themes/registry";
import { BackgroundSettings } from "../../themes/BackgroundSettings";
import { CustomPalettes } from "../../themes/CustomPalettes";
import { GlassSettings } from "../../themes/GlassSettings";
import { useCustomSlot } from "../../themes/customSlot";

const FONTS = [
  { id: "Inter", label: "Inter" },
  { id: "Segoe UI", label: "Segoe UI" },
  { id: "Roboto", label: "Roboto" },
  { id: "Arial", label: "Arial" },
  { id: "Helvetica Neue", label: "Helvetica" },
  { id: "Calibri", label: "Calibri" },
  // Шрифты The Daily Edition: есть в каждой Windows
  { id: "Times New Roman", label: "Times" },
  { id: "Georgia", label: "Georgia" },
  { id: "Bahnschrift", label: "Bahnschrift" },
  { id: "Courier New", label: "Courier" },
];

interface AppearanceSectionProps {
  scale: number;
  onScale: (val: number) => void;
  selectedFont: string;
  onFontSelect: (font: string) => void;
}

export function AppearanceSection({
  scale,
  onScale,
  selectedFont,
  onFontSelect,
}: AppearanceSectionProps) {
  const { lang, refresh, showToast, navigateTo, closeSettings } = useApp();

  const { savedTheme } = useCustomization();
  const { applySlot } = useCustomSlot();
  const activeSkin = THEME_LIBRARY.find((theme) => theme.id === savedTheme.skin);

  const [editorOpen, setEditorOpen] = useState(false);
  const [langMenuOpen, setLangMenuOpen] = useState(false);
  const langDropdownRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!langMenuOpen) return;
    const handleOutside = (e: MouseEvent) => {
      if (langDropdownRef.current && !langDropdownRef.current.contains(e.target as Node)) {
        setLangMenuOpen(false);
      }
    };
    window.addEventListener("mousedown", handleOutside);
    return () => window.removeEventListener("mousedown", handleOutside);
  }, [langMenuOpen]);

  const handleSetLanguage = async (newLang: string) => {
    setLangMenuOpen(false);
    if (newLang === lang) return;
    try {
      await api.setLanguage(newLang);
      await refresh();
      showToast(newLang === "ru" ? "Язык переключен на русский" : "Language switched to English");
    } catch (e) {
      showToast(String(e), true);
    }
  };

  return (
    <div>
      <div className="sett-page-header">
        <h1 className="sett-page-title">
          {lang === "ru" ? "Внешний вид" : "Appearance"}
        </h1>
        <p className="sett-page-sub">
          {lang === "ru"
            ? "Язык, палитра, стекло, фон, масштаб и шрифт."
            : "Language, palette, glass, wallpaper, scale and font."}
        </p>
      </div>

      {/* Language & theme link */}
      <div className="sett-group-card">
        {/* Language row */}
        <div className="sett-row">
          <div className="sett-row-info">
            <div className="sett-row-title">{lang === "ru" ? "Язык" : "Language"}</div>
            <div className="sett-row-desc">
              {lang === "ru" ? "Выберите язык интерфейса" : "Select interface language"}
            </div>
          </div>

          <div className="sett-dropdown-wrap" ref={langDropdownRef}>
            <button
              type="button"
              className="sett-dropdown-trigger"
              onClick={() => setLangMenuOpen((v) => !v)}
            >
              <span>{lang === "ru" ? "Русский" : "English"}</span>
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                <polyline points="6 9 12 15 18 9" />
              </svg>
            </button>
            {langMenuOpen && (
              <div className="sett-dropdown-menu">
                <button
                  type="button"
                  className={`sett-dropdown-option ${lang === "ru" ? "active" : ""}`}
                  onClick={() => void handleSetLanguage("ru")}
                >
                  <span>Русский</span>
                  {lang === "ru" && <span>✓</span>}
                </button>
                <button
                  type="button"
                  className={`sett-dropdown-option ${lang === "en" ? "active" : ""}`}
                  onClick={() => void handleSetLanguage("en")}
                >
                  <span>English</span>
                  {lang === "en" && <span>✓</span>}
                </button>
              </div>
            )}
          </div>
        </div>

        <div className="sett-row">
          <div className="sett-row-info">
            <div className="sett-row-title">{lang === "ru" ? "Тема" : "Theme"}</div>
            <div className="sett-row-desc">
              {lang === "ru"
                ? "Готовые темы выбираются в разделе «Темы»."
                : "Ready-made themes are in the Themes section."}
            </div>
          </div>
          <button
            type="button"
            className="sett-btn-secondary"
            onClick={() => {
              closeSettings();
              navigateTo("themes");
            }}
          >
            {lang === "ru" ? "Открыть темы" : "Open Themes"}
          </button>
        </div>
      </div>

      <div className="sett-section-label">{lang === "ru" ? "Своё оформление" : "Your own look"}</div>
      {activeSkin && (
        <p className="sett-row-desc" style={{ margin: "0 0 10px" }}>
          {lang === "ru"
            ? `Палитра, стекло и фон работают в Dark, Light и Custom. Сейчас включена ${activeSkin.name}: настройки сохранятся и вернутся вместе с обычной темой.`
            : `Palette, glass and wallpaper apply to Dark, Light and Custom. ${activeSkin.name} is on now: your settings are kept and return with a regular theme.`}
        </p>
      )}
      <CustomPalettes editorOpen={editorOpen} onEditorOpenChange={setEditorOpen} onApplySlot={applySlot} />

      <div className="sett-section-label">
        {lang === "ru" ? "Прозрачность и стекло" : "Transparency and glass"}
      </div>
      <GlassSettings />

      <div className="sett-section-label">
        {lang === "ru" ? "Фон и обложка" : "Wallpaper and track art"}
      </div>
      <BackgroundSettings />

      {/* Scaling & Font */}
      <div className="sett-section-label">
        {lang === "ru" ? "Масштаб и шрифт" : "Scaling & Font"}
      </div>
      <div className="sett-group-card">
        <div className="sett-row-col">
          <div className="sett-row-top" style={{ marginBottom: 12 }}>
            <div className="sett-row-info">
              <div className="sett-row-title">{lang === "ru" ? "Масштаб интерфейса" : "UI Scaling"}</div>
              <div className="sett-row-desc">
                {lang === "ru" ? "Размер элементов интерфейса и текста." : "Size of interface elements and typography."}
              </div>
            </div>
            <span className="sett-slider-value">{scale}%</span>
          </div>

          <div className="sett-scale-presets">
            {[75, 90, 100, 110, 125].map((sc) => (
              <button
                key={sc}
                type="button"
                className={`sett-scale-chip ${scale === sc ? "active" : ""}`}
                onClick={() => onScale(sc)}
              >
                <IconDevice size={14} />
                <span>{sc}%</span>
              </button>
            ))}
          </div>

          <input
            type="range"
            min="75"
            max="150"
            step="1"
            value={scale}
            onChange={(e) => onScale(Number(e.target.value))}
            className="sett-range-input"
            style={{ width: "100%", marginTop: 12 }}
          />
        </div>

        <div className="sett-row-col">
          <div className="sett-row-info" style={{ marginBottom: 12 }}>
            <div className="sett-row-title">{lang === "ru" ? "Шрифт интерфейса" : "Interface Font"}</div>
          </div>
          <div className="sett-font-grid">
            {FONTS.map((f) => {
              const isSel = selectedFont === f.id;
              return (
                <button
                  key={f.id}
                  type="button"
                  className={`sett-font-chip ${isSel ? "active" : ""}`}
                  onClick={() => onFontSelect(f.id)}
                >
                  <span className="sett-font-sample" style={{ fontFamily: resolveFontFamily(f.id) }}>Aa</span>
                  <span className="sett-font-name">{f.label}</span>
                </button>
              );
            })}
          </div>
        </div>
      </div>
    </div>
  );
}
