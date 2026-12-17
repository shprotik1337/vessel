import type {
  ProviderKind,
  PlaybackStatus,
  UserRole,
  SubscriptionStatus,
  CosmeticEntitlements,
  PlanFeatures,
  PlanInfo,
  PlansListResponse,
  AccountEntitlements,
} from "./generated/contracts";

export interface EqBand {
  frequency: number;
  gainDb: number;
  q: number;
}

export type {
  ProviderKind,
  PlaybackStatus,
  UserRole,
  SubscriptionStatus,
  CosmeticEntitlements,
  PlanFeatures,
  PlanInfo,
  PlansListResponse,
  AccountEntitlements,
};

export type TrackOrigin = "original" | "smart_shuffle" | "autoplay" | "my_wave";

export interface TrackRef {
  provider: ProviderKind;
  id: string;
  title: string;
  artists: string[];
  duration_ms: number | null;
  artwork_url: string | null;
  web_url: string;
  capability: PlaybackCapability;
  genres: string[];
  explicit: boolean;
  drm: boolean;
  origin?: TrackOrigin;
  album_url?: string | null;
  album_title?: string | null;
}

export type PlaybackCapability =
  | { kind: "full" }
  | { kind: "preview"; seconds: number }
  | { kind: "unavailable"; reason: string };

export type RepeatMode = "off" | "all" | "one";

export interface PlayerState {
  status: PlaybackStatus;
  position_ms: number;
  buffered_ms: number;
  duration_ms: number;
  volume_percent: number;
  shuffle: boolean;
  repeat: RepeatMode;
}

export interface Playlist {
  id: string;
  title: string;
  description: string;
  source_url: string | null;
  cover_url: string | null;
  tracks: TrackRef[];
  created_at_ms: number;
  updated_at_ms: number;
  is_album?: boolean;
  artist_name?: string | null;
  is_public?: boolean;
}

export interface HistoryEntry {
  track: TrackRef;
  played_at_ms: number;
  completed: boolean;
  skipped: boolean;
}

export interface ProviderStatus {
  kind: string;
  label: string;
  connected: boolean;
  has_credentials: boolean;
  enabled: boolean;
  guest?: boolean;
  origin: string;
}

export interface ImageProxyConfig {
  server_url: string;
  routed_providers: string[];
}

export interface FullState {
  player: PlayerState;
  queue: TrackRef[];
  queue_index: number | null;
  now_playing: TrackRef | null;
  library: TrackRef[];
  playlists: Playlist[];
  history: HistoryEntry[];
  providers: ProviderStatus[];
  volume_percent: number;
  soundcloud_enabled: boolean;
  yandex_enabled: boolean;
  deezer_enabled: boolean;
  spotify_enabled: boolean;
  youtube_music_enabled: boolean;
  vk_music_enabled?: boolean;
  status_message: string;
  user_profile: UserProfile | null;
  account_state: AccountState;
  server_offline: boolean;
  needs_user_selection: boolean;
  language: string;
  wave_source: string;
  image_proxy?: ImageProxyConfig | null;
  discord_rpc: boolean;
}

export type DiscordStatusFormat =
  | "app"
  | "artist"
  | "title"
  | "artist_title"
  | "title_artist";

export interface DiscordRpcSettings {
  status_format: DiscordStatusFormat;
  show_time: boolean;
  show_artwork: boolean;
  custom_artwork_url: string;
  show_small_icon: boolean;
  show_paused: boolean;
  show_room: boolean;
  show_download_button: boolean;
}

export type AccountState =
  | { kind: "signed_out" }
  | { kind: "restoring" }
  | { kind: "authenticated"; username: string; user_id: string };

export interface CaptchaItem {
  id: number;
  symbol: string;
  x: number;
  y: number;
}

export interface CaptchaChallenge {
  id: string;
  targets: string[];
  items: CaptchaItem[];
  expires_in_secs: number;
  prompt_svg?: string | null;
  board_svg?: string | null;
}

export interface UserInfo {
  id: string;
  username: string;
  created_at_ms: number;
  display_name?: string | null;
  avatar_url?: string | null;
  banner_url?: string | null;
  status?: string | null;
  bio?: string | null;
}

export interface UpdateProfileRequest {
  display_name?: string | null;
  avatar_url?: string | null;
  banner_url?: string | null;
  status?: string | null;
  bio?: string | null;
}

export interface AuthResult {
  user: UserInfo;
  has_local_data: boolean;
}

export interface ActiveSessionInfo {
  id: string;
  device_id?: string | null;
  device_label?: string | null;
  created_at_ms: number;
  last_active_at_ms: number;
  expires_at_ms: number;
  current: boolean;
  legacy?: boolean;
}

export interface RegisterRequest {
  username: string;
  password: string;
  captcha_id?: string;
  captcha_clicks?: number[];
  installation_id?: string;
}

export interface LoginRequest {
  username: string;
  password: string;
  captcha_id?: string;
  captcha_clicks?: number[];
  installation_id?: string;
}

export interface UserProfile {
  id: string;
  display_name: string;
  created_at_ms: number;
  updated_at_ms: number;
  format_version: number;
}

