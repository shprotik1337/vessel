import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { CollectionItem, Playlist, RoomTrackSuggestion, TrackRef } from "../../src/api/types";
import { emitAppEvent, onAppEvent } from "../../src/lib/appEvents";
import { STORAGE_KEYS } from "../../src/lib/storageKeys";

const mockAuthSyncSettings = vi.fn();
const mockAuthSaveUserSettings = vi.fn();
const mockAuthGetUserSettings = vi.fn();
const mockSetAudioAgc = vi.fn().mockResolvedValue(undefined);
const mockSetCrossfade = vi.fn().mockResolvedValue(undefined);
const mockPreviewPlaylistUrl = vi.fn();
const mockSaveCustomization = vi.fn().mockResolvedValue(undefined);
const mockGetCustomization = vi.fn().mockResolvedValue(null);
const mockGetUserPresets = vi.fn().mockResolvedValue([]);
const mockWindowSetZoom = vi.fn().mockResolvedValue(undefined);

vi.mock("../../src/api/commands", () => ({
  authSyncSettings: (...args: unknown[]) => mockAuthSyncSettings(...args),
  authSaveUserSettings: (...args: unknown[]) => mockAuthSaveUserSettings(...args),
  authGetUserSettings: (...args: unknown[]) => mockAuthGetUserSettings(...args),
  setAudioAgc: (...args: unknown[]) => mockSetAudioAgc(...args),
  setCrossfade: (...args: unknown[]) => mockSetCrossfade(...args),
  previewPlaylistUrl: (...args: unknown[]) => mockPreviewPlaylistUrl(...args),
  saveCustomization: (...args: unknown[]) => mockSaveCustomization(...args),
  getCustomization: (...args: unknown[]) => mockGetCustomization(...args),
  getUserPresets: (...args: unknown[]) => mockGetUserPresets(...args),
  windowSetZoom: (...args: unknown[]) => mockWindowSetZoom(...args),
}));

const mockSearchResults: {
  allAlbums: CollectionItem[];
  collections: CollectionItem[];
} = {
  allAlbums: [],
  collections: [],
};

vi.mock("../../src/pages/search/index", () => ({
  SEARCH_PLATFORMS: [{ key: "soundcloud", label: "SoundCloud" }],
  useSearchExecution: () => ({
    results: [],
    collections: mockSearchResults.collections,
    allTracks: [],
    allArtists: [],
    allPlaylists: [],
    allAlbums: mockSearchResults.allAlbums,
    loading: false,
    message: null,
    error: null,
  }),
  useSearchRecommendations: () => ({ recs: [], recsLoading: false }),
  SearchBar: () => <div data-testid="search-bar" />,
  SearchHeroRecs: () => null,
  SearchArtistCard: () => null,
  SearchCollectionCard: ({
    item,
    onOpen,
  }: {
    item: CollectionItem;
    onOpen: (c: CollectionItem) => void;
  }) => (
    <button data-testid={`col-${item.id}`} onClick={() => onOpen(item)}>
      {item.title}
    </button>
  ),
  SearchResultsAll: ({
    allAlbums,
    onOpenPreview,
  }: {
    allAlbums: CollectionItem[];
    onOpenPreview: (c: CollectionItem) => void;
  }) => (
    <div>
      {allAlbums.map((a) => (
        <button key={a.id} data-testid={`col-${a.id}`} onClick={() => onOpenPreview(a)}>
          {a.title}
        </button>
      ))}
    </div>
  ),
  SearchCollectionPreview: ({
    preview,
    onClose,
  }: {
    preview: { playlist: Playlist | null; loading: boolean };
    onClose: () => void;
  }) => (
    <div data-testid="search-preview">
      <span data-testid="preview-title">
        {preview.loading ? "loading" : (preview.playlist?.title ?? "empty")}
      </span>
      <button data-testid="close-preview" onClick={onClose}>
        Close
      </button>
    </div>
  ),
}));

vi.mock("../../src/components/PageAmbientBackdrop", () => ({
  PageAmbientBackdrop: () => null,
}));
vi.mock("../../src/themes/ThemeSlot", () => ({
  ThemeSlot: () => null,
}));
vi.mock("../../src/components/Artwork", () => ({
  Artwork: () => <div data-testid="artwork" />,
}));
vi.mock("../../src/components/PlatformIcon", () => ({
  PlatformIcon: () => null,
}));

