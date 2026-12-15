import { flushSync } from "react-dom";

type ViewTransitionDocument = Document & {
  startViewTransition?: (update: () => void) => { ready: Promise<void> };
};

/** Меняет тему плавным перекрёстным проявлением, если окно это умеет. */
export function withThemeTransition(update: () => void): void {
  const doc = document as ViewTransitionDocument;
  const reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  if (!doc.startViewTransition || reduced) {
    update();
    return;
  }
  // Следующая смена темы обрывает показ предыдущей: сама тема при этом уже применена
  doc.startViewTransition(() => flushSync(update)).ready.catch(() => undefined);
}
