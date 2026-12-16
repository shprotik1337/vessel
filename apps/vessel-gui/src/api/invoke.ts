import { invoke } from "@tauri-apps/api/core";

/**
 * Единая типизированная обёртка над Tauri IPC (`invoke`).
 * - Нормализует формат ошибок в читаемое сообщение.
 * - В dev-сборке логирует имя команды без аргументов (чтобы не светить токены/cookies).
 */
export async function invokeCommand<T = void>(
  command: string,
  args?: Record<string, unknown>,
): Promise<T> {
  try {
    return await (args === undefined ? invoke<T>(command) : invoke<T>(command, args));
  } catch (err) {
    if (import.meta.env.DEV) {
      const msg = err instanceof Error ? err.message : String(err);
      console.warn(`[ipc:${command}] failed:`, msg);
    }
    throw err;
  }
}
