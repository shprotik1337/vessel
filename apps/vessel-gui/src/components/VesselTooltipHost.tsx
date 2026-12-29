import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";

const FIRST_DELAY_MS = 380;
const WARM_DELAY_MS = 60;
const WARM_WINDOW_MS = 320;
const VIEWPORT_PAD = 10;
const GAP = 8;
const SIDEBAR_GAP = 10;

type Placement = "top" | "bottom" | "left" | "right";

interface TooltipState {
  text: string;
  target: HTMLElement;
  placement: Placement;
}

const INTERACTIVE_SELECTOR = [
  "button",
  "a",
  "input",
  "select",
  "textarea",
  "[role='button']",
  "[role='tab']",
  "[role='menuitem']",
  "[role='switch']",
  "[data-tooltip]",
  ".nav-item",
  ".island-nav-item",
  ".ctrl-btn",
  ".p-play",
  ".pl-art",
  ".artist-hero-btn",
  ".btn-back-pill",
  ".titlebar-btn",
  ".wave-tune-btn",
  ".queue-origin-icon",
  ".cur-listen-art-wrap",
].join(",");

/** Хранит исходный `title` на время наведения/фокуса, чтобы WebView2 не рисовал браузерный тултип,
 *  а после ухода курсора восстанавливает его (без устаревающего `data-vtip`). */
const hijackedTitles = new WeakMap<HTMLElement, string>();
const addedAriaLabels = new WeakSet<HTMLElement>();

function hijackTitleOnElement(el: HTMLElement): string | null {
  const nativeTitle = el.getAttribute("title");
  if (nativeTitle !== null) {
    const trimmed = nativeTitle.trim();
    if (trimmed) {
      hijackedTitles.set(el, trimmed);
      // Сохраняем accessible name для icon-only кнопок, пока `title` временно снят
      if (
        el.matches(INTERACTIVE_SELECTOR) &&
        !el.hasAttribute("aria-label") &&
        !el.hasAttribute("aria-labelledby") &&
        !(el.textContent && el.textContent.trim().length > 0)
      ) {
        el.setAttribute("aria-label", trimmed);
        addedAriaLabels.add(el);
      }
    } else {
      hijackedTitles.delete(el);
    }
    el.removeAttribute("title");
    return trimmed || null;
  }
  const explicit = el.getAttribute("data-tooltip")?.trim();
  if (explicit) return explicit;
  return hijackedTitles.get(el) ?? null;
}

function restoreHijackedTitles(elements: Iterable<HTMLElement>) {
  for (const el of elements) {
    const saved = hijackedTitles.get(el);
    hijackedTitles.delete(el);
    if (saved && el.isConnected && !el.hasAttribute("title")) {
      el.setAttribute("title", saved);
    }
    if (addedAriaLabels.has(el)) {
      addedAriaLabels.delete(el);
      if (el.isConnected && el.getAttribute("aria-label") === saved) {
        el.removeAttribute("aria-label");
      }
    }
  }
}

function shouldShowTooltipForElement(el: HTMLElement): boolean {
  if (el.hasAttribute("data-tooltip")) return true;
  if (el.matches(INTERACTIVE_SELECTOR)) return true;
  // На обычных текстовых блоках показываем подсказку только если текст реально обрезан (`...`)
  const style = window.getComputedStyle(el);
  if (style.overflow === "hidden" || style.textOverflow === "ellipsis" || style.overflowX === "hidden") {
    if (el.scrollWidth > el.clientWidth + 1 || el.scrollHeight > el.clientHeight + 2) {
      return true;
    }
  }
  return false;
}

function getPreferredPlacement(el: HTMLElement): Placement {
  const sidebar = el.closest(".sidebar");
  if (sidebar && !sidebar.classList.contains("dock-top") && !sidebar.classList.contains("dock-bottom")) {
    const rect = el.getBoundingClientRect();
    return rect.left + rect.width / 2 < window.innerWidth / 2 ? "right" : "left";
  }
  return "top";
}

function resolveTooltipTarget(
  startNode: EventTarget | null,
  hijackedChain: Set<HTMLElement>,
): { target: HTMLElement; text: string } | null {
  if (!(startNode instanceof Element)) return null;
  let cur: Element | null = startNode;
  let winner: { target: HTMLElement; text: string } | null = null;

  // Проходим вверх по предкам: временно снимаем нативный `title` со всех уровней (иначе браузер покажет родительский),
  // а для показа берём ближайший подходящий элемент.
  while (cur && cur !== document.body && cur !== document.documentElement) {
    if (cur instanceof HTMLElement) {
      const hadNative = cur.hasAttribute("title");
      const text = hijackTitleOnElement(cur);
      if (hadNative || hijackedTitles.has(cur)) {
        hijackedChain.add(cur);
      }
      if (!winner && text && shouldShowTooltipForElement(cur)) {
        winner = { target: cur, text };
      }
    }
    cur = cur.parentElement;
  }
  return winner;
}

