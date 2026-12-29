import { subscribeTauriEvent } from "../api/events";

/**
 * Общий такт для бесконечных декоративных движений.
 *
 * Любая бесконечная анимация заставляет перерисовывать окно 60 раз в секунду, и цену
 * задаёт число кадров, а не число анимаций. Поэтому все они идут по одной сетке:
 * 20 кадров в секунду, а пока окно не в фокусе — 10. Кривые, фазы и длительность
 * остаются теми, что написаны в CSS.
 *
 * Движению, которое и за 200 мс не проходит полточки, столько кадров не нужно: в его CSS
 * стоит --motion-step с более редким шагом в миллисекундах, кратным 50.
 */
const STEP_MS = 50;
const AWAY_STEP_MS = 100;
const CALM_STEP_MS = 100;
const TRAY_STEP_MS = 1000;
/** Эти свойства браузер двигает сам, без пересчёта страницы. */
const COMPOSITED = new Set(["transform", "rotate", "scale", "translate", "opacity", "filter", "backdropFilter"]);
const KEYFRAME_META = new Set(["offset", "computedOffset", "easing", "composite"]);
/** Крутилки загрузки живут недолго и вращаются быстро, их не трогаем. */
const isSpinner = (name: string, duration: number) => duration < 1000 && /spin/i.test(name);

const isAway = () => !document.hasFocus();
const stepMs = () => (inTray ? TRAY_STEP_MS : isAway() ? AWAY_STEP_MS : STEP_MS);
/** Сколько ждать до ближайшего общего такта. */
const untilTick = (step: number) => step - (performance.now() % step);
/** То же для тех, кто двигается вместе с украшениями: их кадры совпадут и не добавят работы. */
export const untilSharedTick = () => untilTick(stepMs());

/**
 * Сон: окно свернули. Браузер об этом не узнаёт (document.hidden остаётся false) и рисует
 * дальше вхолостую. Сворачивание видно по размеру окна: Windows ужимает его до полоски 144×19,
 * а при развороте возвращает прежний размер.
 *
 * Уход в трей страница не видит вовсе, о нём сообщает шапка окна. Возврат из трея виден только
 * по фокусу, а Windows даёт его не всегда, поэтому там движение не замирает, а подвигается раз в секунду.
 */
const ICONIC_HEIGHT = 100;
const TRAY_GUARD_MS = 400;
let asleep = false;
let inTray = false;
let trayedAt = 0;
let trayTimer = 0;
let lastTrayPaint = 0;
let pausedSheet: CSSStyleSheet | null = null;
const wakeListeners = new Set<() => void>();

export const isMotionAsleep = () => asleep || inTray;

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

function resume() {
  syncPausedSheet();
  if (asleep || inTray) return;
  paceAll();
  for (const listener of [...wakeListeners]) listener();
}

/** Зовёт обработчик, когда окно вернулось на экран. */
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

