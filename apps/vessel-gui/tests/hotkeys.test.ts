import assert from "node:assert/strict";
import test from "node:test";

import { HOTKEY_ACTIONS, actionsFor } from "../src/hotkeys/actions.ts";
import {
  DEFAULT_HOTKEY_SETTINGS,
  actionForCombo,
  bindCombo,
  comboOf,
  sanitizeHotkeySettings,
} from "../src/hotkeys/bindings.ts";
import { canBeGlobal, comboFromEvent, comboLabels, parseCombo } from "../src/hotkeys/keys.ts";

const press = (code: string, mods: Partial<Record<"ctrlKey" | "altKey" | "shiftKey" | "metaKey", boolean>> = {}) => ({
  code,
  ctrlKey: false,
  altKey: false,
  shiftKey: false,
  metaKey: false,
  ...mods,
});

test("сочетание берётся по положению клавиши, раскладка не важна", () => {
  assert.equal(comboFromEvent(press("Space")), "Space");
  assert.equal(comboFromEvent(press("KeyM")), "KeyM");
  assert.equal(comboFromEvent(press("ArrowRight", { ctrlKey: true })), "Ctrl+ArrowRight");
  assert.equal(comboFromEvent(press("KeyP", { shiftKey: true, ctrlKey: true, altKey: true })), "Ctrl+Alt+Shift+KeyP");
});

test("одиночные модификаторы, Win и служебные клавиши не назначаются", () => {
  for (const code of ["ControlLeft", "ShiftRight", "AltLeft", "MetaLeft", "Escape", "Tab", "Enter", ""]) {
    assert.equal(comboFromEvent(press(code)), null, code);
  }
  assert.equal(comboFromEvent(press("KeyA", { metaKey: true })), null);
});

test("сохранённые строки проверяются строго", () => {
  assert.deepEqual(parseCombo("Ctrl+Shift+KeyP"), { ctrl: true, alt: false, shift: true, code: "KeyP" });
  for (const bad of ["", "Shift+Ctrl+KeyP", "Ctrl+Ctrl+KeyP", "Meta+KeyP", "Ctrl+Escape", "Ctrl+", "keyp", 42, null, "A".repeat(60)]) {
    assert.equal(parseCombo(bad), null, String(bad));
  }
});

test("подписи клавиш короткие и понятные", () => {
  assert.deepEqual(comboLabels("Space"), ["Space"]);
  assert.deepEqual(comboLabels("Ctrl+ArrowRight"), ["Ctrl", "Right"]);
  assert.deepEqual(comboLabels("KeyM"), ["M"]);
  assert.deepEqual(comboLabels("Slash"), ["/"]);
  assert.deepEqual(comboLabels("Alt+Digit5"), ["Alt", "5"]);
  assert.deepEqual(comboLabels("Numpad7"), ["Num 7"]);
});

test("глобально нельзя занять клавишу, которой печатают", () => {
  assert.equal(canBeGlobal("Space"), false);
  assert.equal(canBeGlobal("KeyM"), false);
  assert.equal(canBeGlobal("Shift+KeyM"), false);
  assert.equal(canBeGlobal("Ctrl+Alt+KeyP"), true);
  assert.equal(canBeGlobal("F9"), true);
  assert.equal(canBeGlobal("MediaPlayPause"), true);
});

test("по умолчанию как на скриншоте: пробел ставит на паузу, глобальных нет", () => {
  const settings = DEFAULT_HOTKEY_SETTINGS;
  assert.equal(comboOf(settings, "app", "toggle"), "Space");
  assert.equal(actionForCombo(settings, "app", "Ctrl+ArrowRight"), "next");
  assert.equal(actionForCombo(settings, "app", "ArrowLeft"), "seek-back");
  for (const action of actionsFor("global")) assert.equal(comboOf(settings, "global", action.id), null);
});

test("сочетания по умолчанию не повторяются", () => {
  const combos = HOTKEY_ACTIONS.map((action) => action.combo);
  assert.equal(new Set(combos).size, combos.length);
  for (const combo of combos) assert.ok(parseCombo(combo), combo);
});

test("занятое сочетание переходит к новому действию, у старого клавиши не остаётся", () => {
  const { settings, takenFrom } = bindCombo(DEFAULT_HOTKEY_SETTINGS, "app", "mute", "Space");
  assert.equal(takenFrom, "toggle");
  assert.equal(comboOf(settings, "app", "mute"), "Space");
  assert.equal(comboOf(settings, "app", "toggle"), null);
  assert.equal(actionForCombo(settings, "app", "Space"), "mute");
  assert.equal(actionForCombo(settings, "app", "KeyM"), null);
});

test("то же сочетание тому же действию ничего не отбирает", () => {
  const { takenFrom } = bindCombo(DEFAULT_HOTKEY_SETTINGS, "app", "toggle", "Space");
  assert.equal(takenFrom, null);
});

test("испорченные настройки приводятся к безопасным", () => {
  const clean = sanitizeHotkeySettings({
    app: { toggle: "KeyK", mute: null, next: "Bad+Key", unknown: "KeyZ" },
    global: { toggle: "Space", next: "Ctrl+Alt+ArrowRight", search: "Ctrl+KeyF" },
    volumeStep: 7,
    volumeHold: "yes",
  });
  assert.deepEqual(clean.app, { toggle: "KeyK", mute: null });
  assert.deepEqual(clean.global, { next: "Ctrl+Alt+ArrowRight" });
  assert.equal(clean.volumeStep, DEFAULT_HOTKEY_SETTINGS.volumeStep);
  assert.equal(clean.volumeHold, DEFAULT_HOTKEY_SETTINGS.volumeHold);
  assert.deepEqual(sanitizeHotkeySettings("garbage"), DEFAULT_HOTKEY_SETTINGS);
});
