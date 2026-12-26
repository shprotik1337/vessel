import * as api from "../../api/commands";
import type { TrackRef } from "../../api/types";
import type { ToastAction } from "../../store/storeTypes";
import { getLatestPlaybackProgress } from "../../store";

type ShowToast = (message: string, error?: boolean, durationMs?: number, action?: ToastAction) => void;

const UNDO_TOAST_MS = 6000;
/** Позицию восстанавливаем, только если трек успел отыграть больше пары секунд. */
const MIN_RESTORE_POSITION_MS = 2000;

interface ClearQueueWithUndoOptions {
  queue: TrackRef[];
  queueIndex: number | null | undefined;
  wasPlaying: boolean;
  lang: string;
  refresh: () => Promise<void>;
  showToast: ShowToast;
}

/**
 * Очищает очередь и показывает тост «Вернуть»: снимок очереди, текущего трека и позиции
 * восстанавливается через `playTracks` (+ `seek`, + пауза, если до очистки трек стоял на паузе).
 * Контекст воспроизведения (волна, плейлист) при возврате не восстанавливается.
 */
export async function clearQueueWithUndo({
  queue,
  queueIndex,
  wasPlaying,
  lang,
  refresh,
  showToast,
}: ClearQueueWithUndoOptions): Promise<void> {
  const ru = lang === "ru";
  const snapshot = queue.slice();
  const startIndex = Math.min(Math.max(queueIndex ?? 0, 0), Math.max(snapshot.length - 1, 0));
  const positionMs = getLatestPlaybackProgress().position_ms ?? 0;

  try {
    await api.clearQueue();
    await refresh();
  } catch (err) {
    showToast(String(err), true);
    return;
  }

  if (snapshot.length === 0) {
    showToast(ru ? "Очередь очищена" : "Queue cleared");
    return;
  }

  const restore = async () => {
    try {
      await api.playTracks(snapshot, startIndex, undefined, undefined, undefined, true);
      if (positionMs > MIN_RESTORE_POSITION_MS) {
        try {
          await api.seek(positionMs);
        } catch {
          /* трек ещё грузится — играем с начала */
        }
      }
      if (!wasPlaying) {
        try {
          await api.togglePlayback();
        } catch {
          /* не критично: очередь уже вернулась */
        }
      }
      await refresh();
      showToast(ru ? "Очередь восстановлена" : "Queue restored");
    } catch (err) {
      showToast(String(err), true);
    }
  };

  showToast(ru ? "Очередь очищена" : "Queue cleared", false, UNDO_TOAST_MS, {
    label: ru ? "Вернуть" : "Undo",
    onClick: () => void restore(),
  });
}
