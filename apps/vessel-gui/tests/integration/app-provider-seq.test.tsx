import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { FullState, TrackRef } from "../../src/api/types";

type EventHandler = (event: { payload: unknown }) => void;

const listeners = new Map<string, Set<EventHandler>>();
const invokeHandlers = new Map<string, (...args: unknown[]) => unknown>();
const invokeCalls: Array<{ cmd: string; args: unknown }> = [];

function emitTauriEvent(name: string, payload: unknown) {
  const set = listeners.get(name);
  if (!set) return;
  for (const fn of set) {
    fn({ payload });
  }
}

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async (cmd: string, args?: unknown) => {
    invokeCalls.push({ cmd, args });
    const handler = invokeHandlers.get(cmd);
    if (handler) return handler(args);
    return null;
  }),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, handler: EventHandler) => {
    let set = listeners.get(name);
    if (!set) {
      set = new Set();
      listeners.set(name, set);
    }
    set.add(handler);
    return () => {
      set?.delete(handler);
    };
  }),
}));

import {
  AppProvider,
  useLibrary,
  usePlaybackState,
  useSession,
} from "../../src/store/AppProvider";
import { useListenAccumulator } from "../../src/store/useListenAccumulator";

function makeTrack(id: string, title = `Track ${id}`): TrackRef {
  return {
    provider: "deezer",
    id,
    title,
    artists: ["Artist"],
    artist_ids: [],
    duration_ms: 180_000,
    artwork_url: null,
    web_url: `https://www.deezer.com/track/${id}`,
    capability: { kind: "full" },
    genres: [],
    explicit: false,
    drm: false,
    origin: "original",
  };
}

function makeFullState(seq: number, overrides: Partial<FullState> = {}): FullState {
  return {
    seq,
    player: {
      status: "stopped",
      position_ms: 0,
      buffered_ms: 0,
      duration_ms: 0,
      volume_percent: 80,
      shuffle: false,
      repeat: "off",
    },
    now_playing: null,
    queue: [],
    queue_index: null,
    library: [],
    playlists: [],
    history: [],
    providers: [],
    soundcloud_enabled: true,
    yandex_enabled: true,
    deezer_enabled: true,
    spotify_enabled: true,
    youtube_music_enabled: true,
    vk_music_enabled: true,
    volume_percent: 80,
    status_message: "",
    language: "ru",
    discord_rpc: false,
    user_profile: null,
    needs_user_selection: false,
    account_state: { kind: "authenticated", user_id: "u1", username: "tester" },
    server_offline: false,
    wave_source: "favorites",
    image_proxy: { server_url: "", routed_providers: [] },
    ...overrides,
  };
}

function StoreProbe() {
  const pb = usePlaybackState();
  const lib = useLibrary();
  const sess = useSession();
  return (
    <div>
      <span data-testid="pb-loaded">{String(pb.playbackLoaded)}</span>
      <span data-testid="lib-loaded">{String(lib.libraryLoaded)}</span>
      <span data-testid="sess-loaded">{String(sess.sessionLoaded)}</span>
      <span data-testid="now-title">{pb.nowPlaying?.title ?? "none"}</span>
      <span data-testid="lib-count">{lib.library.length}</span>
      <span data-testid="hist-count">{lib.history.length}</span>
    </div>
  );
}

