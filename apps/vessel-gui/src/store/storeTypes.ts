import type {
  AccountState,
  HistoryEntry,
  ImageProxyConfig,
  PlaybackCollectionContext,
  PlayerState,
  Playlist,
  ProviderStatus,
  RoomDetail,
  TrackRef,
  UserProfile,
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
  /** Номер записи истории: к нему привязаны позиция скролла и сортировка страницы. */
  id: number;
  view: string;
  playlistId: string | null;
  artist: string | null;
  artistProvider: string | null;
  artistId: string | null;
  targetUserId: string | null;
  /** Альбом/плейлист вне медиатеки, открытый в этой записи (`playlistId === "external"`). */
  externalPlaylist: Playlist | null;
}

export interface PlaybackProgress {
  status: string;
  position_ms: number;
  buffered_ms: number;
  duration_ms: number;
}

export interface ToastStore {
  toast: string | null;
  toastError: boolean;
  toastAction: ToastAction | null;
  showToast: (
    message: string,
    error?: boolean,
    durationMs?: number,
    action?: ToastAction,
  ) => void;
  dismissToast: () => void;
}

export type NavDirection = "push" | "back" | "forward" | "tab";

export interface NavigationStore {
  view: string;
  entryId: number;
  navDirection: NavDirection;
  playlistId: string | null;
  artist: string | null;
  artistProvider: string | null;
  artistId: string | null;
  targetUserId: string | null;
  fullscreenOpen: boolean;
  setFullscreenOpen: (open: boolean) => void;
  setView: (view: string) => void;
  /** Открывает раздел с чистой историей (вход, выход из аккаунта). */
  resetToView: (view: string) => void;
  navigateTo: (
    view: string,
    params?: {
      playlistId?: string;
      artist?: string;
      provider?: string;
      artistId?: string;
      userId?: string;
      /** Не оставлять текущую страницу в истории (например, она удалена). */
      replace?: boolean;
    },
  ) => void;
  canGoBack: boolean;
  goBack: () => void;
  canGoForward: boolean;
  goForward: () => void;
  sidebarCollapsed: boolean;
  setSidebarCollapsed: React.Dispatch<React.SetStateAction<boolean>>;
  toggleSidebarCollapsed: () => void;
  isSettingsOpen: boolean;
  setIsSettingsOpen: (open: boolean) => void;
  openSettings: () => void;
  closeSettings: () => void;
}

export interface WaveStore {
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
    mood?: string;
    styleClusterId: string | null;
    novelty: "familiar" | "balance" | "fresh";
    language: string;
    autoplay?: boolean;
  }) => Promise<TrackRef[]>;
  regenerateWave: (opts?: { force?: boolean; autoplay?: boolean }) => Promise<TrackRef[]>;
  loadMoreWaveArc: () => Promise<void>;
  startTrackStation: (track: TrackRef) => Promise<void>;
  excludeTrackFromTaste: (track: TrackRef) => Promise<void>;
}

export interface PlaybackStateStore {
  playbackLoaded: boolean;
  player: PlayerState | null;
  nowPlaying: TrackRef | null;
  queue: TrackRef[];
  queueIndex: number | null;
  volumePercent: number;
  statusMessage: string;
  hasEverPlayed: boolean;
  setHasEverPlayed: React.Dispatch<React.SetStateAction<boolean>>;
  activeMixContext: MixContext | null;
  setActiveMixContext: (ctx: MixContext | null) => void;
  smartShuffle: boolean;
  setSmartShuffle: (val: boolean) => void;
  smartTrackKeys: Set<string>;
  expandQueueTracks: (count?: number, force?: boolean) => Promise<TrackRef[]>;
  playNextTrack: () => Promise<void>;
  toggleShuffle: () => Promise<void>;
  toggleSmartShuffle: () => Promise<void>;
  cycleShuffleMode: () => Promise<void>;
  playTracks: (
    tracks: TrackRef[],
    start?: number,
    forceNewQueue?: boolean,
    opts?: PlayTracksOptions,
  ) => Promise<void>;
}

export interface LibraryStore {
  libraryLoaded: boolean;
  library: TrackRef[];
  playlists: Playlist[];
  history: HistoryEntry[];
  favoriteKeysSet: Set<string>;
  externalPlaylist: Playlist | null;
  /** Готовит альбом для следующего `navigateTo("playlist", { playlistId: "external" })`. */
  setExternalPlaylist: (playlist: Playlist | null) => void;
  resolveExternalPlaylist: (loadToken: number, playlist: Playlist | null) => void;
  cacheProgress: CacheProgressPayload | null;
}

export interface SessionStore {
  sessionLoaded: boolean;
  lang: Lang;
  providers: ProviderStatus[];
  soundcloudEnabled: boolean;
  yandexEnabled: boolean;
  deezerEnabled: boolean;
  spotifyEnabled: boolean;
  youtubeMusicEnabled: boolean;
  vkMusicEnabled: boolean;
  userProfile: UserProfile | null;
  accountState: AccountState | null;
  serverOffline: boolean;
  needsUserSelection: boolean;
  waveSource: string;
  imageProxy: ImageProxyConfig | null;
  discordRpc: boolean;
  refresh: () => Promise<void>;
  isAuthModalOpen: boolean;
  setIsAuthModalOpen: (open: boolean) => void;
  openAuthModal: () => void;
  closeAuthModal: () => void;
  logoutAccount: (skipBackendCall?: boolean) => Promise<void>;
  resetSessionCaches: (reason?: AccountChangeReason) => void;
  syncCloudSettings: (forceAuthenticated?: boolean) => Promise<void>;
}

export interface RoomStore {
  activeRoom: RoomDetail | null;
  setActiveRoom: React.Dispatch<React.SetStateAction<RoomDetail | null>>;
}
