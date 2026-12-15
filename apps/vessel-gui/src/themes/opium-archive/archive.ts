/** Листы коллажей. Порядок определяет, какой лист кому достанется. */
export const PLATES = ["monk", "vampire", "skull", "crows", "bones", "dom", "eye", "graves"] as const;

/** Воспроизводимое число: одна и та же запись всегда получает один и тот же лист. */
export function hash(text: string): number {
  let h = 2166136261;
  for (let i = 0; i < text.length; i++) {
    h ^= text.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  // Последнее перемешивание: без него похожие строки попадают на один лист
  h ^= h >>> 15;
  h = Math.imul(h, 2246822519);
  return (h ^ (h >>> 13)) >>> 0;
}

export const plateOf = (id: string): (typeof PLATES)[number] => PLATES[hash(id) % PLATES.length];