const mockNavigateTo = vi.fn();
vi.mock("../../src/store", () => ({
  useEntryState: (_name: string, initial: unknown) => [initial, vi.fn()],
  usePlaybackState: () => ({
    nowPlaying: null,
    playTracks: vi.fn(),
  }),
  useLibrary: () => ({
    library: [],
    playlists: [],
  }),
  useSession: () => ({
    accountState: { kind: "authenticated", user_id: "u1", username: "tester" },
    serverOffline: false,
    lang: "ru",
  }),
  useNavigation: () => ({
    navigateTo: mockNavigateTo,
  }),
  useToastActions: () => ({
    showToast: vi.fn(),
    dismissToast: vi.fn(),
  }),
  useSearch: () => ({
    searchQuery: "test",
    setSearchQuery: vi.fn(),
    searchProvider: "soundcloud",
    setSearchProvider: vi.fn(),
  }),
}));

import { useCloudSettingsSync } from "../../src/store/useCloudSettingsSync";
import { useNavigationState } from "../../src/store/useNavigationState";
import {
  CustomizationProvider,
  useCustomization,
  type ThemePreset,
} from "../../src/customization/CustomizationContext";
import { RoomSuggestionRow } from "../../src/pages/room/RoomSuggestSearch";
import { Search } from "../../src/pages/Search";

