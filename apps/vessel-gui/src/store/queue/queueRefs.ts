import type { Dispatch, SetStateAction } from "react";
import type { TrackRef } from "../../api/types";
import { createWaveLifecycleState, type WaveLifecycleState } from "../../lib/waveLifecycle";

export interface WaveRuntimeRefs {
  accountKey: string;
  mood: string;
  language: string;
  styleClusterId: string | null;
  novelty: "familiar" | "balance" | "fresh";
  waveSessionId: string | null;
  stationSessionId: string | null;
  stationSeedTrack: TrackRef | null;
  activatedAt: number;
  initialized: boolean;
  building: boolean;
  dirty: boolean;
  regenTimer: number | null;
  lifecycle: WaveLifecycleState;
}

export interface QueueRuntimeRefs {
  expandingGen: number | null;
  generation: number;
  lastExpandedIndex: number | null;
  lastExpandedTime: number;
  failedExpandIndex: number | null;
  failedExpandAttempts: number;
  backoffUntilMs: number;
  playbackContext: string | null;
  sessionPlayedKeys: Set<string>;
  sessionSkips: Set<string>;
  sessionLikes: Set<string>;
  lastTrackStartTime: number;
  lastTrackKey: string | null;
  lastEndedHandledKey: string | null;
  prevPlayerStatus: string | null;
  repeatMode: string;
  prevRepeatMode: string | null;
}

export interface WaveStateSetters {
  setWaveTracks: Dispatch<SetStateAction<TrackRef[]>>;
  setIsWaveActive: (active: boolean) => void;
  setIsWaveActiveState: Dispatch<SetStateAction<boolean>>;
  setWaveOffline: Dispatch<SetStateAction<boolean>>;
  setWaveLoading: Dispatch<SetStateAction<boolean>>;
  setWaveMoodState: Dispatch<SetStateAction<string>>;
  setWaveLanguageState: Dispatch<SetStateAction<string>>;
  setWaveStyleClusterIdState: Dispatch<SetStateAction<string | null>>;
  setWaveNoveltyState: Dispatch<SetStateAction<"familiar" | "balance" | "fresh">>;
}

export function createWaveRuntimeRefs(initial: {
  accountKey: string;
  language: string;
  styleClusterId: string | null;
  novelty: "familiar" | "balance" | "fresh";
}): WaveRuntimeRefs {
  return {
    accountKey: initial.accountKey,
    mood: "ordinary",
    language: initial.language,
    styleClusterId: initial.styleClusterId,
    novelty: initial.novelty,
    waveSessionId: null,
    stationSessionId: null,
    stationSeedTrack: null,
    activatedAt: 0,
    initialized: false,
    building: false,
    dirty: false,
    regenTimer: null,
    lifecycle: createWaveLifecycleState(),
  };
}

export function createQueueRuntimeRefs(initialRepeatMode: string): QueueRuntimeRefs {
  return {
    expandingGen: null,
    generation: 0,
    lastExpandedIndex: null,
    lastExpandedTime: 0,
    failedExpandIndex: null,
    failedExpandAttempts: 0,
    backoffUntilMs: 0,
    playbackContext: null,
    sessionPlayedKeys: new Set(),
    sessionSkips: new Set(),
    sessionLikes: new Set(),
    lastTrackStartTime: Date.now(),
    lastTrackKey: null,
    lastEndedHandledKey: null,
    prevPlayerStatus: null,
    repeatMode: initialRepeatMode,
    prevRepeatMode: null,
  };
}
