export type HotkeyScope = "app" | "global";

export const HOTKEY_ACTION_IDS = [
  "toggle",
  "next",
  "previous",
  "seek-forward",
  "seek-back",
  "volume-up",
  "volume-down",
  "mute",
  "favorite",
  "shuffle",
  "repeat",
  "search",
  "queue",
  "fullscreen",
] as const;

export type HotkeyActionId = (typeof HOTKEY_ACTION_IDS)[number];

export interface HotkeyAction {
  id: HotkeyActionId;
  ru: string;
  en: string;
  /** Сочетание по умолчанию внутри окна Vessel. */
  combo: string;
  /** Действие есть и среди глобальных: оно имеет смысл, когда окно не на виду. */
  global: boolean;
}

/** На сколько секунд перематывают клавиши. */
export const SEEK_STEP_S = 5;

export const HOTKEY_ACTIONS: readonly HotkeyAction[] = [
  { id: "toggle", ru: "Воспроизведение / Пауза", en: "Play / Pause", combo: "Space", global: true },
  { id: "next", ru: "Следующий трек", en: "Next track", combo: "Ctrl+ArrowRight", global: true },
  { id: "previous", ru: "Предыдущий трек", en: "Previous track", combo: "Ctrl+ArrowLeft", global: true },
  { id: "seek-forward", ru: `Перемотка вперёд (+${SEEK_STEP_S}с)`, en: `Seek forward (+${SEEK_STEP_S}s)`, combo: "ArrowRight", global: true },
  { id: "seek-back", ru: `Перемотка назад (-${SEEK_STEP_S}с)`, en: `Seek back (-${SEEK_STEP_S}s)`, combo: "ArrowLeft", global: true },
  { id: "volume-up", ru: "Громкость +", en: "Volume +", combo: "ArrowUp", global: true },
  { id: "volume-down", ru: "Громкость -", en: "Volume -", combo: "ArrowDown", global: true },
  { id: "mute", ru: "Заглушить звук", en: "Mute", combo: "KeyM", global: true },
  { id: "favorite", ru: "В любимые", en: "Like", combo: "KeyL", global: true },
  { id: "shuffle", ru: "Перемешивание", en: "Shuffle", combo: "KeyS", global: true },
  { id: "repeat", ru: "Повтор", en: "Repeat", combo: "KeyR", global: true },
  { id: "search", ru: "Поиск музыки", en: "Search music", combo: "Slash", global: false },
  { id: "queue", ru: "Очередь", en: "Queue", combo: "KeyQ", global: false },
  { id: "fullscreen", ru: "Полноэкранный режим", en: "Full screen", combo: "KeyF", global: false },
];

export function actionsFor(scope: HotkeyScope): readonly HotkeyAction[] {
  return scope === "app" ? HOTKEY_ACTIONS : HOTKEY_ACTIONS.filter((action) => action.global);
}
