import type {
  AccountEntitlements,
  AccountState,
  ActiveSessionInfo,
  ArtistProfile,
  AuthResult,
  BillingCheckoutRequest,
  BillingCheckoutResponse,
  BillingOrderStatusResponse,
  BillingStatusResponse,
  BugReportRequest,
  BugReportResponse,
  CacheProgressPayload,
  CanonicalProviderKind,
  CaptchaChallenge,
  CaptchaItem,
  CloudSyncResult,
  CollectionItem,
  CollectionKind,
  CommunityOverviewResponse,
  CommunityUser,
  CommunityUserProfileResponse,
  CommunityUsersSearchResponse,
  CommunityWsServerMsg,
  CosmeticEntitlements,
  DiscordRpcSettings,
  DiscordStatusFormat,
  DownloadBatchResult,
  EqualizerBandDto,
  ExcludeArtistResponse,
  ExcludeTrackResponse,
  ExploreContent,
  ExternalLink,
  FollowedArtist,
  FriendItem,
  FriendRequestItem,
  FullState as WireFullState,
  GeniusArtistResponse,
  GeniusSocialLink,
  GlobalHotkey,
  HistoryEntry,
  ImageProxyConfig,
  LikesImportProgressPayload,
  ListenerEntry,
  ListenersLeaderboard,
  LoginRequest,
  MixItem,
  PlanFeatures,
  PlanInfo,
  PlansListResponse,
  PlatformChartAlbum,
  PlatformChartArtist,
  PlatformChartPlaylist,
  PlatformChartsResponse,
  PlatformChartTrack,
  PlaybackCapability,
  PlaybackCollectionContext,
  PlaybackStatus,
  PlayerState,
  Playlist as WirePlaylist,
  ProfileLink,
  ProfileMediaUploadResponse,
  ProfilePrivacySettings,
  ProfileShowcaseItem,
  ProfileStyle,
  ProgressPayload,
  ProviderKind,
  ProviderStatus,
  PublicPlaylistResponse,
  PublicShareArtistResponse,
  PublicShareTrackResponse,
  QueueContext,
  RegisterRequest,
  RepeatMode,
  ResolvedArtistProfile,
  ResolvedArtistTarget,
  ResolveTrackResponse,
  ResolveTrackUrlRequest,
  RoomChatMessage,
  RoomCurrentState,
  RoomDetail,
  RoomMemberInfo,
  RoomPlaybackState,
  RoomResponse,
  RoomSummary,
  RoomTrackSuggestion,
  RoomWsServerMsg,
  SavedCustomFileInfo,
  SaveUserSettingsRequest,
  SaveUserSettingsResponse,
  SearchOutcome,
  ServerCapabilities,
  ServerCompatibility,
  ServerInfo,
  ServerWaveChunkResponse,
  SmartShuffleResult,
  StatArtistItem,
  StateHistorySlice,
  StateLibrarySlice,
  StatePlaybackSlice,
  StatePlaylistsSlice as WireStatePlaylistsSlice,
  StateQueueSlice,
  StateSessionSlice,
  StatRecentItem,
  StatTrackItem,
  StorageStats,
  SubscriptionStatus,
  SyncedUserSettings,
  TasteArtistSummary,
  TasteClusterInfo,
  TasteMacroGenreGroup,
  TastePreference,
  TasteSubgenreInfo,
  TrackOrigin,
  TrackRef,
  TrackTime,
  UpdateProfileRequest,
  UpdateProgressPayload,
  UserInfo,
  UserProfile,
  UserRole,
  UserSettingsResponse,
  UserStatsResponse,
  UserTasteResponse,
  VerifiedUpdateInfo,
  WaveStyleOption,
  WorkshopInstallResponse,
  WorkshopItem,
  WorkshopKind,
  WorkshopListResponse,
  WorkshopPublishRequest,
  WorkshopSort,
  WrappedAlbumItem,
  WrappedArtistItem,
  WrappedGenreItem,
  WrappedResponse,
  WrappedTrackItem,
} from "./generated/contracts";