/**
 * Глобальный хост нативных тултипов в стиле Vessel (матовое стекло, авто-позиционирование,
 * мгновенное переключение между соседними кнопками и полное отключение браузерных `title`).
 */
export function VesselTooltipHost() {
  const [tip, setTip] = useState<TooltipState | null>(null);
  const [coords, setCoords] = useState<{ left: number; top: number; placement: Placement } | null>(null);
  const tipRef = useRef<HTMLDivElement | null>(null);
  const activeTargetRef = useRef<HTMLElement | null>(null);
  const hijackedChainRef = useRef<Set<HTMLElement>>(new Set());
  const showTimerRef = useRef<number | null>(null);
  const disconnectGuardRef = useRef<number | null>(null);
  const lastHiddenAtRef = useRef<number>(0);
  const observerRef = useRef<MutationObserver | null>(null);

  useEffect(() => {
    const clearShowTimer = () => {
      if (showTimerRef.current !== null) {
        window.clearTimeout(showTimerRef.current);
        showTimerRef.current = null;
      }
    };

    const clearDisconnectGuard = () => {
      if (disconnectGuardRef.current !== null) {
        window.clearInterval(disconnectGuardRef.current);
        disconnectGuardRef.current = null;
      }
    };

    const disconnectObserver = () => {
      observerRef.current?.disconnect();
      observerRef.current = null;
    };

    const releaseChain = (keep?: Set<HTMLElement>) => {
      const toRestore: HTMLElement[] = [];
      for (const el of hijackedChainRef.current) {
        if (!keep || !keep.has(el)) {
          toRestore.push(el);
          hijackedChainRef.current.delete(el);
        }
      }
      if (toRestore.length > 0) {
        restoreHijackedTitles(toRestore);
      }
    };

    const hideNow = (markWarm = true) => {
      clearShowTimer();
      clearDisconnectGuard();
      disconnectObserver();
      if (activeTargetRef.current && markWarm) {
        lastHiddenAtRef.current = performance.now();
      }
      activeTargetRef.current = null;
      releaseChain();
      setTip(null);
      setCoords(null);
    };

    const scheduleShow = (target: HTMLElement, text: string, immediate = false) => {
      clearShowTimer();
      clearDisconnectGuard();
      disconnectObserver();
      activeTargetRef.current = target;

      // Следим за динамическим обновлением `title` (например, «Воспроизвести» ↔ «Пауза» под курсором)
      const obs = new MutationObserver(() => {
        if (activeTargetRef.current !== target) return;
        if (!target.isConnected) {
          hideNow(false);
          return;
        }
        const fresh = hijackTitleOnElement(target);
        if (!fresh) {
          hideNow(false);
          return;
        }
        setTip((prev) => (prev && prev.target === target ? { ...prev, text: fresh } : prev));
      });
      obs.observe(target, { attributes: true, attributeFilter: ["title", "data-tooltip"] });
      observerRef.current = obs;

      // Защита от зависшего тултипа при unmount цели (виртуальные списки, смена вкладки, закрытие модалки)
      disconnectGuardRef.current = window.setInterval(() => {
        const cur = activeTargetRef.current;
        if (!cur || !cur.isConnected) {
          hideNow(false);
        }
      }, 250);

      const isWarm = immediate || performance.now() - lastHiddenAtRef.current <= WARM_WINDOW_MS;
      const delay = immediate ? 80 : isWarm ? WARM_DELAY_MS : FIRST_DELAY_MS;

      showTimerRef.current = window.setTimeout(() => {
        showTimerRef.current = null;
        if (activeTargetRef.current !== target || !target.isConnected) {
          hideNow(false);
          return;
        }
        const latest = hijackTitleOnElement(target) ?? text;
        if (!latest) {
          hideNow(false);
          return;
        }
        setTip({
          text: latest,
          target,
          placement: getPreferredPlacement(target),
        });
      }, delay);
    };

    const onPointerOver = (e: PointerEvent) => {
      if (e.pointerType === "touch") return;
      const nextChain = new Set<HTMLElement>();
      const resolved = resolveTooltipTarget(e.target, nextChain);
      releaseChain(nextChain);
      for (const el of nextChain) hijackedChainRef.current.add(el);

      if (!resolved) {
        if (activeTargetRef.current) hideNow(true);
        return;
      }
      if (resolved.target === activeTargetRef.current) {
        setTip((prev) =>
          prev && prev.target === resolved.target && prev.text !== resolved.text
            ? { ...prev, text: resolved.text }
            : prev,
        );
        return;
      }
      if (activeTargetRef.current) {
        lastHiddenAtRef.current = performance.now();
      }
      scheduleShow(resolved.target, resolved.text);
    };

    const onPointerOut = (e: PointerEvent) => {
      const active = activeTargetRef.current;
      const next = e.relatedTarget;
      if (active && next instanceof Node && active.contains(next)) return;
      if (!active && hijackedChainRef.current.size === 0) return;
      if (next instanceof Node) {
        for (const el of hijackedChainRef.current) {
          if (el.contains(next)) return;
        }
      }
      hideNow(true);
    };

    const onFocusIn = (e: FocusEvent) => {
      const target = e.target;
      if (!(target instanceof HTMLElement)) return;
      // Показываем при клавиатурном фокусе (`:focus-visible`), чтобы обычный клик мышью не открывал подсказку заново
      let isKeyboardFocus = false;
      try {
        isKeyboardFocus = target.matches(":focus-visible");
      } catch {
        isKeyboardFocus = false;
      }
      if (!isKeyboardFocus) return;
      const nextChain = new Set<HTMLElement>();
      const resolved = resolveTooltipTarget(target, nextChain);
      releaseChain(nextChain);
      for (const el of nextChain) hijackedChainRef.current.add(el);
      if (!resolved) return;
      scheduleShow(resolved.target, resolved.text, true);
    };

    const onFocusOut = (e: FocusEvent) => {
      const active = activeTargetRef.current;
      if (!active) return;
      const next = e.relatedTarget;
      if (next instanceof Node && active.contains(next)) return;
      hideNow(false);
    };

    const onDismiss = () => hideNow(false);
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") hideNow(false);
    };

    document.addEventListener("pointerover", onPointerOver, true);
    document.addEventListener("pointerout", onPointerOut, true);
    document.addEventListener("focusin", onFocusIn, true);
    document.addEventListener("focusout", onFocusOut, true);
    document.addEventListener("pointerdown", onDismiss, true);
    document.addEventListener("contextmenu", onDismiss, true);
    document.addEventListener("scroll", onDismiss, true);
    document.addEventListener("wheel", onDismiss, { capture: true, passive: true });
    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("blur", onDismiss);

    return () => {
      clearShowTimer();
      clearDisconnectGuard();
      disconnectObserver();
      releaseChain();
      document.removeEventListener("pointerover", onPointerOver, true);
      document.removeEventListener("pointerout", onPointerOut, true);
      document.removeEventListener("focusin", onFocusIn, true);
      document.removeEventListener("focusout", onFocusOut, true);
      document.removeEventListener("pointerdown", onDismiss, true);
      document.removeEventListener("contextmenu", onDismiss, true);
      document.removeEventListener("scroll", onDismiss, true);
      document.removeEventListener("wheel", onDismiss, true);
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("blur", onDismiss);
    };
  }, []);

  useLayoutEffect(() => {
    if (!tip || !tipRef.current || !tip.target.isConnected) {
      setCoords(null);
      return;
    }
    const targetRect = tip.target.getBoundingClientRect();
    const tipRect = tipRef.current.getBoundingClientRect();
    const vw = window.innerWidth;
    const vh = window.innerHeight;

    let placement = tip.placement;
    let left = 0;
    let top = 0;

    if (placement === "right") {
      left = targetRect.right + SIDEBAR_GAP;
      top = targetRect.top + (targetRect.height - tipRect.height) / 2;
      if (left + tipRect.width > vw - VIEWPORT_PAD) {
        placement = "left";
        left = targetRect.left - tipRect.width - SIDEBAR_GAP;
      }
    } else if (placement === "left") {
      left = targetRect.left - tipRect.width - SIDEBAR_GAP;
      top = targetRect.top + (targetRect.height - tipRect.height) / 2;
      if (left < VIEWPORT_PAD) {
        placement = "right";
        left = targetRect.right + SIDEBAR_GAP;
      }
    } else {
      left = targetRect.left + (targetRect.width - tipRect.width) / 2;
      top = targetRect.top - tipRect.height - GAP;
      if (top < VIEWPORT_PAD) {
        placement = "bottom";
        top = targetRect.bottom + GAP;
      }
    }

    left = Math.max(VIEWPORT_PAD, Math.min(left, vw - tipRect.width - VIEWPORT_PAD));
    top = Math.max(VIEWPORT_PAD, Math.min(top, vh - tipRect.height - VIEWPORT_PAD));
    setCoords({ left: Math.round(left), top: Math.round(top), placement });
  }, [tip]);

  if (!tip || typeof document === "undefined") return null;

  return createPortal(
    <div
      ref={tipRef}
      role="tooltip"
      className={`vessel-tooltip is-${coords?.placement ?? tip.placement}${coords ? " is-ready" : ""}`}
      style={
        coords
          ? { left: `${coords.left}px`, top: `${coords.top}px` }
          : { left: "-9999px", top: "-9999px" }
      }
    >
      {tip.text}
    </div>,
    document.body,
  );
}
