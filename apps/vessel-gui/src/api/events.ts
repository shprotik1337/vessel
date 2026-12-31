import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview, type DragDropEvent } from "@tauri-apps/api/webview";

import type {
  AccountEntitlements,
  LikesImportProgressPayload,
  ProgressPayload,
  RoomDetail,
  StateHistorySlice,
  StateLibrarySlice,
  StatePlaybackSlice,
  StatePlaylistsSlice,
  StateQueueSlice,
  StateSessionSlice,
} from "./types";
import type { CacheCompletePayload, CacheProgressPayload } from "../store/storeTypes";
import type { UpdateProgressEvent } from "../services/updater";

export interface RoomClosurePayload {
  room_id: string;
  reason: string;
}

export interface TauriEventPayloadMap {
  "state:playback": StatePlaybackSlice;
  "state:queue": StateQueueSlice;
  "state:library": StateLibrarySlice;
  "state:history": StateHistorySlice;
  "state:playlists": StatePlaylistsSlice;
  "state:session": StateSessionSlice;
  progress: ProgressPayload;
  "server-reconnected": unknown;
  "cache-progress": CacheProgressPayload;
  "cache-complete": CacheCompletePayload;
  "likes-import-progress": LikesImportProgressPayload;
  "vessel:auth-window-closed": string;
  "vessel:room-updated": RoomDetail | null;
  "vessel:room-chat": Record<string, unknown>;
  "vessel:room-closed": RoomClosurePayload;
  "vessel:room-kicked": RoomClosurePayload;
  "vessel:room-error": string;
  "vessel:community-updated": string;
  "vessel:app-update-available": string;
  "vessel:entitlements-updated": AccountEntitlements;
  "vessel:entitlements-invalidated": unknown;
  "vessel:deep-link": string;
  "vessel://update-progress": UpdateProgressEvent;
  "global-hotkey": string;
  "tauri://focus": unknown;
  "tauri://resize": { width: number; height: number };
}

export type TauriEventName = keyof TauriEventPayloadMap;

/**
 * Централизованная типизированная подписка на Tauri-события с безопасной
 * отменой при быстром размонтировании React-компонента (до резолва `listen()`).
 */
export function subscribeTauriEvent<K extends TauriEventName>(
  event: K,
  handler: (payload: TauriEventPayloadMap[K]) => void,
): () => void {
  let disposed = false;
  let unlisten: (() => void) | null = null;

  void listen<TauriEventPayloadMap[K]>(event, (ev) => {
    if (!disposed) {
      handler(ev.payload);
    }
  })
    .then((stop) => {
      if (disposed) {
        stop();
      } else {
        unlisten = stop;
      }
    })
    .catch(() => undefined);

  return () => {
    disposed = true;
    if (unlisten) {
      unlisten();
      unlisten = null;
    }
  };
}

/**
 * Подписка на drag-and-drop события текущего Webview окна с безопасной очисткой.
 */
export function subscribeWebviewDragDrop(
  handler: (payload: DragDropEvent) => void,
): () => void {
  let disposed = false;
  let unlisten: (() => void) | null = null;

  try {
    void getCurrentWebview()
      .onDragDropEvent((event) => {
        if (!disposed) {
          handler(event.payload);
        }
      })
      .then((stop) => {
        if (disposed) {
          stop();
        } else {
          unlisten = stop;
        }
      })
      .catch(() => undefined);
  } catch {
    // Вне Tauri WebView (например, в браузерном/unit-окружении) подписка не активна
  }

  return () => {
    disposed = true;
    if (unlisten) {
      unlisten();
      unlisten = null;
    }
  };
}
