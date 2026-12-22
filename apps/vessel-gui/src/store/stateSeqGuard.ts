export type StateSliceKey =
  | "playback"
  | "queue"
  | "library"
  | "history"
  | "playlists"
  | "session";

export interface StateSeqTracker {
  hydrated: boolean;
  missedDeltaBeforeHydration: boolean;
  playback: number;
  queue: number;
  library: number;
  history: number;
  playlists: number;
  session: number;
}

export interface FullSnapshotDecision {
  appliedAny: boolean;
  applyPlayback: boolean;
  applyQueue: boolean;
  applyLibrary: boolean;
  applyHistory: boolean;
  applyPlaylists: boolean;
  applySession: boolean;
  needsFollowUpRefresh: boolean;
}

export function createStateSeqTracker(initialSeq = 0): StateSeqTracker {
  return {
    hydrated: false,
    missedDeltaBeforeHydration: false,
    playback: initialSeq,
    queue: initialSeq,
    library: initialSeq,
    history: initialSeq,
    playlists: initialSeq,
    session: initialSeq,
  };
}

/**
 * Применяет полный снимок состояния `get_state()` по-слайсово:
 * - При первой гидратации (`!tracker.hydrated`) ВСЕГДА инициализирует все слайсы (никогда не
 *   оставляет UI в `null`), даже если до ответа `get_state` успели пролететь `state:*` события;
 *   если они пролетали, выставляет `needsFollowUpRefresh = true` для дозагрузки свежего среза.
 * - После гидратации обновляет только те слайсы, для которых `fullSeq >= tracker[slice]`,
 *   не затирая более новые delta-события.
 */
export function evaluateFullSnapshotSeq(
  tracker: StateSeqTracker,
  fullSeq: number,
): FullSnapshotDecision {
  if (!tracker.hydrated) {
    tracker.hydrated = true;
    const needsFollowUpRefresh = tracker.missedDeltaBeforeHydration;
    tracker.missedDeltaBeforeHydration = false;
    tracker.playback = fullSeq;
    tracker.queue = fullSeq;
    tracker.library = fullSeq;
    tracker.history = fullSeq;
    tracker.playlists = fullSeq;
    tracker.session = fullSeq;
    return {
      appliedAny: true,
      applyPlayback: true,
      applyQueue: true,
      applyLibrary: true,
      applyHistory: true,
      applyPlaylists: true,
      applySession: true,
      needsFollowUpRefresh,
    };
  }

  // playback и queue применяются атомарно вместе, чтобы now_playing и queue/queue_index не рассинхронизировались.
  const applyPlaybackAndQueue = fullSeq >= tracker.playback && fullSeq >= tracker.queue;
  const applyPlayback = applyPlaybackAndQueue;
  const applyQueue = applyPlaybackAndQueue;
  const applyLibrary = fullSeq >= tracker.library;
  const applyHistory = fullSeq >= tracker.history;
  const applyPlaylists = fullSeq >= tracker.playlists;
  const applySession = fullSeq >= tracker.session;

  if (applyPlayback) tracker.playback = fullSeq;
  if (applyQueue) tracker.queue = fullSeq;
  if (applyLibrary) tracker.library = fullSeq;
  if (applyHistory) tracker.history = fullSeq;
  if (applyPlaylists) tracker.playlists = fullSeq;
  if (applySession) tracker.session = fullSeq;

  return {
    appliedAny:
      applyPlayback ||
      applyQueue ||
      applyLibrary ||
      applyHistory ||
      applyPlaylists ||
      applySession,
    applyPlayback,
    applyQueue,
    applyLibrary,
    applyHistory,
    applyPlaylists,
    applySession,
    needsFollowUpRefresh: false,
  };
}

/** Обратная совместимость для unit-тестов: true, если снимок принят целиком. */
export function applyFullSnapshotSeq(tracker: StateSeqTracker, fullSeq: number): boolean {
  const maxSeen = Math.max(
    tracker.playback,
    tracker.queue,
    tracker.library,
    tracker.history,
    tracker.playlists,
    tracker.session,
  );
  if (tracker.hydrated && fullSeq < maxSeen) {
    return false;
  }
  return evaluateFullSnapshotSeq(tracker, fullSeq).appliedAny;
}

/**
 * Проверяет, следует ли применить пришедший delta-слайс.
 * До завершения первой гидратации `get_state()` дельты НЕ мутируют `tracker[slice]`
 * (чтобы не заблокировать начальный снимок) и лишь помечают `missedDeltaBeforeHydration`.
 */
export function acceptSliceSeq(
  tracker: StateSeqTracker,
  slice: StateSliceKey,
  seq: number,
): boolean {
  if (!tracker.hydrated) {
    tracker.missedDeltaBeforeHydration = true;
    return false;
  }
  if (seq <= tracker[slice]) {
    return false;
  }
  tracker[slice] = seq;
  return true;
}
