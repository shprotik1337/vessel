/**
 * Оформительские номера и подписи The Daily Edition.
 *
 * Все они считаются из того, что уже есть на экране (даты, идентификатора,
 * списка треков), поэтому одинаковы при каждом показе и ничего не меняют в данных.
 */

export * from "../shared/text.ts";

const DAY_MS = 86_400_000;

/** Номер выпуска — день года, меняется раз в сутки. */
export function issueNumber(date: Date): number {
  const today = Date.UTC(date.getFullYear(), date.getMonth(), date.getDate());
  return Math.round((today - Date.UTC(date.getFullYear(), 0, 1)) / DAY_MS) + 1;
}

export function pad(value: number, width = 3): string {
  return String(Math.max(0, Math.floor(value))).padStart(width, "0");
}

const ROMAN: [number, string][] = [
  [1000, "M"], [900, "CM"], [500, "D"], [400, "CD"], [100, "C"], [90, "XC"],
  [50, "L"], [40, "XL"], [10, "X"], [9, "IX"], [5, "V"], [4, "IV"], [1, "I"],
];

export function toRoman(value: number): string {
  let rest = Math.max(0, Math.floor(value));
  let out = "";
  for (const [size, sign] of ROMAN) {
    while (rest >= size) {
      out += sign;
      rest -= size;
    }
  }
  return out;
}

/** FNV-1a: короткий хеш, чтобы у одной и той же записи номер был всегда один. */
function hash(text: string): number {
  let h = 0x811c9dc5;
  for (let i = 0; i < text.length; i++) {
    h ^= text.charCodeAt(i);
    h = Math.imul(h, 0x01000193);
  }
  return h >>> 0;
}

/** Постоянный номер издания, «014». Ноль не выпадает. */
export function editionNumber(id: string): string {
  return pad((hash(id) % 999) + 1);
}

/** Каталожный номер релиза, «VP-4107». */
export function catalogueNumber(id: string): string {
  return `VP-${pad((hash(id) % 9999) + 1, 4)}`;
}

/** Шифр поискового запроса, «K7-2F9». Одинаковые запросы дают один шифр. */
export function archiveRef(query: string): string {
  const text = query.trim().toLowerCase();
  if (!text) return "";
  const code = hash(text).toString(36).toUpperCase().padStart(7, "0");
  return `${code.slice(-5, -3)}-${code.slice(-3)}`;
}

/** Сторона пластинки: нечётные записи — A, чётные — B. */
export function recordSide(index: number): "A" | "B" {
  return index % 2 === 0 ? "A" : "B";
}
