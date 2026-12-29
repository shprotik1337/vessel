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

/** Переносит нативный HTML-атрибут `title` в `data-vtip`, чтобы WebView2 не рисовал браузерный тултип. */
function hijackTitleOnElement(el: HTMLElement): string | null {
  const nativeTitle = el.getAttribute("title");
  if (nativeTitle !== null) {
    const trimmed = nativeTitle.trim();
    if (trimmed) {
      el.setAttribute("data-vtip", trimmed);
    } else {
      el.removeAttribute("data-vtip");
    }
    el.removeAttribute("title");
    return trimmed || null;
  }
  const explicit = el.getAttribute("data-tooltip")?.trim();
  if (explicit) return explicit;
  const cached = el.getAttribute("data-vtip")?.trim();
  return cached || null;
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

function resolveTooltipTarget(startNode: EventTarget | null): { target: HTMLElement; text: string } | null {
  if (!(startNode instanceof Element)) return null;
  let cur: Element | null = startNode;
  let winner: { target: HTMLElement; text: string } | null = null;

  // Проходим вверх по предкам: снимаем нативный `title` со всех уровней (иначе браузер покажет родительский),
  // а для показа берём ближайший подходящий элемент.
  while (cur && cur !== document.body && cur !== document.documentElement) {
    if (cur instanceof HTMLElement) {
      const text = hijackTitleOnElement(cur);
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
  const showTimerRef = useRef<number | null>(null);
  const lastHiddenAtRef = useRef<number>(0);
  const observerRef = useRef<MutationObserver | null>(null);

  useEffect(() => {
    const clearShowTimer = () => {
      if (showTimerRef.current !== null) {
        window.clearTimeout(showTimerRef.current);
        showTimerRef.current = null;
      }
    };

    const disconnectObserver = () => {
      observerRef.current?.disconnect();
      observerRef.current = null;
    };

    const hideNow = (markWarm = true) => {
      clearShowTimer();
      disconnectObserver();
      if (activeTargetRef.current && markWarm) {
        lastHiddenAtRef.current = performance.now();
      }
      activeTargetRef.current = null;
      setTip(null);
      setCoords(null);
    };

    const scheduleShow = (target: HTMLElement, text: string) => {
      clearShowTimer();
      disconnectObserver();
      activeTargetRef.current = target;

      // Следим за динамическим обновлением `title` (например, «Воспроизвести» ↔ «Пауза» под курсором)
      const obs = new MutationObserver(() => {
        if (activeTargetRef.current !== target) return;
        const fresh = hijackTitleOnElement(target);
        if (!fresh) {
          hideNow(false);
          return;
        }
        setTip((prev) => (prev && prev.target === target ? { ...prev, text: fresh } : prev));
      });
      obs.observe(target, { attributes: true, attributeFilter: ["title", "data-tooltip"] });
      observerRef.current = obs;

      const isWarm = performance.now() - lastHiddenAtRef.current <= WARM_WINDOW_MS;
      const delay = isWarm ? WARM_DELAY_MS : FIRST_DELAY_MS;

      showTimerRef.current = window.setTimeout(() => {
        showTimerRef.current = null;
        if (activeTargetRef.current !== target || !target.isConnected) return;
        const latest = hijackTitleOnElement(target) ?? text;
        if (!latest) return;
        setTip({
          text: latest,
          target,
          placement: getPreferredPlacement(target),
        });
      }, delay);
    };

    const onPointerOver = (e: PointerEvent) => {
      if (e.pointerType === "touch") return;
      const resolved = resolveTooltipTarget(e.target);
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
      if (!active) return;
      const next = e.relatedTarget;
      if (next instanceof Node && active.contains(next)) return;
      hideNow(true);
    };

    const onDismiss = () => hideNow(false);
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") hideNow(false);
    };

    document.addEventListener("pointerover", onPointerOver, true);
    document.addEventListener("pointerout", onPointerOut, true);
    document.addEventListener("pointerdown", onDismiss, true);
    document.addEventListener("contextmenu", onDismiss, true);
    document.addEventListener("scroll", onDismiss, true);
    document.addEventListener("wheel", onDismiss, { capture: true, passive: true });
    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("blur", onDismiss);

    return () => {
      clearShowTimer();
      disconnectObserver();
      document.removeEventListener("pointerover", onPointerOver, true);
      document.removeEventListener("pointerout", onPointerOut, true);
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
