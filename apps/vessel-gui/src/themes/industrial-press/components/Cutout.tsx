import type { CSSProperties } from "react";

const PAPERS = ["news", "black", "white", "red", "dots", "plain"] as const;
const FACES = ["impact", "wide", "serif", "type", "label", "book"] as const;
const CUTS = 5;

function seedOf(text: string): number {
  let h = 17;
  for (let i = 0; i < text.length; i++) h = (Math.imul(h, 31) + text.charCodeAt(i)) >>> 0;
  return h;
}

/**
 * Надпись из вырезанных букв. Бумага, шрифт и наклон выводятся из самого текста,
 * поэтому слово каждый раз склеено одинаково, а соседние буквы не повторяются.
 * Программы чтения с экрана получают обычный текст.
 */
export function Cutout({ text }: { text: string }) {
  const seed = seedOf(text);
  let i = 0;
  return (
    <span className="ip-cutout">
      <span className="ip-cutout-text">{text}</span>
      <span className="ip-cutout-scraps" aria-hidden="true">
        {text.split(/\s+/).filter(Boolean).map((word, w) => (
          <span key={w} className="ip-cutout-word">
            {Array.from(word).map((letter) => {
              const n = i++;
              const roll = (Math.imul(seed ^ (n * 2654435761), 48271) >>> 8) % 1000;
              const style = {
                "--i": n,
                "--r": `${((roll % 13) - 6) * 0.9}deg`,
                "--y": `${((roll % 7) - 3) * 0.018}em`,
                "--s": 0.92 + (roll % 5) * 0.045,
              } as CSSProperties;
              return (
                <span
                  key={n}
                  className="ip-scrap"
                  data-paper={PAPERS[(seed + n * 5) % PAPERS.length]}
                  data-face={FACES[((seed >>> 4) + n * 7) % FACES.length]}
                  data-cut={roll % CUTS}
                  style={style}
                >
                  {n === 0 || roll % 3 ? letter.toUpperCase() : letter.toLowerCase()}
                </span>
              );
            })}
          </span>
        ))}
      </span>
    </span>
  );
}
