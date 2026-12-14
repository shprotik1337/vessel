import * as api from "../../api/commands";
import type { EqBand } from "./equalizerResponse";

interface PendingEqualizer {
  enabled: boolean;
  bands: EqBand[];
  onSampleRate?: (sampleRate: number) => void;
}

const queue: { pending: PendingEqualizer | null; sending: boolean } = {
  pending: null,
  sending: false,
};

/**
 * Отправляет эквалайзер в DSP строго по одному вызову. Параллельные async-команды Tauri могут
 * завершиться не по порядку, и тогда в звуке остались бы устаревшие параметры. Промежуточные
 * состояния перетаскивания схлопываются, последнее доходит всегда.
 */
export function syncEqualizer(
  enabled: boolean,
  bands: EqBand[],
  onSampleRate?: (sampleRate: number) => void,
): void {
  queue.pending = { enabled, bands, onSampleRate };
  if (!queue.sending) void flush();
}

async function flush(): Promise<void> {
  queue.sending = true;
  while (queue.pending) {
    const next = queue.pending;
    queue.pending = null;
    try {
      const sampleRate = await api.setEqualizer(next.enabled, next.bands);
      if (sampleRate) next.onSampleRate?.(sampleRate);
    } catch {
      // Аудиовыход недоступен: настройки сохранены и уйдут при следующей синхронизации.
    }
  }
  queue.sending = false;
}