/** Двигает и разовые анимации: иначе название нового трека застряло бы на середине появления. */
function nudge() {
  if (asleep) return;
  for (const animation of document.getAnimations()) {
    if (!(animation instanceof CSSAnimation) || animation.timeline !== document.timeline || driven.has(animation)) continue;
    if (animation.playState !== "paused") continue;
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
  // Проверка заставляет браузер пересчитать стили, поэтому не чаще двух раз в секунду
  return (now: number) => {
    if (asleep) return false;
    if (now - checkedAt > 500) {
      checkedAt = now;
      shown = element()?.checkVisibility({ visibilityProperty: true }) ?? false;
    }
    return shown;
  };
}

/**
 * Анимации фона, высоты и прочего считает сама страница, и ступени ей не помогают: она
 * всё равно просыпается каждый кадр. Их время двигаем сами, раз в такт. Так же идут и
 * медленные украшения с --motion-step: даже редкие ступени будят видеокарту 60 раз в секунду.
 */
interface Driven {
  isShown: (now: number) => boolean;
  step: number;
  movedAt: number;
}
const driven = new Map<Animation, Driven>();
let drivenTimer = 0;

const targetOf = (animation: Animation) => (animation.effect as KeyframeEffect | null)?.target;

function driveNext() {
  // Без requestAnimationFrame: он добавил бы к каждому такту лишний кадр
  let step = TRAY_STEP_MS;
  for (const entry of driven.values()) step = Math.min(step, entry.step);
  drivenTimer = window.setTimeout(driveFrame, asleep ? 500 : untilTick(Math.max(step, stepMs())));
}

function driveFrame() {
  const now = performance.now();
  for (const [animation, entry] of driven) {
    if (animation.playState === "idle" || !targetOf(animation)?.isConnected) driven.delete(animation);
    // Таймер приходит чуть раньше или позже такта, отсюда запас в четверть шага
    else if (now - entry.movedAt >= entry.step * 0.75) {
      const delta = Math.min(entry.step * 2, now - entry.movedAt);
      entry.movedAt = now;
      if (entry.isShown(now)) animation.currentTime = Number(animation.currentTime ?? 0) + delta;
    }
  }
  if (driven.size) driveNext();
  else drivenTimer = 0;
}

function drive(animation: Animation, step = STEP_MS) {
  animation.pause();
  driven.set(animation, { isShown: visibilityProbe(() => targetOf(animation)), step, movedAt: performance.now() });
  window.clearTimeout(drivenTimer);
  driveNext();
}

/** Шаг, который анимация попросила в своём CSS. */
function ownStep(effect: KeyframeEffect): number {
  if (!effect.target) return STEP_MS;
  const asked = parseFloat(getComputedStyle(effect.target, effect.pseudoElement).getPropertyValue("--motion-step"));
  return Math.max(1, Math.round((asked || 0) / STEP_MS)) * STEP_MS;
}

function pace(animation: Animation) {
  if (!(animation instanceof CSSAnimation) || animation.timeline !== document.timeline || driven.has(animation)) return;
  const effect = animation.effect;
  if (!(effect instanceof KeyframeEffect)) return;
  const { duration, delay = 0, iterations } = effect.getTiming();
  if (iterations !== Infinity || typeof duration !== "number" || duration <= 0) return;
  if (animation.playState !== "running" || isSpinner(animation.animationName, duration)) return;

  const composited = effect
    .getKeyframes()
    .every((frame) => Object.keys(frame).every((key) => KEYFRAME_META.has(key) || COMPOSITED.has(key)));
  const grid = ownStep(effect);
  if (!composited || grid > STEP_MS) return drive(animation, grid);

  // Длительность округляется до целого числа тактов (0,62 с → 0,6 с), иначе шаги уедут с сетки
  const whole = Math.max(1, Math.round(duration / STEP_MS)) * STEP_MS;
  const easing = `steps(${Math.max(1, Math.round(whole / stepMs()))})`;
  if (effect.getTiming().easing === easing) return;
  effect.updateTiming({ easing, duration: whole });

  // Фаза сдвигается не больше чем на полшага, зато шаги всех анимаций попадают в один кадр.
  // Через currentTime, а не startTime: иначе перестал бы слушаться animation-play-state.
  if (typeof animation.startTime === "number" && typeof animation.currentTime === "number") {
    const off = (((animation.startTime + delay) % STEP_MS) + STEP_MS) % STEP_MS;
    animation.currentTime += off > STEP_MS / 2 ? off - STEP_MS : off;
  }
}

const paceAll = () => document.getAnimations().forEach(pace);

/**
 * Карточки появляются все разом, и каждой, даже далеко за экраном, видеокарта заводит свой
 * слой. Память на них она потом держит ещё долго. Появление, которого никто не увидит,
 * сразу считаем законченным. Запас в полэкрана — для тех, кто тут же листает.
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
  // Сначала все замеры, потом все правки: иначе браузер пересчитывал бы страницу на каждой карточке
  for (const animation of unseen) animation.finish();
}

/** Один раз при старте: переводит на общий такт все нынешние и будущие анимации. */
export function installAmbientMotion() {
  document.addEventListener(
    "animationstart",
    (event) => {
      if (!(event.target instanceof Element)) return;
      if (!entranceCheck) {
        entranceCheck = true;
        requestAnimationFrame(skipUnseenEntrances);
      }
      // subtree нужен только ради ::before и ::after: их событие приходит на сам элемент
      for (const animation of event.target.getAnimations({ subtree: event.pseudoElement !== "" })) {
        if (animation instanceof CSSAnimation && animation.animationName === event.animationName) pace(animation);
      }
    },
    true,
  );
  window.addEventListener("focus", paceAll);
  window.addEventListener("blur", paceAll);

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
 * Цикл отрисовки холста на том же такте. Стоит, пока холст не виден: скрыт стилями,
 * за краем экрана или окно свёрнуто. draw получает время с прошлого кадра. isCalm говорит,
 * что картинка сейчас почти стоит и ей хватит вдвое меньше кадров.
 */
export function ambientLoop(
  target: Element,
  draw: (deltaMs: number, now: number) => void,
  isCalm: () => boolean = () => false,
): () => void {
  let timer = 0;
  let frame = 0;
  let last = 0;
  let inView = false;
  const isShown = visibilityProbe(() => target);

  const stop = () => {
    window.clearTimeout(timer);
    cancelAnimationFrame(frame);
    timer = frame = 0;
  };
  const next = () => {
    timer = window.setTimeout(() => {
      if (!isShown(performance.now())) {
        // Холст закрыт: не будим отрисовку, только изредка смотрим, не открылся ли он
        timer = window.setTimeout(next, 250);
        return;
      }
      frame = requestAnimationFrame((now) => {
        const delta = Math.min(200, Math.max(0, now - last));
        last = now;
        next();
        draw(delta, now);
      });
    }, untilTick(isCalm() ? Math.max(CALM_STEP_MS, stepMs()) : stepMs()));
  };
  const sync = () => {
    const live = inView && !document.hidden;
    if (live === Boolean(timer)) return;
    if (!live) return stop();
    last = performance.now();
    next();
  };

  const observer = new IntersectionObserver((entries) => {
    inView = entries[entries.length - 1].isIntersecting;
    sync();
  });
  observer.observe(target);
  document.addEventListener("visibilitychange", sync);

  return () => {
    stop();
    observer.disconnect();
    document.removeEventListener("visibilitychange", sync);
  };
}