export interface SearchOutcome {
  tracks: TrackRef[];
  failures: string[];
}

export interface ProgressPayload {
  status: PlaybackStatus;
  position_ms: number;
  buffered_ms: number;
  duration_ms: number;
}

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

export type CollectionKind = "playlist" | "album" | "artist";

export interface CollectionItem {
  kind: CollectionKind;
  provider: ProviderKind;
  id: string;
  title: string;
  subtitle: string;
  artwork_url: string | null;
  web_url: string;
  track_count: number;
}

export interface ExternalLink {
  name: string;
  url: string;
}

export interface FollowedArtist {
  id: string;
  provider: ProviderKind;
  name: string;
  avatar_url: string | null;
  header_image_url?: string | null;
  monthly_listeners?: number | null;
  verified: boolean;
  added_at_ms: number;
}

export interface ArtistProfile {
  name: string;
  avatar_url: string | null;
  popular_tracks: TrackRef[];
  releases: CollectionItem[];
  header_image_url?: string | null;
  monthly_listeners?: number | null;
  verified?: boolean;
  biography?: string | null;
  external_links?: ExternalLink[];
}

export interface GeniusArtistInfo {
  name: string;
  header_image_url?: string | null;
  headerImageUrl?: string | null;
  avatar_url?: string | null;
  avatarUrl?: string | null;
  biography?: string | null;
  biography_dom?: Record<string, unknown> | unknown[] | null;
  biographyDom?: Record<string, unknown> | unknown[] | null;
  social_links?: Array<{ name: string; url: string }>;
  socialLinks?: Array<{ name: string; url: string }>;
}

export interface MixItem {
  id: number;
  pillColor: string;
  pillTextColor: string;
  title: string;
  artist: string;
  relatedArtists: string[];
  coverUrl: string | null;
  tracks: TrackRef[];
}

export interface ExploreContent {
  artists: CollectionItem[];
  albums: CollectionItem[];
}

export interface QueueContext {
  current_track: TrackRef | null;
  recent_played: TrackRef[];
  remaining_queue: TrackRef[];
  session_played_keys: string[];
  feedback_skips: string[];
  feedback_likes: string[];
}

export interface SmartShuffleResult {
  interleaved_queue: TrackRef[];
  injected_track_keys: string[];
}

export interface DownloadBatchResult {
  downloaded: number;
  skipped: number;
  failed: number;
  total: number;
}

export interface TrackTime {
  key: string;
  timestamp_ms: number;
}

export interface CloudSyncResult {
  tracks_count: number;
  playlists_count: number;
}

export interface StorageStats {
  tracks_bytes: number;
  tracks_count: number;
  covers_bytes: number;
  lyrics_bytes: number;
  total_bytes: number;
}

export interface SyncedUserSettings {
  schema_version?: number;
  language?: string;
  theme?: string;
  customization?: unknown;
  user_presets?: unknown;
  font?: string;
  recommendation_providers?: string;
  include_playlists_in_recommendations?: boolean;
  excluded_recommendation_playlist_ids?: string[];
  auto_similar?: boolean;
  audio_agc?: boolean;
  autoplay_last?: boolean;
  crossfade_enabled?: boolean;
  crossfade_sec?: number;
  history_limit?: number;
}

export interface UserSettingsResponse {
  settings: SyncedUserSettings | null;
  version: number;
  updated_at_ms: number;
}

export interface SaveUserSettingsRequest {
  settings: SyncedUserSettings;
  expected_version: number;
}

export interface SaveUserSettingsResponse {
  version: number;
  updated_at_ms: number;
}

export interface ServerWaveChunkResponse {
  session_id: string;
  tracks: TrackRef[];
  has_more: boolean;
  taste_profile_ready: boolean;
}

export type TastePreference = "more" | "medium" | "less" | "none";

export interface TasteArtistSummary {
  artist_norm: string;
  display_name: string;
  artwork_url?: string | null;
  score: number;
}

export interface TasteClusterInfo {
  cluster_id: string;
  percentage: number;
  preference: TastePreference;
  artists: TasteArtistSummary[];
}

export interface UserTasteResponse {
  clusters: TasteClusterInfo[];
  excluded_artists?: string[];
  total_tracks_heard: number;
  total_artists: number;
  taste_profile_ready: boolean;
}

export interface ExcludeTrackResponse {
  canonical_key: string;
  artist_norm: string;
  artist_auto_suppressed: boolean;
  excluded_count_for_artist: number;
}

export interface ExcludeArtistResponse {
  artist_norm: string;
  excluded: boolean;
}

export interface StatTrackItem {
  track: TrackRef;
  play_count: number;
  total_played_ms: number;
}

export interface StatArtistItem {
  artist_norm: string;
  display_name: string;
  artwork_url?: string | null;
  play_count: number;
  total_played_ms: number;
}

export interface StatRecentItem {
  track: TrackRef;
  played_at_ms: number;
}

export interface UserStatsResponse {
  period: string;
  total_listened_ms: number;
  top_tracks: StatTrackItem[];
  top_artists: StatArtistItem[];
  recent_tracks: StatRecentItem[];
}

