import { subscribeTauriEvent } from "../api/events";

/**
 * Управление жизненным циклом фоновых анимаций и canvas:
 * - В видимом окне все CSS-анимации и canvas работают на нативной частоте монитора (60+ FPS, без steps/дробления).
 * - При сворачивании окна или уходе в трей рендер и CSS-анимации полностью ставятся на паузу (0% GPU/CPU).
 * - Невидимые canvas (вне viewport или скрытые visibility: hidden под полноэкранным плеером) также не рендерятся.
 * - Карточки далеко за экраном мгновенно завершают разовые entrance-анимации, не выделяя лишних слоёв GPU.
 */
const PROGRESS_STEP_MS = 50;
const TRAY_STEP_MS = 1000;
const ICONIC_HEIGHT = 100;
const TRAY_GUARD_MS = 400;
const HIDDEN_POLL_MS = 350;
const VISIBILITY_CHECK_INTERVAL_MS = 500;

let asleep = false;
let inTray = false;
let trayedAt = 0;
let trayTimer = 0;
let lastTrayPaint = 0;
let pausedSheet: CSSStyleSheet | null = null;
let installed = false;
const wakeListeners = new Set<() => void>();

export const isMotionAsleep = () => asleep || inTray;

/** Такт обновления полосы прогресса воспроизведения (в трее — раз в секунду). */
export const untilSharedTick = () => {
  const step = inTray ? TRAY_STEP_MS : PROGRESS_STEP_MS;
  return step - (performance.now() % step);
};

/** Пора ли показать новую позицию трека: в свёрнутом окне нет, в трее раз в секунду. */
export function mayPaintProgress(): boolean {
  if (asleep) return false;
  if (!inTray) return true;
  const now = performance.now();
  if (now - lastTrayPaint < TRAY_STEP_MS) return false;
  lastTrayPaint = now;
  return true;
}

function syncPausedSheet() {
  if (!pausedSheet) {
    pausedSheet = new CSSStyleSheet();
    pausedSheet.replaceSync("*, *::before, *::after { animation-play-state: paused !important; }");
  }
  const others = document.adoptedStyleSheets.filter((sheet) => sheet !== pausedSheet);
  document.adoptedStyleSheets = asleep || inTray ? [...others, pausedSheet] : others;
}

function notifyWake() {
  for (const listener of [...wakeListeners]) listener();
}

function resume() {
  syncPausedSheet();
  if (asleep || inTray) return;
  notifyWake();
}

/** Зовёт обработчик, когда окно вернулось на экран после сворачивания или трея. */
export function onMotionWake(listener: () => void): () => void {
  wakeListeners.add(listener);
  return () => wakeListeners.delete(listener);
}

/** Окно убрали в трей. */
export function trayMotion() {
  if (inTray) return;
  inTray = true;
  trayedAt = performance.now();
  syncPausedSheet();
  trayTimer = window.setInterval(nudge, TRAY_STEP_MS);
}

/** Двигает разовые анимации в трее, чтобы смена трека не зависала посередине. */
function nudge() {
  if (asleep) return;
  for (const animation of document.getAnimations()) {
    if (!(animation instanceof CSSAnimation) || animation.timeline !== document.timeline) continue;
    if (animation.playState !== "paused") continue;
    if (animation.effect?.getTiming().iterations === Infinity) continue;
    animation.currentTime = Number(animation.currentTime ?? 0) + TRAY_STEP_MS;
  }
}

function leaveTray() {
  // Хвост щелчка по крестику не должен возвращать полный ход
  if (!inTray || performance.now() - trayedAt < TRAY_GUARD_MS) return;
  inTray = false;
  window.clearInterval(trayTimer);
  resume();
}

function sleepMotion() {
  if (asleep) return;
  asleep = true;
  syncPausedSheet();
}

function wakeMotion() {
  if (!asleep) return;
  asleep = false;
  resume();
}

/** Страницу под полноэкранным плеером прячет visibility, IntersectionObserver этого не замечает. */
function visibilityProbe(element: () => Element | null | undefined) {
  let shown = true;
  let checkedAt = -Infinity;
  return (now: number, force = false) => {
    if (asleep || inTray) return false;
    if (force || now - checkedAt > VISIBILITY_CHECK_INTERVAL_MS) {
      checkedAt = now;
      const el = element();
      if (!el || !el.isConnected) {
        shown = false;
      } else if (typeof el.checkVisibility === "function") {
        shown = el.checkVisibility({ visibilityProperty: true });
      } else {
        shown = true;
      }
    }
    return shown;
  };
}

const targetOf = (animation: Animation) => (animation.effect as KeyframeEffect | null)?.target;

