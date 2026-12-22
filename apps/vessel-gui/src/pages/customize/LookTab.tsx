import { useState } from "react";
import { useSession } from "../../store";
import { IconDevice } from "../../components/Icons";
import { resolveFontFamily } from "../../lib/utils";
import { useCustomization } from "../../customization";
import { THEME_LIBRARY } from "../../themes/registry";
import { CustomPalettes } from "../themes/CustomPalettes";
import { GlassSettings } from "../themes/GlassSettings";
import { useCustomSlot } from "../themes/customSlot";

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

interface LookTabProps {
  scale: number;
  onScale: (val: number) => void;
  selectedFont: string;
  onFontSelect: (font: string) => void;
}

/** Палитра, стекло, масштаб и шрифт. */
export function LookTab({ scale, onScale, selectedFont, onFontSelect }: LookTabProps) {
  const { lang } = useSession();
  const { savedTheme } = useCustomization();
  const { applySlot } = useCustomSlot();
  const activeSkin = THEME_LIBRARY.find((theme) => theme.id === savedTheme.skin);
  const [editorOpen, setEditorOpen] = useState(false);

  return (
    <div>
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
