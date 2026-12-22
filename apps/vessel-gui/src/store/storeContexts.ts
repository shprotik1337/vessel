import { createContext, useContext } from "react";
import type {
  LibraryStore,
  NavigationStore,
  PlaybackStateStore,
  RoomStore,
  SessionStore,
  ToastStore,
  WaveStore,
} from "./storeTypes";

export interface ToastActions {
  showToast: ToastStore["showToast"];
  dismissToast: ToastStore["dismissToast"];
}

export const EMPTY_FAVORITE_KEYS: ReadonlySet<string> = new Set<string>();

export const ToastContext = createContext<ToastStore | null>(null);
export const ToastActionsContext = createContext<ToastActions | null>(null);
export const NavigationContext = createContext<NavigationStore | null>(null);
export const WaveContext = createContext<WaveStore | null>(null);
export const PlaybackStateContext = createContext<PlaybackStateStore | null>(null);
export const PlaybackActiveContext = createContext<boolean>(false);
/** Узкий контекст для строк треков: меняется только при смене активного трека или play/pause. */
export const PlayingTrackKeyContext = createContext<string | null>(null);
export const LibraryContext = createContext<LibraryStore | null>(null);
/** Узкий контекст для строк треков: меняется только при изменении набора избранных треков (не плейлистов/истории). */
export const FavoriteKeysContext = createContext<ReadonlySet<string>>(EMPTY_FAVORITE_KEYS);
export const SessionContext = createContext<SessionStore | null>(null);
export const RoomContext = createContext<RoomStore | null>(null);

export function useToast(): ToastStore {
  const ctx = useContext(ToastContext);
  if (!ctx) throw new Error("useToast must be used within AppProvider");
  return ctx;
}

export function useToastActions(): ToastActions {
  const ctx = useContext(ToastActionsContext);
  if (!ctx) throw new Error("useToastActions must be used within AppProvider");
  return ctx;
}

export function useNavigation(): NavigationStore {
  const ctx = useContext(NavigationContext);
  if (!ctx) throw new Error("useNavigation must be used within AppProvider");
  return ctx;
}

export function useWave(): WaveStore {
  const ctx = useContext(WaveContext);
  if (!ctx) throw new Error("useWave must be used within AppProvider");
  return ctx;
}

export function usePlaybackState(): PlaybackStateStore {
  const ctx = useContext(PlaybackStateContext);
  if (!ctx) throw new Error("usePlaybackState must be used within AppProvider");
  return ctx;
}

export function useHasActivePlayback(): boolean {
  return useContext(PlaybackActiveContext);
}

export function usePlayingTrackKey(): string | null {
  return useContext(PlayingTrackKeyContext);
}

export function useLibrary(): LibraryStore {
  const ctx = useContext(LibraryContext);
  if (!ctx) throw new Error("useLibrary must be used within AppProvider");
  return ctx;
}

export function useFavoriteKeys(): ReadonlySet<string> {
  return useContext(FavoriteKeysContext);
}

export function useSession(): SessionStore {
  const ctx = useContext(SessionContext);
  if (!ctx) throw new Error("useSession must be used within AppProvider");
  return ctx;
}

export function useRoom(): RoomStore {
  const ctx = useContext(RoomContext);
  if (!ctx) throw new Error("useRoom must be used within AppProvider");
  return ctx;
}