export interface CommunityUser {
  id: string;
  username: string;
  display_name?: string | null;
  avatar_url?: string | null;
  status?: string | null;
  online: boolean;
  current_track?: TrackRef | null;
  current_room_id?: string | null;
}

export interface FriendItem {
  user: CommunityUser;
  since_ms: number;
}

export interface FriendRequestItem {
  user: CommunityUser;
  direction: "incoming" | "outgoing" | string;
  created_at_ms: number;
}

export interface ListenerEntry {
  rank: number;
  user: CommunityUser;
  play_count: number;
  total_played_ms: number;
}

export interface ListenersLeaderboard {
  all_time: ListenerEntry[];
  monthly: ListenerEntry[];
  my_all_time?: ListenerEntry | null;
  my_monthly?: ListenerEntry | null;
}

export interface CommunityUserProfileResponse {
  user: CommunityUser;
  created_at_ms: number;
  bio?: string | null;
  banner_url?: string | null;
  friendship_status: "self" | "friends" | "incoming" | "outgoing" | "none" | string;
  friends_count: number;
  all_time_rank?: number | null;
  all_time_plays: number;
  all_time_played_ms: number;
  monthly_rank?: number | null;
  monthly_plays: number;
  monthly_played_ms: number;
  stats: UserStatsResponse;
}

export interface RoomMemberInfo {
  user: CommunityUser;
  role: "host" | "co_host" | "guest" | string;
  joined_at_ms: number;
}

export interface RoomPlaybackState {
  track?: TrackRef | null;
  is_playing: boolean;
  anchor_pos_ms: number;
  anchor_server_ts_ms: number;
  seq: number;
  queue?: TrackRef[];
  queue_index?: number | null;
  controller_user_id?: string | null;
}

export interface RoomTrackSuggestion {
  id: string;
  room_id: string;
  track: TrackRef;
  tracks?: TrackRef[];
  collection_title?: string | null;
  suggested_by: CommunityUser;
  status: "pending" | "approved" | "rejected" | string;
  created_at_ms: number;
}

export interface RoomChatMessage {
  id: string;
  room_id: string;
  user?: CommunityUser | null;
  kind: "text" | "system" | "suggestion" | string;
  text: string;
  suggestion?: RoomTrackSuggestion | null;
  created_at_ms: number;
}

export interface RoomSummary {
  id: string;
  code: string;
  title: string;
  owner: CommunityUser;
  is_private: boolean;
  max_members: number;
  member_count: number;
  members_preview: CommunityUser[];
  current_track?: TrackRef | null;
  created_at_ms: number;
}

export interface RoomDetail {
  summary: RoomSummary;
  members: RoomMemberInfo[];
  playback: RoomPlaybackState;
  messages: RoomChatMessage[];
  suggestions: RoomTrackSuggestion[];
}

export interface CommunityOverviewResponse {
  me?: CommunityUser | null;
  friends: FriendItem[];
  incoming_requests: FriendRequestItem[];
  outgoing_requests: FriendRequestItem[];
  my_room?: RoomDetail | null;
  public_rooms: RoomSummary[];
  listeners: ListenersLeaderboard;
}

export interface CommunityUsersSearchResponse {
  users: CommunityUser[];
}

export interface RoomResponse {
  room: RoomDetail;
  server_ts_ms: number;
}

export interface RoomCurrentState {
  room: RoomDetail | null;
  clock_offset_ms: number;
}

export interface PlaybackCollectionContext {
  playlist_id?: string | null;
  playlist_url?: string | null;
  title?: string | null;
  author?: string | null;
  cover_url?: string | null;
  is_album: boolean;
}

export interface PlatformChartTrack {
  rank: number;
  rank_delta?: number | null;
  track: TrackRef;
  play_count: number;
  unique_listeners: number;
}

export interface PlatformChartArtist {
  rank: number;
  rank_delta?: number | null;
  artist_norm: string;
  name: string;
  provider?: ProviderKind | null;
  artist_id?: string | null;
  avatar_url?: string | null;
  play_count: number;
  unique_listeners: number;
}

export interface PlatformChartAlbum {
  rank: number;
  rank_delta?: number | null;
  album_key: string;
  title: string;
  artist_name: string;
  provider?: ProviderKind | null;
  artwork_url?: string | null;
  album_url?: string | null;
  play_count: number;
  unique_listeners: number;
}

export interface PlatformChartPlaylist {
  rank: number;
  rank_delta?: number | null;
  kind: "vessel" | "external" | string;
  id: string;
  title: string;
  author_name?: string | null;
  provider?: ProviderKind | null;
  source_url?: string | null;
  cover_url?: string | null;
  mosaic_artworks?: string[];
  track_count: number;
  play_count: number;
  unique_listeners: number;
}

export interface PlatformChartsResponse {
  tracks: PlatformChartTrack[];
  playlists: PlatformChartPlaylist[];
  artists: PlatformChartArtist[];
  albums: PlatformChartAlbum[];
  updated_at_ms: number;
}

export interface PublicPlaylistResponse {
  playlist: Playlist;
  author_name?: string | null;
  author_username?: string | null;
  author_id?: string | null;
}
