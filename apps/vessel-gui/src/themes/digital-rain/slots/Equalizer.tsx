import { useSession } from "../../../store";
import type { ThemeSlotProps } from "../../slots";
import { Meter } from "../components/Meter";

/** Какой профиль стоит; у выключенного эквалайзера имя погашено. */
export function EqualizerHead({ enabled, flat, profile }: ThemeSlotProps["equalizer.head"]) {
  const { lang } = useSession();
  const ru = lang === "ru";
  return (
    <h3 className="dr-eq-head" data-live={enabled || undefined}>
      {flat ? (ru ? "Ровный звук" : "Flat") : profile ?? (ru ? "Своя настройка" : "Custom")}
    </h3>
  );
}

/** Выключатель и две шкалы: они заменяют тумблер и ползунки приложения. */
export function EqualizerPanel({
  lang, enabled, onToggle, speed, speedText, onSpeed, gainDb, gainText, onGain,
}: ThemeSlotProps["equalizer.panel"]) {
  const ru = lang === "ru";
  return (
    <div className="dr-eq-panel">
      <button
        type="button"
        className="dr-eq-switch"
        role="switch"
        aria-checked={enabled}
        aria-label={ru ? "Эквалайзер" : "Equalizer"}
        onClick={onToggle}
      >
        {enabled ? (ru ? "Включён" : "On") : ru ? "Выключен" : "Off"}
      </button>
      <Meter
        label={ru ? "Скорость" : "Speed"}
        value={speed}
        min={0.5}
        max={2}
        step={0.05}
        home={1}
        valueText={speedText}
        onChange={onSpeed}
      />
      <Meter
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

/** Диапазоны над графиком: доли октав 20–250, 250–4000 и 4000–20000 Гц. */
export function EqualizerScale() {
  const { lang } = useSession();
  const names = lang === "ru" ? ["Низкие", "Средние", "Высокие"] : ["Low", "Mid", "High"];
  return (
    <div className="dr-eq-scale" aria-hidden="true">
      {names.map((name) => (
        <span key={name}>{name}</span>
      ))}
    </div>
  );
}
