import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { RoomDetail, TrackRef } from "../../src/api/types";

const mockShowToast = vi.fn();
const mockToggleQueue = vi.fn();
const mockCycleShuffleMode = vi.fn();
const mockClearQueue = vi.fn().mockResolvedValue(undefined);
const mockPlayQueueIndex = vi.fn().mockResolvedValue(undefined);

const stateMocks = {
  isQueueOpen: true,
  guestLockedRoom: null as RoomDetail | null,
};

const track1: TrackRef = {
  provider: "deezer",
  id: "t-1",
  title: "First Track",
  artists: ["Artist One"],
  artist_ids: [],
  duration_ms: 210_000,
  artwork_url: null,
  web_url: "https://www.deezer.com/track/1",
  capability: { kind: "full" },
  genres: [],
  explicit: false,
  drm: false,
  origin: "original",
};

const track2: TrackRef = {
  ...track1,
  id: "t-2",
  title: "Second Track",
  artists: ["Artist Two"],
  web_url: "https://www.deezer.com/track/2",
};

vi.mock("../../src/store", () => ({
  usePlaybackState: () => ({
    player: {
      status: "playing",
      position_ms: 15_000,
      duration_ms: 210_000,
      volume_percent: 75,
      shuffle: false,
      repeat: "off",
      current_track_id: "t-1",
    },
    nowPlaying: track1,
    queue: [track1, track2],
    queueIndex: 0,
    smartShuffle: false,
    cycleShuffleMode: mockCycleShuffleMode,
    smartTrackKeys: new Set<string>(),
  }),
  useSession: () => ({
    lang: "ru",
    accountState: { kind: "authenticated", user_id: "guest-1", username: "guest" },
  }),
  useNavigation: () => ({ fullscreenOpen: false }),
  useRoom: () => ({
    activeRoom: stateMocks.guestLockedRoom,
  }),
  useToastActions: () => ({
    showToast: mockShowToast,
    dismissToast: vi.fn(),
  }),
}));

vi.mock("../../src/customization", () => ({
  useCustomization: () => ({
    config: { player: { queuePosition: "right" } },
  }),
  useCustomizationLayout: () => ({
    wallpaperData: null,
    isGlass: false,
    ambientMode: "dynamic",
    sidebarPosition: "left",
    sidebarStyle: "dock",
    sidebarAutoHide: false,
    playerPosition: "bottom",
    playerStyle: "progress_fill",
  }),
  useQueueDrawer: () => ({
    isQueueOpen: stateMocks.isQueueOpen,
    toggleQueue: mockToggleQueue,
  }),
}));

vi.mock("../../src/api/commands", () => ({
  clearQueue: () => mockClearQueue(),
  playQueueIndex: (...args: unknown[]) => mockPlayQueueIndex(...args),
  togglePlayback: vi.fn().mockResolvedValue(undefined),
  playNext: vi.fn().mockResolvedValue(undefined),
  removeFromQueue: vi.fn().mockResolvedValue(undefined),
  moveQueueItem: vi.fn().mockResolvedValue(undefined),
}));

vi.mock("../../src/components/queue/CompactDrawerLyrics", () => ({
  CompactDrawerLyrics: () => <div data-testid="compact-lyrics-panel">Synced Lyrics View</div>,
}));

vi.mock("../../src/components/MiniContextMenu", () => ({
  MiniContextMenu: () => null,
}));

import { QueueDrawer } from "../../src/components/QueueDrawer";

describe("QueueDrawer integration", () => {
  beforeEach(() => {
    stateMocks.isQueueOpen = true;
    stateMocks.guestLockedRoom = null;
    mockShowToast.mockClear();
    mockToggleQueue.mockClear();
    mockClearQueue.mockClear();
  });

  it("renders queue tracks, switches to Lyrics tab, and closes on Escape", () => {
    const { unmount } = render(<QueueDrawer />);

    expect(screen.getByText("First Track")).toBeInTheDocument();
    expect(screen.getByText("Second Track")).toBeInTheDocument();

    const lyricsTabBtn = screen.getByRole("button", { name: /текст/i });
    fireEvent.click(lyricsTabBtn);
    expect(screen.getByTestId("compact-lyrics-panel")).toBeInTheDocument();

    fireEvent.keyDown(window, { key: "Escape" });
    expect(mockToggleQueue).toHaveBeenCalledTimes(1);

    // Clean unmount without leaking errors
    unmount();
  });

  it("blocks queue mutations with a toast when user is a room guest", () => {
    stateMocks.guestLockedRoom = {
      summary: {
        id: "r1",
        code: "ROOM01",
        title: "Host Room",
        owner: { id: "host-99", username: "host", display_name: "Host", online: true },
        is_private: false,
        max_members: 5,
        member_count: 2,
        members_preview: [],
        created_at_ms: 0,
      },
      members: [
        { user: { id: "host-99", username: "host", display_name: "Host", online: true }, role: "host", joined_at_ms: 0 },
        { user: { id: "guest-1", username: "guest", display_name: "Guest", online: true }, role: "guest", joined_at_ms: 0 },
      ],
      playback: {
        is_playing: true,
        anchor_pos_ms: 0,
        anchor_server_ts_ms: 0,
        seq: 1,
        queue: [track1, track2],
        queue_index: 0,
      },
      messages: [],
      suggestions: [],
    };

    render(<QueueDrawer />);
    const secondTrackEl = screen.getByText("Second Track");
    fireEvent.click(secondTrackEl);

    expect(mockPlayQueueIndex).not.toHaveBeenCalled();
    expect(mockShowToast).toHaveBeenCalledWith(
      "Управлять очередью может только ведущий комнаты",
      false,
    );
  });
});
