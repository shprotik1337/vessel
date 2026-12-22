import type { TrackRef } from "../../api/types";
import { STORAGE_KEYS } from "../../lib/storageKeys";

export const WAVE_CACHE_STORAGE_KEY = STORAGE_KEYS.WAVE_CACHE;
export const WAVE_CACHE_TTL_MS = 6 * 60 * 60 * 1000;

export function readPersistedWave(accountKey: string): { sessionId: string | null; tracks: TrackRef[] } | null {
  try {
    const raw = localStorage.getItem(WAVE_CACHE_STORAGE_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw);
    if (
      !parsed ||
      parsed.accountKey !== accountKey ||
      !Array.isArray(parsed.tracks) ||
      parsed.tracks.length === 0 ||
      typeof parsed.ts !== "number" ||
      Date.now() - parsed.ts > WAVE_CACHE_TTL_MS
    ) {
      return null;
    }
    return {
      sessionId: typeof parsed.sessionId === "string" ? parsed.sessionId : null,
      tracks: parsed.tracks,
    };
  } catch {
    return null;
  }
}

export function writePersistedWave(accountKey: string, sessionId: string | null, tracks: TrackRef[]) {
  try {
    localStorage.setItem(
      WAVE_CACHE_STORAGE_KEY,
      JSON.stringify({
        accountKey,
        sessionId,
        tracks: tracks.slice(0, 60),
        ts: Date.now(),
      }),
    );
  } catch {}
}

export function clearPersistedWave() {
  try {
    localStorage.removeItem(WAVE_CACHE_STORAGE_KEY);
  } catch {}
}

export function readInitialWaveLanguage(): string {
  try {
    return localStorage.getItem(STORAGE_KEYS.WAVE_LANGUAGE) || "any";
  } catch {
    return "any";
  }
}

export function clearLegacyWaveStyle(): null {
  try {
    localStorage.removeItem(STORAGE_KEYS.WAVE_STYLE_LEGACY);
  } catch {}
  return null;
}

export function readInitialWaveNovelty(): "familiar" | "balance" | "fresh" {
  try {
    const saved = localStorage.getItem(STORAGE_KEYS.WAVE_NOVELTY);
    return saved === "familiar" || saved === "fresh" ? saved : "balance";
  } catch {
    return "balance";
  }
}

export function readInitialSmartShuffle(): boolean {
  try {
    return localStorage.getItem(STORAGE_KEYS.SMART_SHUFFLE) === "true";
  } catch {
    return false;
  }
}

export function writeSmartShuffle(val: boolean) {
  try {
    if (val) {
      localStorage.setItem(STORAGE_KEYS.SMART_SHUFFLE, "true");
    } else {
      localStorage.removeItem(STORAGE_KEYS.SMART_SHUFFLE);
    }
  } catch {
    // ignore
  }
}
