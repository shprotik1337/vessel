import { useSession } from "../../../store";
import type { ThemeSlotProps } from "../../slots";
import { Dial } from "../components/Dial";

/** Какой профиль стоит и включён ли эквалайзер. */
export function EqualizerHead({ enabled, flat, profile }: ThemeSlotProps["equalizer.head"]) {
  const { lang } = useSession();
  const ru = lang === "ru";
  const name = flat ? (ru ? "Ровный звук" : "Flat") : profile ?? (ru ? "Своя настройка" : "Custom");
  return (
    <header className="oa-eq-head" data-live={enabled || undefined}>
      <strong>{name}</strong>
      <span>{enabled ? (ru ? "Включён" : "On") : ru ? "Выключен" : "Off"}</span>
    </header>
  );
}

/** Два кольца и выключатель между ними: те же настройки, что у ползунков приложения. */
export function EqualizerPanel({
  lang, enabled, onToggle, speed, speedText, onSpeed, gainDb, gainText, onGain,
}: ThemeSlotProps["equalizer.panel"]) {
  const ru = lang === "ru";
  return (
    <div className="oa-eq-panel">
      <Dial
        label={ru ? "Скорость" : "Speed"}
        value={speed}
        min={0.5}
        max={2}
        step={0.05}
        home={1}
        valueText={speedText}
        onChange={onSpeed}
      />
      <button
        type="button"
        className="oa-switch"
        role="switch"
        aria-checked={enabled}
        aria-label={ru ? "Эквалайзер" : "Equalizer"}
        onClick={onToggle}
      />
      <Dial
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
    <div className="oa-eq-scale" aria-hidden="true">
      {names.map((name) => (
        <span key={name}>{name}</span>
      ))}
    </div>
  );
}