/**
 * Карточки появляются все разом, и каждой, даже далеко за экраном, видеокарта заводит свой
 * слой. Появление, которого никто не увидит, сразу считаем законченным.
 */
let entranceCheck = false;

function skipUnseenEntrances() {
  entranceCheck = false;
  const content = document.querySelector(".content");
  if (!content) return;
  const marginX = innerWidth / 2;
  const marginY = innerHeight / 2;
  const unseen: Animation[] = [];
  for (const animation of content.getAnimations({ subtree: true })) {
    if (!(animation instanceof CSSAnimation) || animation.timeline !== document.timeline) continue;
    if (animation.playState !== "running") continue;
    const target = targetOf(animation);
    if (!target || animation.effect?.getTiming().iterations === Infinity) continue;
    const box = target.getBoundingClientRect();
    const near =
      box.right > -marginX && box.left < innerWidth + marginX && box.bottom > -marginY && box.top < innerHeight + marginY;
    if (!near) unseen.push(animation);
  }
  for (const animation of unseen) animation.finish();
}

/** Один раз при старте: подключает паузу анимаций в свёрнутом окне/трее и отсечение offscreen entrance-анимаций. */
export function installAmbientMotion() {
  if (installed) return;
  installed = true;

  document.addEventListener(
    "animationstart",
    (event) => {
      if (!(event.target instanceof Element)) return;
      if (!entranceCheck) {
        entranceCheck = true;
        requestAnimationFrame(skipUnseenEntrances);
      }
    },
    true,
  );

  for (const type of ["focus", "resize", "pointermove", "pointerdown", "keydown"] as const) {
    window.addEventListener(type, leaveTray, { capture: true, passive: true });
  }
  subscribeTauriEvent("tauri://focus", leaveTray);
  subscribeTauriEvent("tauri://resize", ({ height }) => {
    if (height < ICONIC_HEIGHT) return sleepMotion();
    wakeMotion();
    leaveTray();
  });
}

/**
 * Плавный нативный цикл отрисовки canvas (60+ FPS, без setTimeout-джиттера).
 * Автоматически останавливается (0% GPU/CPU), когда холст не виден:
 * скрыт стилями (`visibility: hidden`), за краем экрана (`IntersectionObserver`),
 * вкладка скрыта (`document.hidden`) или окно свёрнуто/в трее.
 */
export function ambientLoop(
  target: Element,
  draw: (deltaMs: number, now: number) => void,
  _isCalm?: () => boolean,
): () => void {
  let frame = 0;
  let pollTimer = 0;
  let last = 0;
  let inView = false;
  let running = false;
  let disposed = false;
  const isShown = visibilityProbe(() => target);

  const stop = () => {
    running = false;
    if (frame) {
      cancelAnimationFrame(frame);
      frame = 0;
    }
    if (pollTimer) {
      window.clearTimeout(pollTimer);
      pollTimer = 0;
    }
  };

  const scheduleHiddenPoll = () => {
    if (disposed || pollTimer) return;
    pollTimer = window.setTimeout(() => {
      pollTimer = 0;
      if (disposed || !inView || document.hidden || isMotionAsleep()) return;
      if (isShown(performance.now(), true)) {
        startRaf();
      } else {
        scheduleHiddenPoll();
      }
    }, HIDDEN_POLL_MS);
  };

  const tick = (now: number) => {
    frame = 0;
    if (disposed || !running) return;
    if (!inView || document.hidden || isMotionAsleep()) {
      stop();
      return;
    }
    if (!isShown(now)) {
      running = false;
      scheduleHiddenPoll();
      return;
    }
    const delta = Math.min(100, Math.max(0, now - last));
    last = now;
    draw(delta, now);
    if (!disposed && running) {
      frame = requestAnimationFrame(tick);
    }
  };

  const startRaf = () => {
    if (disposed || running) return;
    if (pollTimer) {
      window.clearTimeout(pollTimer);
      pollTimer = 0;
    }
    running = true;
    last = performance.now();
    frame = requestAnimationFrame(tick);
  };

  const sync = () => {
    if (disposed) return;
    const live = inView && !document.hidden && !isMotionAsleep();
    if (!live) {
      stop();
      return;
    }
    if (running || pollTimer) return;
    if (isShown(performance.now(), true)) {
      startRaf();
    } else {
      scheduleHiddenPoll();
    }
  };

  const observer = new IntersectionObserver((entries) => {
    inView = entries[entries.length - 1].isIntersecting;
    sync();
  });
  observer.observe(target);
  document.addEventListener("visibilitychange", sync);
  const offWake = onMotionWake(sync);

  return () => {
    disposed = true;
    stop();
    observer.disconnect();
    document.removeEventListener("visibilitychange", sync);
    offWake();
  };
}
