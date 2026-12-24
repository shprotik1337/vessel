import { useSyncExternalStore } from "react";
import type { HotkeyActionId, HotkeyScope } from "./actions";
import { DEFAULT_HOTKEY_SETTINGS, bindCombo, sanitizeHotkeySettings, type HotkeySettings } from "./bindings";
import { STORAGE_KEYS } from "../lib/storageKeys";

const STORAGE_KEY = STORAGE_KEYS.HOTKEYS;

interface HotkeyState {
  settings: HotkeySettings;
  /** Человек сейчас выбирает клавишу: сами клавиши в это время молчат. */
  recording: boolean;
  /** Глобальные сочетания, которые система не отдала (заняты другой программой или Wayland). */
  busy: readonly HotkeyActionId[];
}

function load(): HotkeySettings {
  try {
    return sanitizeHotkeySettings(JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "null"));
  } catch {
    return DEFAULT_HOTKEY_SETTINGS;
  }
}

let state: HotkeyState = { settings: load(), recording: false, busy: [] };
const listeners = new Set<() => void>();

function update(patch: Partial<HotkeyState>): void {
  state = { ...state, ...patch };
  listeners.forEach((listener) => listener());
}

function saveSettings(settings: HotkeySettings): void {
  update({ settings });
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(settings));
  } catch {
    // без хранилища клавиши действуют до закрытия окна
  }
}

export function getHotkeyState(): HotkeyState {
  return state;
}

export function useHotkeyState(): HotkeyState {
  return useSyncExternalStore((listener) => {
    listeners.add(listener);
    return () => listeners.delete(listener);
  }, getHotkeyState);
}

/** Возвращает действие, у которого забрали это сочетание. */
export function setHotkey(scope: HotkeyScope, id: HotkeyActionId, combo: string | null): HotkeyActionId | null {
  const { settings, takenFrom } = bindCombo(state.settings, scope, id, combo);
  saveSettings(settings);
  return takenFrom;
}

export function setVolumeKeys(patch: Partial<Pick<HotkeySettings, "volumeStep" | "volumeHold">>): void {
  saveSettings({ ...state.settings, ...patch });
}

export function resetHotkeys(scope?: HotkeyScope): void {
  saveSettings(scope ? { ...state.settings, [scope]: {} } : DEFAULT_HOTKEY_SETTINGS);
}

export function setHotkeyRecording(recording: boolean): void {
  update({ recording });
}

export function setBusyHotkeys(busy: readonly HotkeyActionId[]): void {
  update({ busy });
}
