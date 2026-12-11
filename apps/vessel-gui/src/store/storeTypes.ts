import type {
  FullState,
  PlaybackCollectionContext,
  Playlist,
  RoomDetail,
  TrackRef,
} from "../api/types";
import type { AccountChangeReason } from "../lib/utils";
import type { Lang } from "../i18n";

export interface CacheProgressPayload {
  completed: number;
  total: number;
  title: string;
  downloaded: number;
  skipped: number;
  failed: number;
}

export interface CacheCompletePayload {
  total: number;
  downloaded: number;
  skipped: number;
  failed: number;
}

export interface ToastAction {
  label: string;
  onClick: () => void;
}

export interface PlayTracksOptions {
  preserveWave?: boolean;
  preserveMix?: boolean;
  preserveStation?: boolean;
  preserveShuffle?: boolean;
  context?: string;
  collection?: PlaybackCollectionContext;
}

export interface MixContext {
  title: string;
  artists: string[];
  tracks: TrackRef[];
}

export interface NavEntry {
  view: string;
  playlistId: string | null;
  artist: string | null;
  artistProvider: string | null;
  artistId: string | null;
  targetUserId: string | null;
}

export interface PlaybackProgress {
  status: string;
  position_ms: number;
  buffered_ms: number;
  duration_ms: number;
}

export interface AppStore {
  state: FullState | null;
  favoriteKeysSet: Set<string>;
  cacheProgress: CacheProgressPayload | null;
  toast: string | null;
  toastError: boolean;
  toastAction: ToastAction | null;
  dismissToast: () => void;
  playlists: Playlist[];
  view: string;
  playlistId: string | null;
  artist: string | null;
  artistProvider: string | null;
  artistId: string | null;
  targetUserId: string | null;
  lang: Lang;
  waveTracks: TrackRef[];
  setWaveTracks: (tracks: TrackRef[]) => void;
  isWaveActive: boolean;
  setIsWaveActive: (active: boolean) => void;
  waveLoading: boolean;
  waveOffline: boolean;
  waveMood: string;
  setWaveMood: (mood: string) => void;
  waveLanguage: string;
  setWaveLanguage: (language: string) => void;
  waveStyleClusterId: string | null;
  waveNovelty: "familiar" | "balance" | "fresh";
  applyWaveTuning: (opts: {
    styleClusterId: string | null;
    novelty: "familiar" | "balance" | "fresh";
    language: string;
    autoplay?: boolean;
  }) => Promise<TrackRef[]>;
  regenerateWave: (opts?: { force?: boolean; autoplay?: boolean }) => Promise<TrackRef[]>;
  loadMoreWaveArc: () => Promise<void>;
  startTrackStation: (track: TrackRef) => Promise<void>;
  excludeTrackFromTaste: (track: TrackRef) => Promise<void>;
  activeMixContext: MixContext | null;
  setActiveMixContext: (ctx: MixContext | null) => void;
  externalPlaylist: Playlist | null;
  setExternalPlaylist: (pl: Playlist | null) => void;
  expandQueueTracks: (count?: number, force?: boolean) => Promise<TrackRef[]>;
  playNextTrack: () => Promise<void>;
  smartShuffle: boolean;
  setSmartShuffle: (val: boolean) => void;
  smartTrackKeys: Set<string>;
  toggleShuffle: () => Promise<void>;
  toggleSmartShuffle: () => Promise<void>;
  cycleShuffleMode: () => Promise<void>;
  fullscreenOpen: boolean;
  setFullscreenOpen: (open: boolean) => void;
  searchQuery: string;
  setSearchQuery: (query: string) => void;
  searchProvider: string;
  setSearchProvider: (provider: string) => void;
  setView: (view: string) => void;
  navigateTo: (
    view: string,
    params?: {
      playlistId?: string;
      artist?: string;
      provider?: string;
      artistId?: string;
      userId?: string;
    },
  ) => void;
  canGoBack: boolean;
  goBack: () => void;
  canGoForward: boolean;
  goForward: () => void;
  sidebarCollapsed: boolean;
  setSidebarCollapsed: React.Dispatch<React.SetStateAction<boolean>>;
  toggleSidebarCollapsed: () => void;
  showToast: (
    message: string,
    error?: boolean,
    durationMs?: number,
    action?: ToastAction,
  ) => void;
  isSettingsOpen: boolean;
  setIsSettingsOpen: (open: boolean) => void;
  openSettings: () => void;
  closeSettings: () => void;
  playTracks: (
    tracks: TrackRef[],
    start?: number,
    forceNewQueue?: boolean,
    opts?: PlayTracksOptions,
  ) => Promise<void>;
  refresh: () => Promise<void>;
  hasEverPlayed: boolean;
  setHasEverPlayed: React.Dispatch<React.SetStateAction<boolean>>;
  isAuthModalOpen: boolean;
  setIsAuthModalOpen: (open: boolean) => void;
  openAuthModal: () => void;
  closeAuthModal: () => void;
  isMigrationModalOpen: boolean;
  setIsMigrationModalOpen: (open: boolean) => void;
  logoutAccount: (skipBackendCall?: boolean) => Promise<void>;
  resetSessionCaches: (reason?: AccountChangeReason) => void;
  syncCloudSettings: () => Promise<void>;
  activeRoom: RoomDetail | null;
  setActiveRoom: React.Dispatch<React.SetStateAction<RoomDetail | null>>;
}
