export interface WaveLifecycleState {
  requestId: number;
  building: boolean;
  loading: boolean;
  offline: boolean;
  initialized: boolean;
}

export function createWaveLifecycleState(): WaveLifecycleState {
  return {
    requestId: 0,
    building: false,
    loading: false,
    offline: false,
    initialized: false,
  };
}

export function beginWaveRequest(state: WaveLifecycleState): {
  next: WaveLifecycleState;
  reqId: number;
} {
  const reqId = state.requestId + 1;
  return {
    reqId,
    next: {
      ...state,
      requestId: reqId,
      building: true,
      loading: true,
    },
  };
}

export function isWaveRequestCurrent(
  state: Pick<WaveLifecycleState, "requestId">,
  reqId: number,
): boolean {
  return state.requestId === reqId;
}

export function finishWaveRequest(
  state: WaveLifecycleState,
  reqId: number,
  opts?: { initialized?: boolean; offline?: boolean },
): WaveLifecycleState {
  if (state.requestId !== reqId) {
    return state;
  }
  return {
    ...state,
    building: false,
    loading: false,
    initialized: opts?.initialized ?? state.initialized,
    offline: opts?.offline ?? state.offline,
  };
}

export function cancelWaveOnAccountChange(state: WaveLifecycleState): WaveLifecycleState {
  return {
    requestId: state.requestId + 1,
    building: false,
    loading: false,
    offline: false,
    initialized: false,
  };
}