function makeTrack(id: string, title: string): TrackRef {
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

function makePlaylist(id: string, title: string): Playlist {
  return {
    id,
    title,
    description: "",
    cover_url: null,
    source_url: `https://soundcloud.com/a/sets/${id}`,
    is_album: true,
    is_public: true,
    artist_name: "Artist",
    author_url: null,
    author_id: null,
    tracks: [makeTrack(id, title)],
    created_at_ms: 0,
    updated_at_ms: 0,
  };
}

describe("C5-2 regressions: cloud sync race, navigation user-profile/cap, preview+logout, room suggestions, search preview race", () => {
  beforeEach(() => {
    localStorage.clear();
    mockAuthSyncSettings.mockReset();
    mockAuthSaveUserSettings.mockReset();
    mockAuthGetUserSettings.mockReset();
    mockPreviewPlaylistUrl.mockReset();
    mockSaveCustomization.mockClear();
    mockNavigateTo.mockClear();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("drops stale authSyncSettings response after logout/resetCloudSettingsSync (generation guard)", async () => {
    let resolveSync!: (v: unknown) => void;
    mockAuthSyncSettings.mockImplementation(
      () => new Promise((resolve) => { resolveSync = resolve; }),
    );

    const syncedEvents: unknown[] = [];
    const off = onAppEvent("vessel:cloud-settings-synced", (payload) => {
      syncedEvents.push(payload);
    });

    function SyncHarness({ authed }: { authed: boolean }) {
      const { syncCloudSettings, resetCloudSettingsSync } = useCloudSettingsSync(authed);
      return (
        <div>
          <button data-testid="sync" onClick={() => void syncCloudSettings()}>Sync</button>
          <button data-testid="reset" onClick={() => resetCloudSettingsSync()}>Reset</button>
        </div>
      );
    }

    const { rerender } = render(<SyncHarness authed={true} />);
    fireEvent.click(screen.getByTestId("sync"));

    // User logs out before the network request resolves
    fireEvent.click(screen.getByTestId("reset"));
    rerender(<SyncHarness authed={false} />);

    await act(async () => {
      resolveSync({
        version: 99,
        settings: {
          schema_version: 2,
          auto_similar: false,
          audio_agc: true,
          autoplay_last: true,
          crossfade_enabled: true,
          crossfade_sec: 12,
        },
      });
      await Promise.resolve();
    });

    expect(syncedEvents).toHaveLength(0);
    expect(localStorage.getItem(STORAGE_KEYS.AUDIO_AGC)).toBeNull();
    off();
  });

  it("navigates to user-profile, runs pure goBack/goForward, and caps history at 100 entries", () => {
    function NavHarness() {
      const nav = useNavigationState();
      return (
        <div>
          <span data-testid="view">{nav.view}</span>
          <span data-testid="target-uid">{nav.targetUserId ?? "none"}</span>
          <span data-testid="hist-len">{nav.history.length}</span>
          <button
            data-testid="go-profile"
            onClick={() => nav.navigateTo("user-profile", { userId: "usr-42" })}
          >
            Profile
          </button>
          <button
            data-testid="go-search"
            onClick={() => nav.navigateTo("search")}
          >
            Search
          </button>
          <button data-testid="back" onClick={() => nav.goBack()}>Back</button>
          <button data-testid="forward" onClick={() => nav.goForward()}>Forward</button>
        </div>
      );
    }

    render(<NavHarness />);
    fireEvent.click(screen.getByTestId("go-profile"));
    expect(screen.getByTestId("view")).toHaveTextContent("user-profile");
    expect(screen.getByTestId("target-uid")).toHaveTextContent("usr-42");

    fireEvent.click(screen.getByTestId("back"));
    expect(screen.getByTestId("view")).toHaveTextContent("home");

    fireEvent.click(screen.getByTestId("forward"));
    expect(screen.getByTestId("view")).toHaveTextContent("user-profile");
    expect(screen.getByTestId("target-uid")).toHaveTextContent("usr-42");

    // Push 120 entries — history must stay capped at 100
    for (let i = 0; i < 120; i += 1) {
      fireEvent.click(screen.getByTestId("go-search"));
    }
    expect(Number(screen.getByTestId("hist-len").textContent)).toBeLessThanOrEqual(100);
  });

  it("cancels theme preview and pending debounced save on account logout without writing to disk", () => {
    vi.useFakeTimers();
    const previewPreset: ThemePreset = {
      id: "c5-preview",
      name: "C5 Preview",
      desc: "C5 preview",
      themeMode: "custom",
      accentColor: "#ff2299",
      appBgColor: "#0a0a0a",
      sidebarBgColor: "#101010",
      playerBgColor: "#141414",
      cardBgColor: "#1a1a1a",
      textColor: "#ffffff",
      glassMode: true,
      glassOpacity: 60,
      borderRadius: "round",
    };

    function PreviewHarness() {
      const { config, isPreviewActive, startPreview } = useCustomization();
      return (
        <div>
          <span data-testid="accent">{config.theme.accentColor}</span>
          <span data-testid="is-preview">{String(isPreviewActive)}</span>
          <button data-testid="start" onClick={() => startPreview(previewPreset)}>Start</button>
        </div>
      );
    }

    render(
      <CustomizationProvider>
        <PreviewHarness />
      </CustomizationProvider>,
    );

    const initialAccent = screen.getByTestId("accent").textContent;
    act(() => {
      screen.getByTestId("start").click();
    });
    expect(screen.getByTestId("is-preview")).toHaveTextContent("true");
    expect(screen.getByTestId("accent")).toHaveTextContent("#ff2299");
    expect(mockSaveCustomization).not.toHaveBeenCalled();

    // Account logout cancels preview and never flushes preview to IPC/storage
    act(() => {
      emitAppEvent("vessel:account-changed", { reason: "logout" });
      vi.advanceTimersByTime(1000);
    });
    expect(screen.getByTestId("is-preview")).toHaveTextContent("false");
    expect(screen.getByTestId("accent")).toHaveTextContent(initialAccent ?? "");
    expect(mockSaveCustomization).not.toHaveBeenCalled();
  });

  it("renders pending room track suggestions with title, author, and action controls", () => {
    const suggestion: RoomTrackSuggestion = {
      id: "sugg-1",
      room_id: "room-1",
      track: makeTrack("t99", "Midnight City"),
      tracks: [makeTrack("t99", "Midnight City")],
      collection_title: null,
      suggested_by: {
        id: "guest-7",
        username: "m83fan",
        display_name: "M83 Fan",
        online: true,
      },
      created_at_ms: Date.now(),
      status: "pending",
    };

    render(
      <RoomSuggestionRow
        suggestion={suggestion}
        lang="ru"
        actions={<button data-testid="approve-btn">Принять</button>}
      />,
    );

    expect(screen.getByText("Midnight City")).toBeInTheDocument();
    expect(screen.getByText(/M83 Fan/)).toBeInTheDocument();
    expect(screen.getByTestId("approve-btn")).toBeInTheDocument();
  });

  it("ignores stale Search previewPlaylistUrl response when user closes preview before it resolves", async () => {
    const itemA: CollectionItem = {
      kind: "album",
      provider: "soundcloud",
      id: "alb-a",
      title: "Album A",
      subtitle: "Artist A",
      artwork_url: null,
      web_url: "https://soundcloud.com/a/sets/alb-a",
      track_count: 5,
    };
    mockSearchResults.allAlbums = [itemA];

    let resolveA!: (pl: Playlist) => void;
    mockPreviewPlaylistUrl.mockImplementationOnce(
      () => new Promise<Playlist>((resolve) => { resolveA = resolve; }),
    );

    render(
      <CustomizationProvider>
        <Search />
      </CustomizationProvider>,
    );

    fireEvent.click(screen.getByTestId("col-alb-a"));
    expect(screen.getByTestId("preview-title")).toHaveTextContent("loading");

    // User closes preview before slow response arrives
    fireEvent.click(screen.getByTestId("close-preview"));
    expect(screen.queryByTestId("search-preview")).not.toBeInTheDocument();

    // Late response resolves — preview MUST stay closed
    await act(async () => {
      resolveA(makePlaylist("alb-a", "Album A Loaded"));
      await Promise.resolve();
    });

    await waitFor(() => {
      expect(screen.queryByTestId("search-preview")).not.toBeInTheDocument();
    });
  });
});
