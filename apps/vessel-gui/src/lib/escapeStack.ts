import { useEffect, useRef } from "react";

/**
 * Стек слоёв, которые закрываются по Escape (поповер эквалайзера, очередь, полноэкранный плеер…).
 * Одно нажатие закрывает только верхний слой: слой кладётся в стек при открытии и снимается при закрытии,
 * а единственный слушатель окна в фазе перехвата вызывает только верхний обработчик.
 *
 * Модалки, диалоги `.ov`, контекстные меню и прочие поповеры со своим Escape слушают клавишу сами:
 * пока такой элемент открыт, стек клавишу не трогает, чтобы она досталась им.
 */
const FOREIGN_ESCAPE_OWNERS = [
  ".settings-modal-backdrop",
  ".ov",
  ".mini-ctx-menu",
  ".platform-switch-popover",
  ".wave-tune-backdrop",
  ".update-modal-backdrop",
  "[aria-modal='true']",
  "[role='menu']",
  "[role='listbox']",
].join(", ");

type Layer = { id: number; close: () => void };

const layers: Layer[] = [];
let nextId = 1;
let listening = false;

function onKeyDown(event: KeyboardEvent): void {
  if (event.key !== "Escape" || event.isComposing || event.defaultPrevented) return;
  const top = layers[layers.length - 1];
  if (!top) return;
  if (document.querySelector(FOREIGN_ESCAPE_OWNERS)) return;
  event.preventDefault();
  event.stopPropagation();
  top.close();
}

function ensureListener(): void {
  if (listening || typeof window === "undefined") return;
  window.addEventListener("keydown", onKeyDown, true);
  listening = true;
}

function releaseListener(): void {
  if (!listening || layers.length > 0) return;
  window.removeEventListener("keydown", onKeyDown, true);
  listening = false;
}

/** Есть ли поверх страницы открытый слой: свой (очередь, полноэкранный плеер…) или чужое окно. */
export function hasOpenLayer(): boolean {
  return layers.length > 0 || document.querySelector(FOREIGN_ESCAPE_OWNERS) !== null;
}

/**
 * Закрывает верхний слой так же, как Escape: окна со своим слушателем закрываются им же.
 * `false` — открытых слоёв нет.
 */
export function closeTopLayer(): boolean {
  if (!hasOpenLayer()) return false;
  (document.activeElement ?? document.body).dispatchEvent(
    new KeyboardEvent("keydown", { key: "Escape", code: "Escape", bubbles: true, cancelable: true }),
  );
  return true;
}

/**
 * Кладёт слой на вершину стека; возвращает функцию, снимающую его.
 * `base` кладёт в самый низ: полноэкранный плеер всегда лежит под очередью и поповерами.
 */
export function pushEscapeLayer(close: () => void, base = false): () => void {
  const layer: Layer = { id: nextId++, close };
  if (base) layers.unshift(layer);
  else layers.push(layer);
  ensureListener();
  return () => {
    const index = layers.findIndex((l) => l.id === layer.id);
    if (index >= 0) layers.splice(index, 1);
    releaseListener();
  };
}

/**
 * Пока `active`, компонент — слой стека Escape. Обработчик читается через ref,
 * поэтому смена замыкания не переставляет слой наверх.
 */
export function useEscapeLayer(active: boolean, onEscape: () => void, base = false): void {
  const handlerRef = useRef(onEscape);
  handlerRef.current = onEscape;
  useEffect(() => {
    if (!active) return;
    return pushEscapeLayer(() => handlerRef.current(), base);
  }, [active, base]);
}
