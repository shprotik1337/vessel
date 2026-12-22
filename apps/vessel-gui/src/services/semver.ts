const STRICT_SEMVER_RE = /^(\d+)\.(\d+)\.(\d+)$/;

/**
 * C-SEMVER-01: строгий парсер версий вида `X.Y.Z` (допускает один префикс `v`/`V` и пробелы по краям).
 * Отклоняет `1.8`, `v64`, `+1.8.3`, `1.8.3-rc1` и любые нецифровые сегменты.
 */
export function parseStrictSemver(v: string): [number, number, number] | null {
  if (typeof v !== "string") return null;
  let trimmed = v.trim();
  if (trimmed.startsWith("v") || trimmed.startsWith("V")) {
    trimmed = trimmed.slice(1);
  }
  const match = STRICT_SEMVER_RE.exec(trimmed);
  if (!match) return null;
  const major = Number(match[1]);
  const minor = Number(match[2]);
  const patch = Number(match[3]);
  if (!Number.isSafeInteger(major) || !Number.isSafeInteger(minor) || !Number.isSafeInteger(patch)) {
    return null;
  }
  return [major, minor, patch];
}

export function normalizeVersion(v: string): string {
  const parsed = parseStrictSemver(v);
  if (!parsed) return "";
  return `${parsed[0]}.${parsed[1]}.${parsed[2]}`;
}

/**
 * Сравнение двух версий по C-SEMVER-01.
 * Если любая из версий невалидна, fail-closed возвращает `-1`.
 */
export function compareVersions(v1: string, v2: string): number {
  const p1 = parseStrictSemver(v1);
  const p2 = parseStrictSemver(v2);
  if (!p1 || !p2) return -1;
  for (let i = 0; i < 3; i += 1) {
    if (p1[i] > p2[i]) return 1;
    if (p1[i] < p2[i]) return -1;
  }
  return 0;
}
