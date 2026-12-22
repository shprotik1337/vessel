import type { CSSProperties, MouseEvent } from "react";
import { usePlaybackState, useSession, useWave } from "../../../store";
import { resolveArtworkUrl, safeCssUrl } from "../../../lib/utils";
import { CodeTitle } from "../components/CodeTitle";
import { takePill, usePill } from "../pill";
import { sendRipple } from "../ripple";

/**
 * Главная: проводник держит «Мою волну» между ладонями и предлагает две таблетки.
 * Красная настраивает волну на новое, синяя — на знакомое. Выбор расходится по дождю.
 */
export function Scene() {
  const { nowPlaying } = usePlaybackState();
  const { lang } = useSession();
  const { applyWaveTuning, waveStyleClusterId, waveLanguage } = useWave();
  const pill = usePill();
  const ru = lang === "ru";
  const cover = resolveArtworkUrl(nowPlaying?.artwork_url);

  const take = (id: "red" | "blue") => (e: MouseEvent<HTMLButtonElement>) => {
    const rect = e.currentTarget.firstElementChild!.getBoundingClientRect();
    sendRipple({ x: rect.left + rect.width / 2, y: rect.top + rect.height / 2, tint: id });
    if (pill === id) return;
    takePill(id);
    void applyWaveTuning({
      styleClusterId: waveStyleClusterId,
      language: waveLanguage,
      novelty: id === "red" ? "fresh" : "familiar",
    });
  };

  const choices = [
    { id: "red" as const, name: ru ? "Красная" : "Red", effect: ru ? "волна ищет новое" : "wave finds new music" },
    { id: "blue" as const, name: ru ? "Синяя" : "Blue", effect: ru ? "волна со знакомым" : "wave plays favourites" },
  ];

  return (
    <div className="dr-scene">
      <CodeTitle text={ru ? "Моя волна" : "My Wave"} speed={0.7} />
      <div className="dr-guide" style={{ "--dr-seen": cover ? safeCssUrl(cover) : "none" } as CSSProperties}>
        <i className="dr-lens" aria-hidden="true" />
        <i className="dr-lens dr-lens-right" aria-hidden="true" />
        <div role="radiogroup" aria-label={ru ? "Выбор таблетки" : "Choose a pill"}>
          {choices.map((choice) => (
            <button
              key={choice.id}
              type="button"
              role="radio"
              aria-checked={pill === choice.id}
              className="dr-pill"
              data-pill={choice.id}
              onClick={take(choice.id)}
            >
              <i aria-hidden="true" />
              <strong>{choice.name}</strong>
              <span>{choice.effect}</span>
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}
