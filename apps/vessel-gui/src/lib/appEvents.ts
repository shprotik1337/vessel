import type { SyncedUserSettings } from "../api/commands";

export type AccountChangeReason = "logout" | "login";

export interface TrackExcludedEventDetail {
  key: string;
  semanticKey: string;
  artistNorm?: string;
  artistAutoSuppressed?: boolean;
}

export interface VesselEventMap {
  "vessel:settings-dirty": undefined;
  "vessel:cloud-settings-synced": SyncedUserSettings;
  "vessel:account-changed": { reason?: AccountChangeReason };
  "vessel:server-reconnected": undefined;
  "vessel:providers-changed": string | undefined;
  "vessel:wave-providers-changed": string | undefined;
  "vessel:taste-changed": undefined;
  "vessel:track-excluded": TrackExcludedEventDetail;
  "vessel:scroll-content-top": undefined;
  "vessel:eq-updated": undefined;
  "vessel:saved-presets-changed": undefined;
  "vessel:profile-updated": undefined;
  "vessel:home-recs-loaded": undefined;
}

export type VesselEventName = keyof VesselEventMap;

export function emitAppEvent<K extends VesselEventName>(
  name: K,
  ...args: undefined extends VesselEventMap[K]
    ? [detail?: VesselEventMap[K]]
    : [detail: VesselEventMap[K]]
): void {
  if (typeof window === "undefined") return;
  const detail = args[0];
  window.dispatchEvent(
    detail === undefined ? new CustomEvent(name) : new CustomEvent(name, { detail }),
  );
}

export function onAppEvent<K extends VesselEventName>(
  name: K,
  handler: (detail: VesselEventMap[K]) => void,
): () => void {
  if (typeof window === "undefined") return () => {};
  const listener = (ev: Event) => {
    handler((ev as CustomEvent<VesselEventMap[K]>).detail);
  };
  window.addEventListener(name, listener);
  return () => window.removeEventListener(name, listener);
}

let reconnectDebounceTimer: number | null = null;

/**
 * Coalesces rapid `server-reconnected` bursts (e.g. multiple sockets/healthchecks recovering
 * within 300ms) into a single coordinated event for all mounted screens.
 */
export function emitServerReconnectedCoordinated(delayMs = 300): void {
  if (typeof window === "undefined") return;
  if (reconnectDebounceTimer !== null) {
    window.clearTimeout(reconnectDebounceTimer);
  }
  reconnectDebounceTimer = window.setTimeout(() => {
    reconnectDebounceTimer = null;
    emitAppEvent("vessel:server-reconnected");
  }, delayMs);
}
