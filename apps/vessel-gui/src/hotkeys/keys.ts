/**
 * Сочетания клавиш хранятся строкой вида "Ctrl+Shift+KeyP". Клавиша берётся по
 * положению на клавиатуре (event.code), поэтому раскладка на них не влияет.
 */

const MODIFIERS = ["Ctrl", "Alt", "Shift"] as const;

const MODIFIER_CODES = new Set([
  "ControlLeft", "ControlRight", "AltLeft", "AltRight", "ShiftLeft", "ShiftRight",
  "MetaLeft", "MetaRight", "CapsLock", "NumLock", "ScrollLock", "ContextMenu", "Fn",
]);

/** Этими клавишами ходят по окну и закрывают его: занимать их нельзя. */
const RESERVED_CODES = new Set(["Escape", "Tab", "Enter", "NumpadEnter"]);

const KEY_LABELS: Record<string, string> = {
  ArrowLeft: "Left",
  ArrowRight: "Right",
  ArrowUp: "Up",
  ArrowDown: "Down",
  Slash: "/",
  Backslash: "\\",
  IntlBackslash: "\\",
  Period: ".",
  Comma: ",",
  Semicolon: ";",
  Quote: "'",
  BracketLeft: "[",
  BracketRight: "]",
  Minus: "-",
  Equal: "=",
  Backquote: "`",
  PageUp: "PgUp",
  PageDown: "PgDn",
  Delete: "Del",
  Insert: "Ins",
  NumpadAdd: "Num +",
  NumpadSubtract: "Num -",
  NumpadMultiply: "Num *",
  NumpadDivide: "Num /",
  NumpadDecimal: "Num .",
  MediaPlayPause: "Media Play",
  MediaTrackNext: "Media Next",
  MediaTrackPrevious: "Media Prev",
  MediaStop: "Media Stop",
};

export interface KeyPress {
  code: string;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
}

export interface ParsedCombo {
  ctrl: boolean;
  alt: boolean;
  shift: boolean;
  code: string;
}

/** Нажатое сочетание или null, если это одиночный модификатор или служебная клавиша. */
export function comboFromEvent(event: KeyPress): string | null {
  const { code } = event;
  if (!code || event.metaKey || MODIFIER_CODES.has(code) || RESERVED_CODES.has(code)) return null;
  return [event.ctrlKey && "Ctrl", event.altKey && "Alt", event.shiftKey && "Shift", code].filter(Boolean).join("+");
}

/** Разбирает сохранённую строку; всё незнакомое отбрасывает. */
export function parseCombo(value: unknown): ParsedCombo | null {
  if (typeof value !== "string" || value.length > 48) return null;
  const parts = value.split("+");
  const code = parts.pop() ?? "";
  if (!/^[A-Z][A-Za-z0-9]{1,23}$/.test(code) || MODIFIER_CODES.has(code) || RESERVED_CODES.has(code)) return null;
  const order = parts.map((part) => MODIFIERS.indexOf(part as (typeof MODIFIERS)[number]));
  if (order.some((at, i) => at < 0 || (i > 0 && at <= order[i - 1]))) return null;
  return { ctrl: parts.includes("Ctrl"), alt: parts.includes("Alt"), shift: parts.includes("Shift"), code };
}

/** Подписи клавиш для показа: ["Ctrl", "Right"]. */
export function comboLabels(combo: string): string[] {
  const parsed = parseCombo(combo);
  if (!parsed) return [];
  const { code } = parsed;
  const key =
    KEY_LABELS[code] ?? code.replace(/^Key(?=[A-Z]$)/, "").replace(/^Digit(?=\d$)/, "").replace(/^Numpad(?=\d$)/, "Num ");
  return [parsed.ctrl && "Ctrl", parsed.alt && "Alt", parsed.shift && "Shift", key].filter((part): part is string => Boolean(part));
}

/**
 * Глобальное сочетание забирает клавишу у всех программ. Обычную букву или пробел
 * без Ctrl или Alt занимать нельзя: ими перестанет печатать вся система.
 */
export function canBeGlobal(combo: string): boolean {
  const parsed = parseCombo(combo);
  if (!parsed) return false;
  return parsed.ctrl || parsed.alt || /^(F\d{1,2}|Media[A-Z]\w+)$/.test(parsed.code);
}
