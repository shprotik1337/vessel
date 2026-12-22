import { useSession } from "../../store";
import { useCustomization } from "../../customization";

/** Прозрачность и стекло палитр Dark, Light и Custom. */
export function GlassSettings() {
  const { lang } = useSession();
  const { savedTheme, updateThemeDirectly } = useCustomization();
  const ru = lang === "ru";

  const sliders = [
    {
      key: "windowOpacity" as const,
      title: ru ? "Непрозрачность окна" : "Window opacity",
      desc: ru ? "Плотность фона панелей и модальных окон." : "Background density of panels and modals.",
      min: 10,
      max: 100,
      fallback: 35,
      unit: "%",
    },
    {
      key: "glassForce" as const,
      title: ru ? "Сила стекла" : "Glass strength",
      desc: ru ? "Интенсивность акрилового слоя." : "Intensity of the acrylic layer.",
      min: 0,
      max: 100,
      fallback: 55,
      unit: "%",
    },
    {
      key: "backdropBlur" as const,
      title: ru ? "Размытие стекла" : "Backdrop blur",
      desc: ru ? "Радиус размытия заднего плана." : "Blur radius behind translucent panels.",
      min: 0,
      max: 40,
      fallback: 10,
      unit: "px",
    },
  ];

  return (
    <div className="sett-group-card">
      <div className="sett-row">
        <div className="sett-row-info">
          <div className="sett-row-title">{ru ? "Прозрачность интерфейса" : "Interface transparency"}</div>
          <div className="sett-row-desc">
            {ru
              ? "Эффекты матового стекла и прозрачности панелей и окон."
              : "Frosted glass and panel transparency effects."}
          </div>
        </div>
        <label className="sett-switch">
          <input
            type="checkbox"
            checked={savedTheme.glassMode}
            onChange={(e) => updateThemeDirectly({ glassMode: e.target.checked })}
          />
          <span className="sett-slider" />
        </label>
      </div>

      {sliders.map(({ key, title, desc, min, max, fallback, unit }) => {
        const value = savedTheme[key] ?? fallback;
        return (
          <div className="sett-row" key={key} style={{ paddingTop: 18, paddingBottom: 18 }}>
            <div className="sett-row-info" style={{ paddingRight: 16 }}>
              <div className="sett-row-title">{title}</div>
              <div className="sett-row-desc" style={{ marginTop: 4 }}>{desc}</div>
            </div>
            <div className="sett-slider-control-wrap" style={{ gap: 14 }}>
              <input
                type="range"
                min={min}
                max={max}
                value={value}
                aria-label={title}
                onChange={(e) => updateThemeDirectly({ [key]: Number(e.target.value) })}
                className="sett-range-input"
              />
              <span className="sett-slider-value">{value}{unit}</span>
            </div>
          </div>
        );
      })}
    </div>
  );
}
