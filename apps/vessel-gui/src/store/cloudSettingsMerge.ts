import type { SyncedUserSettings } from "../api/types";

function canonicalStringify(value: unknown): string {
  if (value === null || typeof value !== "object") {
    return JSON.stringify(value) ?? "undefined";
  }
  if (Array.isArray(value)) {
    return `[${value.map((item) => canonicalStringify(item)).join(",")}]`;
  }
  const obj = value as Record<string, unknown>;
  const keys = Object.keys(obj).sort();
  const entries = keys
    .filter((k) => obj[k] !== undefined)
    .map((k) => `${JSON.stringify(k)}:${canonicalStringify(obj[k])}`);
  return `{${entries.join(",")}}`;
}

export function canonicalJsonEqual(a: unknown, b: unknown): boolean {
  return canonicalStringify(a) === canonicalStringify(b);
}

/**
 * Слияние локального снимка с более свежим удалённым снимком при optimistic-lock конфликте (409).
 * Поля, явно присутствующие в удалённом снимке и НЕ изменённые локально с прошлой синхронизации,
 * сохраняются (устраняет silent lost update при параллельном редактировании на двух устройствах).
 * При `base === null` (неизвестная база) существующие облачные поля НЕ затираются локальными дефолтами.
 */
export function mergeCloudSettingsOnConflict(
  base: SyncedUserSettings | null,
  local: SyncedUserSettings,
  remote: SyncedUserSettings | null | undefined,
): SyncedUserSettings {
  if (!remote) return local;
  const merged: SyncedUserSettings = { ...remote };
  const keys = Object.keys(local) as Array<keyof SyncedUserSettings>;
  for (const key of keys) {
    if (key === "schema_version") {
      merged.schema_version = local.schema_version;
      continue;
    }
    const localVal = local[key];
    if (localVal === undefined) continue;
    if (base === null) {
      if (merged[key] === undefined) {
        (merged as Record<string, unknown>)[key] = localVal;
      }
      continue;
    }
    const baseVal = base[key];
    if (!canonicalJsonEqual(localVal, baseVal)) {
      (merged as Record<string, unknown>)[key] = localVal;
    }
  }
  return merged;
}
