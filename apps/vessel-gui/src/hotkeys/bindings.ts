import { actionsFor, type HotkeyActionId, type HotkeyScope } from "./actions.ts";
import { canBeGlobal, parseCombo } from "./keys.ts";

export const VOLUME_STEPS = [1, 2, 5, 10] as const;

/** Только то, что человек поменял; null — действие осталось без клавиши. */
export type HotkeyOverrides = Partial<Record<HotkeyActionId, string | null>>;

export interface HotkeySettings {
  app: HotkeyOverrides;
  global: HotkeyOverrides;
  volumeStep: number;
  /** Менять громкость, пока клавиша зажата. */
  volumeHold: boolean;
}

export const DEFAULT_HOTKEY_SETTINGS: HotkeySettings = { app: {}, global: {}, volumeStep: 5, volumeHold: true };

/** Сочетание действия. Глобальных по умолчанию нет: их назначает сам человек. */
export function comboOf(settings: HotkeySettings, scope: HotkeyScope, id: HotkeyActionId): string | null {
  const own = settings[scope][id];
  if (own !== undefined) return own;
  return scope === "app" ? actionsFor("app").find((action) => action.id === id)?.combo ?? null : null;
}

export function actionForCombo(settings: HotkeySettings, scope: HotkeyScope, combo: string): HotkeyActionId | null {
  return actionsFor(scope).find((action) => comboOf(settings, scope, action.id) === combo)?.id ?? null;
}

/** Назначает сочетание. Если им уже пользовалось другое действие, то остаётся без клавиши. */
export function bindCombo(
  settings: HotkeySettings,
  scope: HotkeyScope,
  id: HotkeyActionId,
  combo: string | null,
): { settings: HotkeySettings; takenFrom: HotkeyActionId | null } {
  const previous = combo === null ? null : actionForCombo(settings, scope, combo);
  const takenFrom = previous === id ? null : previous;
  const overrides: HotkeyOverrides = { ...settings[scope], [id]: combo };
  if (takenFrom) overrides[takenFrom] = null;
  return { settings: { ...settings, [scope]: overrides }, takenFrom };
}

function sanitizeOverrides(raw: unknown, scope: HotkeyScope): HotkeyOverrides {
  const result: HotkeyOverrides = {};
  if (!raw || typeof raw !== "object") return result;
  for (const { id } of actionsFor(scope)) {
    const value = (raw as Record<string, unknown>)[id];
    if (value === null) result[id] = null;
    else if (parseCombo(value) && (scope === "app" || canBeGlobal(value as string))) result[id] = value as string;
  }
  return result;
}

export function sanitizeHotkeySettings(raw: unknown): HotkeySettings {
  const source = (raw && typeof raw === "object" ? raw : {}) as Record<string, unknown>;
  return {
    app: sanitizeOverrides(source.app, "app"),
    global: sanitizeOverrides(source.global, "global"),
    volumeStep: VOLUME_STEPS.find((step) => step === source.volumeStep) ?? DEFAULT_HOTKEY_SETTINGS.volumeStep,
    volumeHold: typeof source.volumeHold === "boolean" ? source.volumeHold : DEFAULT_HOTKEY_SETTINGS.volumeHold,
  };
}
