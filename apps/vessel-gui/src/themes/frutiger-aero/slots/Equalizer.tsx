import { useSession } from "../../../store";
import type { ThemeSlotProps } from "../../slots";
import { Knob } from "../components/Knob";

/** Табло прибора: включён ли он и какой стоит профиль. */
export function EqualizerHead({ enabled, flat, profile }: ThemeSlotProps["equalizer.head"]) {
  const { lang } = useSession();
  const ru = lang === "ru";
  const name = flat ? (ru ? "Ровный звук" : "Flat") : profile ?? (ru ? "Своя настройка" : "Custom");
  return (
    <header className="fa-eq-head">
      <i className="fa-led" data-on={enabled ? "" : undefined} />
      <span className="fa-lcd">{enabled ? name : ru ? "Выключен" : "Off"}</span>
    </header>
  );
}

/** Две ручки и кнопка питания. Ползунки приложения ниже остаются на месте. */
export function EqualizerPanel({
  lang, enabled, onToggle, speed, speedText, onSpeed, gainDb, gainText, onGain,
}: ThemeSlotProps["equalizer.panel"]) {
  const ru = lang === "ru";
  return (
    <div className="fa-eq-panel">
      <Knob
        label={ru ? "Скорость" : "Speed"}
        value={speed}
        min={0.5}
        max={2}
        step={0.05}
        home={1}
        minText="0.5"
        maxText="2"
        valueText={speedText}
        onChange={onSpeed}
      />
      <button
        type="button"
        className="fa-power"
        role="switch"
        aria-checked={enabled}
        aria-label={ru ? "Эквалайзер" : "Equalizer"}
        title={ru ? "Включить или выключить эквалайзер" : "Turn the equalizer on or off"}
        onClick={onToggle}
      >
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <path d="M12 3v8M7 6.2a7.6 7.6 0 1 0 10 0" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" />
        </svg>
      </button>
      <Knob
        label={ru ? "Усиление" : "Gain"}
        value={gainDb}
        min={0}
        max={12}
        step={0.5}
        home={0}
        minText="0"
        maxText="12"
        valueText={gainText}
        onChange={onGain}
      />
    </div>
  );
}

/** Цветные диапазоны под графиком: доли октав 20–250, 250–4000 и 4000–20000 Гц. */
export function EqualizerScale() {
  const { lang } = useSession();
  const names = lang === "ru" ? ["Низкие", "Средние", "Высокие"] : ["Low", "Mid", "High"];
  return (
    <div className="fa-eq-scale" aria-hidden="true">
      {names.map((name) => (
        <span key={name}>{name}</span>
      ))}
    </div>
  );
}
