import type { TrackRef } from "../../api/types";

export const WAVE_CACHE_STORAGE_KEY = "vessel_wave_cache_v1";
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
    return localStorage.getItem("vessel_wave_language") || "any";
  } catch {
    return "any";
  }
}

export function clearLegacyWaveStyle(): null {
  try {
    localStorage.removeItem("vessel_wave_style");
  } catch {}
  return null;
}

export function readInitialWaveNovelty(): "familiar" | "balance" | "fresh" {
  try {
    const saved = localStorage.getItem("vessel_wave_novelty");
    return saved === "familiar" || saved === "fresh" ? saved : "balance";
  } catch {
    return "balance";
  }
}

export function readInitialSmartShuffle(): boolean {
  try {
    return localStorage.getItem("vessel_smart_shuffle") === "true";
  } catch {
    return false;
  }
}

export function writeSmartShuffle(val: boolean) {
  try {
    if (val) {
      localStorage.setItem("vessel_smart_shuffle", "true");
    } else {
      localStorage.removeItem("vessel_smart_shuffle");
    }
  } catch {
    // ignore
  }
}
