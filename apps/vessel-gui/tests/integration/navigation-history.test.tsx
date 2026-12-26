import { act, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { FullState, Playlist, TrackRef } from "../../src/api/types";

const api = vi.hoisted(() => ({
  getRecommendationProviders: vi.fn(async () => "all"),
  getWaveProviders: vi.fn(async () => "all"),
  getState: vi.fn(),
  getNextAutoplayChunk: vi.fn(),
  addToQueueBatch: vi.fn(async () => {}),
  next: vi.fn(async () => {}),
  reorderQueue: vi.fn(async () => {}),
}));
vi.mock("../../src/api/commands", () => api);

import { closeTopLayer, pushEscapeLayer } from "../../src/lib/escapeStack";
import { createQueueRuntimeRefs, createWaveRuntimeRefs } from "../../src/store/queue/queueRefs";
import { useQueueExpansion } from "../../src/store/queue/useQueueExpansion";
import { useNavigationState } from "../../src/store/useNavigationState";

const album = (title: string, extra: Partial<Playlist> = {}): Playlist => ({
  id: "external",
  title,
  description: "",
  cover_url: null,
  source_url: `https://example.test/${title}`,
  is_album: true,
  is_public: false,
  tracks: [],
  created_at_ms: 0,
  updated_at_ms: 0,
  ...extra,
});

function setup() {
  const { result } = renderHook(() => useNavigationState());
  const nav = () => result.current;
  const openAlbum = (playlist: Playlist) =>
    act(() => {
      nav().setExternalPlaylist(playlist);
      nav().navigateTo("playlist", { playlistId: "external" });
    });
  return { nav, openAlbum };
}

describe("navigation history", () => {
  it("keeps its own external album in every history entry", () => {
    const { nav, openAlbum } = setup();
    openAlbum(album("A"));
    const entryA = nav().entryId;
    openAlbum(album("B"));
    openAlbum(album("B"));
    act(() => nav().goBack());
    expect(nav().externalPlaylist?.title).toBe("A");
    expect(nav().entryId).toBe(entryA);
    act(() => nav().goForward());
    expect(nav().externalPlaylist?.title).toBe("B");
  });

  it("finishes or drops an album that was left while still loading", () => {
    const { nav, openAlbum } = setup();
    openAlbum(album("A", { _loading: true, _loadToken: 901 }));
    openAlbum(album("B", { _loading: true, _loadToken: 902 }));
    act(() => nav().resolveExternalPlaylist(901, album("A loaded")));
    act(() => nav().resolveExternalPlaylist(902, null));
    expect(nav().externalPlaylist?.title).toBe("A loaded");
    act(() => nav().goBack());
    expect(nav().view).toBe("home");
  });

  it("ignores repeated clicks and never returns to the auth screen", () => {
    const { nav } = setup();
    act(() => nav().navigateTo("search"));
    act(() => nav().navigateTo("search"));
    expect(nav().history).toHaveLength(1);

    act(() => nav().setView("auth"));
    act(() => nav().goBack());
    expect(nav().view).toBe("auth");
    act(() => nav().resetToView("home"));
    act(() => nav().goBack());
    expect(nav().view).toBe("home");
    expect(nav().canGoBack).toBe(false);
  });

  it("closes the queue before the fullscreen player whatever opened first", () => {
    const closed: string[] = [];
    const popQueue = pushEscapeLayer(() => closed.push("queue"));
    const popFullscreen = pushEscapeLayer(() => closed.push("fullscreen"), true);
    expect(closeTopLayer()).toBe(true);
    popQueue();
    expect(closeTopLayer()).toBe(true);
    popFullscreen();
    expect(closeTopLayer()).toBe(false);
    expect(closed).toEqual(["queue", "fullscreen"]);
  });
});

describe("queue expansion", () => {
  afterEach(() => localStorage.clear());

  it("waits for similar tracks already being fetched and advances once", async () => {
    const track = (id: string) =>
      ({ provider: "deezer", id, title: id, artists: ["X"], origin: "original" }) as unknown as TrackRef;
    const state = {
      queue: [track("a"), track("b")],
      queue_index: 1,
      now_playing: track("b"),
      player: { status: "playing", repeat: "off" },
    } as unknown as FullState;
    api.getState.mockResolvedValue(state);
    api.getRecommendationProviders.mockResolvedValue("all");
    let resolveChunk: (tracks: TrackRef[]) => void = () => {};
    api.getNextAutoplayChunk.mockReturnValue(new Promise((resolve) => (resolveChunk = resolve)));

    const queueRefs = { current: createQueueRuntimeRefs("off") };
    const waveRefs = {
      current: createWaveRuntimeRefs({ accountKey: "u", language: "any", styleClusterId: null, novelty: "balance" }),
    };
    const { result } = renderHook(() =>
      useQueueExpansion({
        state,
        lang: "ru",
        refresh: async () => {},
        showToast: () => {},
        isWaveActive: false,
        activeMixContext: null,
        smartShuffle: false,
        setWaveTracks: () => {},
        setWaveOffline: () => {},
        waveRefs,
        queueRefs,
      }),
    );
    await act(async () => {
      const presses = [result.current.playNextTrack(), result.current.playNextTrack()];
      await new Promise((resolve) => setTimeout(resolve, 0));
      expect(api.next).not.toHaveBeenCalled();
      resolveChunk([track("c")]);
      await Promise.all(presses);
    });
    expect(api.getNextAutoplayChunk).toHaveBeenCalledTimes(1);
    expect(api.addToQueueBatch).toHaveBeenCalledTimes(1);
    expect(api.next).toHaveBeenCalledTimes(1);
  });
});