export type {
  AccountEntitlements,
  AccountState,
  ActiveSessionInfo,
  ArtistProfile,
  AuthResult,
  BillingCheckoutRequest,
  BillingCheckoutResponse,
  BillingOrderStatusResponse,
  BillingStatusResponse,
  BugReportRequest,
  BugReportResponse,
  CacheProgressPayload,
  CanonicalProviderKind,
  CaptchaChallenge,
  CaptchaItem,
  CloudSyncResult,
  CollectionItem,
  CollectionKind,
  CommunityOverviewResponse,
  CommunityUser,
  CommunityUserProfileResponse,
  CommunityUsersSearchResponse,
  CommunityWsServerMsg,
  CosmeticEntitlements,
  DiscordRpcSettings,
  DiscordStatusFormat,
  DownloadBatchResult,
  EqualizerBandDto,
  ExcludeArtistResponse,
  ExcludeTrackResponse,
  ExploreContent,
  ExternalLink,
  FollowedArtist,
  FriendItem,
  FriendRequestItem,
  GeniusArtistResponse,
  GeniusSocialLink,
  GlobalHotkey,
  HistoryEntry,
  ImageProxyConfig,
  LikesImportProgressPayload,
  ListenerEntry,
  ListenersLeaderboard,
  LoginRequest,
  MixItem,
  PlanFeatures,
  PlanInfo,
  PlansListResponse,
  PlatformChartAlbum,
  PlatformChartArtist,
  PlatformChartPlaylist,
  PlatformChartsResponse,
  PlatformChartTrack,
  PlaybackCapability,
  PlaybackCollectionContext,
  PlaybackStatus,
  PlayerState,
  ProfileLink,
  ProfileMediaUploadResponse,
  ProfilePrivacySettings,
  ProfileShowcaseItem,
  ProfileStyle,
  ProgressPayload,
  ProviderKind,
  ProviderStatus,
  PublicPlaylistResponse,
  PublicShareArtistResponse,
  PublicShareTrackResponse,
  QueueContext,
  RegisterRequest,
  RepeatMode,
  ResolvedArtistProfile,
  ResolvedArtistTarget,
  ResolveTrackResponse,
  ResolveTrackUrlRequest,
  RoomChatMessage,
  RoomCurrentState,
  RoomDetail,
  RoomMemberInfo,
  RoomPlaybackState,
  RoomResponse,
  RoomSummary,
  RoomTrackSuggestion,
  RoomWsServerMsg,
  SavedCustomFileInfo,
  SaveUserSettingsRequest,
  SaveUserSettingsResponse,
  SearchOutcome,
  ServerCapabilities,
  ServerCompatibility,
  ServerInfo,
  ServerWaveChunkResponse,
  SmartShuffleResult,
  StatArtistItem,
  StateHistorySlice,
  StateLibrarySlice,
  StatePlaybackSlice,
  StateQueueSlice,
  StateSessionSlice,
  StatRecentItem,
  StatTrackItem,
  StorageStats,
  SubscriptionStatus,
  SyncedUserSettings,
  TasteArtistSummary,
  TasteClusterInfo,
  TasteMacroGenreGroup,
  TastePreference,
  TasteSubgenreInfo,
  TrackOrigin,
  TrackRef,
  TrackTime,
  UpdateProfileRequest,
  UpdateProgressPayload,
  UserInfo,
  UserProfile,
  UserRole,
  UserSettingsResponse,
  UserStatsResponse,
  UserTasteResponse,
  VerifiedUpdateInfo,
  WaveStyleOption,
  WorkshopInstallResponse,
  WorkshopItem,
  WorkshopKind,
  WorkshopListResponse,
  WorkshopPublishRequest,
  WorkshopSort,
  WrappedAlbumItem,
  WrappedArtistItem,
  WrappedGenreItem,
  WrappedResponse,
  WrappedTrackItem,
};

export type EqBand = EqualizerBandDto;

export interface Playlist extends WirePlaylist {
  /** Локальное UI-поле: ID создателя плейлиста Vessel для перехода в профиль */
  author_id?: string | null;
  /** Локальное UI-поле: оптимистичный переход на альбом/плейлист, пока грузятся треки */
  _loading?: boolean;
  /** Локальное UI-поле: токен асинхронной загрузки для защиты от гонки при быстрой навигации */
  _loadToken?: number;
}

export type FullState = Omit<WireFullState, "playlists"> & {
  playlists: Playlist[];
};

export type StatePlaylistsSlice = Omit<WireStatePlaylistsSlice, "playlists"> & {
  playlists: Playlist[];
};

export type CustomizationPayload = Record<string, unknown>;
export type UserPresetPayload = Record<string, unknown>;

export interface ServerLyricsCandidate {
  provider: string;
  sync_level: "word_level" | "line_level" | "plain";
  format: "richsync" | "ttml" | "lrc" | "plain";
  content: string;
  is_meta?: boolean;
  source?: string;
}

export interface ServerLyricsEntry {
  syncedLyrics?: string | null;
  plainLyrics?: string | null;
  instrumental?: boolean;
  detail?: string;
  candidates?: ServerLyricsCandidate[];
}

export type ServerLyricsResponse = ServerLyricsEntry | ServerLyricsEntry[] | null;

export interface Toast {
  id: number;
  message: string;
  kind: "info" | "error" | "success";
}

export type View =
  | "home"
  | "search"
  | "library"
  | "playlists"
  | "favorites"
  | "downloads"
  | "local"
  | "recent"
  | "queue"
  | "settings"
  | "wave";

export interface GeniusArtistInfo extends GeniusArtistResponse {
  headerImageUrl?: string | null;
  avatarUrl?: string | null;
  biographyDom?: Record<string, unknown> | unknown[] | null;
  socialLinks?: GeniusSocialLink[];
}
