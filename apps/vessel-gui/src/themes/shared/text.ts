/** Подписи, общие для скинов: числа со словами, длительность и дата. */

interface Timed {
  duration_ms: number | null;
}

/** Длительность списка в минутах или null, если её нет хотя бы у одной записи. */
export function totalMinutes(tracks: readonly Timed[]): number | null {
  if (tracks.length === 0) return null;
  let sum = 0;
  for (const track of tracks) {
    if (!track.duration_ms || track.duration_ms <= 0) return null;
    sum += track.duration_ms;
  }
  return Math.max(1, Math.round(sum / 60_000));
}

export function plural(n: number, one: string, few: string, many: string): string {
  const mod10 = n % 10;
  const mod100 = n % 100;
  if (mod10 === 1 && mod100 !== 11) return one;
  if (mod10 >= 2 && mod10 <= 4 && (mod100 < 12 || mod100 > 14)) return few;
  return many;
}

/** «191 запись» / «191 records». */
export function recordCount(n: number, ru: boolean): string {
  return ru
    ? `${n} ${plural(n, "запись", "записи", "записей")}`
    : `${n} ${n === 1 ? "record" : "records"}`;
}

/** «382 минуты» / «382 minutes». */
export function minuteCount(n: number, ru: boolean): string {
  return ru
    ? `${n} ${plural(n, "минута", "минуты", "минут")}`
    : `${n} ${n === 1 ? "minute" : "minutes"}`;
}

export function longDate(value: Date | number, ru: boolean, weekday = false): string {
  const text = new Date(value).toLocaleDateString(ru ? "ru-RU" : "en-US", {
    ...(weekday ? { weekday: "long" as const } : {}),
    day: "numeric",
    month: "long",
    year: "numeric",
  });
  const clean = text.replace(/\s*г\.$/, "");
  return clean.charAt(0).toUpperCase() + clean.slice(1);
}