describe("AppProvider + stateSeqGuard + useListenAccumulator integration", () => {
  beforeEach(() => {
    listeners.clear();
    invokeHandlers.clear();
    invokeCalls.length = 0;

    invokeHandlers.set("set_crossfade", () => null);
    invokeHandlers.set("set_audio_agc", () => null);
    invokeHandlers.set("set_auto_cache", () => null);
    invokeHandlers.set("set_equalizer", () => 48000);
    invokeHandlers.set("set_audio_preamp", () => null);
    invokeHandlers.set("set_playback_speed", () => null);
    invokeHandlers.set("community_room_current", () => ({ room: null }));
    invokeHandlers.set("get_account_entitlements", () => null);
    invokeHandlers.set("auth_sync_settings", () => ({ settings: null, version: 0, updated_at_ms: 0 }));
    invokeHandlers.set("report_now_playing", () => null);
  });

  it("handles P0-2 startup delta racing get_state without leaving slices null, and enforces monotonic seq per slice", async () => {
    let resolveFirstGetState!: (val: FullState) => void;
    let getStateCount = 0;
    const trackA = makeTrack("1", "Alpha");
    const trackB = makeTrack("2", "Beta");

    invokeHandlers.set("get_state", () => {
      getStateCount += 1;
      if (getStateCount === 1) {
        return new Promise<FullState>((resolve) => {
          resolveFirstGetState = resolve;
        });
      }
      return makeFullState(6, {
        now_playing: trackA,
        player: {
          status: "playing",
          position_ms: 1000,
          buffered_ms: 10_000,
          duration_ms: 180_000,
          volume_percent: 80,
          shuffle: false,
          repeat: "off",
        },
      });
    });

    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={queryClient}>
        <AppProvider>
          <StoreProbe />
        </AppProvider>
      </QueryClientProvider>,
    );

    // Wait for Tauri event listeners to register before first get_state resolves
    await waitFor(() => {
      expect(listeners.has("state:playback")).toBe(true);
    });

    // Delta with seq=5 arrives BEFORE initial get_state(seq=3) resolves
    act(() => {
      emitTauriEvent("state:playback", {
        seq: 5,
        player: {
          status: "playing",
          position_ms: 500,
          buffered_ms: 5_000,
          duration_ms: 180_000,
          volume_percent: 80,
          shuffle: false,
          repeat: "off",
        },
        now_playing: trackA,
        volume_percent: 80,
        status_message: "",
      });
    });

    // Resolve initial get_state with older seq=3 — MUST hydrate and schedule follow-up refresh
    act(() => {
      resolveFirstGetState(makeFullState(3));
    });

    await waitFor(() => {
      expect(screen.getByTestId("pb-loaded")).toHaveTextContent("true");
      expect(screen.getByTestId("lib-loaded")).toHaveTextContent("true");
      expect(screen.getByTestId("sess-loaded")).toHaveTextContent("true");
      expect(screen.getByTestId("now-title")).toHaveTextContent("Alpha");
    });

    // Follow-up get_state was automatically triggered
    expect(getStateCount).toBeGreaterThanOrEqual(2);

    // Fresh library (seq=7) and history (seq=8) slices update independently
    act(() => {
      emitTauriEvent("state:library", { seq: 7, library: [trackA, trackB] });
      emitTauriEvent("state:history", {
        seq: 8,
        history: [{ track: trackA, played_at: Date.now() }],
      });
    });

    expect(screen.getByTestId("lib-count")).toHaveTextContent("2");
    expect(screen.getByTestId("hist-count")).toHaveTextContent("1");

    // Stale library event (seq=4 < 7) must be dropped
    act(() => {
      emitTauriEvent("state:library", { seq: 4, library: [] });
    });
    expect(screen.getByTestId("lib-count")).toHaveTextContent("2");
  });

  it("useListenAccumulator fires report_now_playing once after threshold and resets only on real replay", () => {
    vi.useFakeTimers();
    const perfSpy = vi.spyOn(performance, "now").mockImplementation(() => Date.now());
    try {
      let livePosMs = 0;
      const shortTrack = { ...makeTrack("short-1", "Short"), duration_ms: 4000 };

      function AccHarness() {
        useListenAccumulator({
          nowPlaying: shortTrack,
          playerStatus: "playing",
          serverOffline: false,
          getPositionMs: () => livePosMs,
        });
        return null;
      }

      render(<AccHarness />);

      // Advance 3s (threshold for 4s track is 2s = 50%)
      livePosMs = 2500;
      act(() => {
        vi.advanceTimersByTime(3200);
      });
      const reportsAfterFirst = invokeCalls.filter((c) => c.cmd === "report_now_playing").length;
      expect(reportsAfterFirst).toBe(1);

      // Staying past threshold does not double-report
      livePosMs = 3500;
      act(() => {
        vi.advanceTimersByTime(3000);
      });
      expect(invokeCalls.filter((c) => c.cmd === "report_now_playing").length).toBe(1);

      // Replaying from start after crossing 5000ms resets and reports again
      livePosMs = 5500;
      act(() => {
        vi.advanceTimersByTime(1100);
      });
      livePosMs = 500;
      act(() => {
        vi.advanceTimersByTime(3200);
      });
      expect(invokeCalls.filter((c) => c.cmd === "report_now_playing").length).toBe(2);
    } finally {
      perfSpy.mockRestore();
      vi.useRealTimers();
    }
  });

  it("useListenAccumulator does NOT count buffering time as active playback (D4-1)", () => {
    vi.useFakeTimers();
    const perfSpy = vi.spyOn(performance, "now").mockImplementation(() => Date.now());
    try {
      const shortTrack = { ...makeTrack("buf-1", "Buffering Track"), duration_ms: 4000 };

      function BufferingHarness() {
        useListenAccumulator({
          nowPlaying: shortTrack,
          playerStatus: "buffering",
          serverOffline: false,
          getPositionMs: () => 0,
        });
        return null;
      }

      render(<BufferingHarness />);
      act(() => {
        vi.advanceTimersByTime(10_000);
      });
      expect(invokeCalls.filter((c) => c.cmd === "report_now_playing").length).toBe(0);
    } finally {
      perfSpy.mockRestore();
      vi.useRealTimers();
    }
  });
});
