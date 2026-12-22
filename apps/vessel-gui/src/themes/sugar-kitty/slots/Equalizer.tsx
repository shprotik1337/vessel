import { useSession } from "../../../store";
import type { ThemeSlotProps } from "../../slots";

/** Какой профиль стоит. Неоновый бантик горит, пока эквалайзер включён. */
export function EqualizerHead({ enabled, flat, profile }: ThemeSlotProps["equalizer.head"]) {
  const { lang } = useSession();
  const ru = lang === "ru";
  const name = flat ? (ru ? "Ровный звук" : "Flat") : profile ?? (ru ? "Своя настройка" : "Custom");
  return (
    <header className="sk-eq-head" data-live={enabled || undefined}>
      <i className="sk-neon" aria-hidden="true" />
      <strong>{name}</strong>
    </header>
  );
}

interface RibbonProps {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  /** Значение по двойному щелчку. */
  home: number;
  valueText: string;
  onChange: (value: number) => void;
}

/** Ленточка с сердечком вместо ручки. */
function Ribbon({ label, value, min, max, step, home, valueText, onChange }: RibbonProps) {
  return (
    <label className="sk-ribbon">
      <span>{label}</span>
      <output>{valueText}</output>
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        aria-label={label}
        aria-valuetext={valueText}
        style={{ "--sk-done": (value - min) / (max - min) } as React.CSSProperties}
        onChange={(e) => onChange(Number(e.target.value))}
        onDoubleClick={() => onChange(home)}
      />
    </label>
  );
}

/** Две ленточки и лапка-выключатель: те же настройки, что у ползунков приложения. */
export function EqualizerPanel({
  lang, enabled, onToggle, speed, speedText, onSpeed, gainDb, gainText, onGain,
}: ThemeSlotProps["equalizer.panel"]) {
  const ru = lang === "ru";
  return (
    <div className="sk-eq-panel">
      <button
        type="button"
        className="sk-paw-switch"
        role="switch"
        aria-checked={enabled}
        aria-label={ru ? "Эквалайзер" : "Equalizer"}
        onClick={onToggle}
      />
      <Ribbon
        label={ru ? "Скорость" : "Speed"}
        value={speed}
        min={0.5}
        max={2}
        step={0.05}
        home={1}
        valueText={speedText}
        onChange={onSpeed}
      />
      <Ribbon
        label={ru ? "Усиление" : "Gain"}
        value={gainDb}
        min={0}
        max={12}
        step={0.5}
        home={0}
        valueText={gainText}
        onChange={onGain}
      />
    </div>
  );
}
