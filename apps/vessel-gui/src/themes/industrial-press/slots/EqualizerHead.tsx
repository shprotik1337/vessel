import { useSession } from "../../../store";
import type { ThemeSlotProps } from "../../slots";
import { Dial, RotarySwitch } from "../components/Dial";
import { pad } from "../edition";

/** Шильдик прибора: какой профиль стоит и проходит ли звук через эквалайзер. */
export function EqualizerHead({ enabled, flat, profile, calibration }: ThemeSlotProps["equalizer.head"]) {
  const { lang } = useSession();
  const ru = lang === "ru";
  return (
    <header className="ip-lab-head">
      <div className="ip-lab-title">{ru ? "Лаборатория звука" : "Sound Laboratory"}</div>
      <div className="ip-lab-line">
        <span className="ip-lab-status" data-live={enabled || undefined}>
          {enabled ? (ru ? "В цепи" : "In circuit") : ru ? "В обход" : "Bypass"}
        </span>
        <span className="ip-lab-profile">{flat ? (ru ? "Ровная шкала" : "Flat response") : profile ?? (ru ? "Своя настройка" : "Custom frequency profile")}</span>
        {calibration > 0 && !flat && <span>{ru ? "Калибр. №" : "Cal. No."} {pad(calibration, 2)}</span>}
      </div>
    </header>
  );
}

const SPEED_MARKS = [0.5, 0.75, 1, 1.25, 1.5, 1.75, 2];
const GAIN_MARKS = [0, 2, 4, 6, 8, 10, 12];
const trimZero = (value: number) => String(value).replace(/^0\./, ".");

/** Три ручки: скорость, включение и усиление — те же настройки, что и ползунками. */
export function EqualizerPanel({
  lang, enabled, onToggle, speed, speedText, onSpeed, gainDb, gainText, onGain,
}: ThemeSlotProps["equalizer.panel"]) {
  const ru = lang === "ru";
  return (
    <div className="ip-dials">
      <Dial
        label={ru ? "Скорость" : "Speed"}
        value={speed}
        min={0.5}
        max={2}
        step={0.05}
        home={1}
        marks={SPEED_MARKS}
        markText={trimZero}
        valueText={speedText}
        onChange={onSpeed}
      />
      <RotarySwitch
        label={ru ? "Эквалайзер" : "Equalizer"}
        on={enabled}
        valueText={enabled ? (ru ? "Включён" : "On") : ru ? "Выключен" : "Off"}
        onToggle={onToggle}
      />
      <Dial
        label={ru ? "Усиление" : "Gain"}
        value={gainDb}
        min={0}
        max={12}
        step={0.5}
        home={0}
        marks={GAIN_MARKS}
        valueText={gainText}
        onChange={onGain}
      />
    </div>
  );
}

/** Ширина подписей — доли октав 20–250, 250–4000 и 4000–20000 Гц на шкале графика. */
export function EqualizerScale() {
  const { lang } = useSession();
  const ru = lang === "ru";
  return (
    <div className="ip-lab-scale" aria-hidden="true">
      <span>{ru ? "Низкие" : "Low"}</span>
      <span>{ru ? "Средние" : "Mid"}</span>
      <span>{ru ? "Высокие" : "High"}</span>
    </div>
  );
}
