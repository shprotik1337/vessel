// AUTO-GENERATED from `crates/vessel-protocol` via `ts-rs` — DO NOT EDIT MANUALLY.
// Regenerate with:
//   $env:VESSEL_UPDATE_TS='1'; cargo test --locked -p vessel-protocol --features ts-bindings generated_ts_contracts_are_up_to_date

export type CanonicalProviderKind = "soundcloud" | "yandex_music" | "deezer" | "spotify" | "youtube_music" | "vk_music" | "local";

export type ProviderKind = CanonicalProviderKind | "you_tube_music";

export type PlaybackStatus = "playing" | "paused" | "buffering" | "stopped" | "error";

export type PlaybackCapability = { "kind": "full" } | { "kind": "preview", seconds: number, } | { "kind": "unavailable", reason: string, };

export type RepeatMode = "off" | "all" | "one";

export type TrackOrigin = "original" | "smart_shuffle" | "autoplay" | "my_wave";

export type TrackRef = { provider: ProviderKind, id: string, title: string, artists: Array<string>, duration_ms: number | null, artwork_url: string | null, web_url: string, capability: PlaybackCapability, genres: Array<string>, explicit: boolean, drm: boolean, 
/**
 * Международный стандартный код записи (ISRC) — главный ключ матчинга.
 */
isrc?: string | null, 
/**
 * Происхождение трека в очереди воспроизведения
 */
origin: TrackOrigin, 
/**
 * Ссылка на альбом/релиз
 */
album_url?: string | null, 
/**
 * Название альбома/релиза
 */
album_title?: string | null, 
/**
 * Платформенные идентификаторы артистов (выровнены по индексам `artists`).
 * `None` на позиции `i` означает отсутствие ID для `artists[i]`.
 */
artist_ids: Array<string | null> | undefined, 
/**
 * Количество прослушиваний трека на исходной платформе (если платформа отдаёт точное число).
 */
play_count?: number | null, };

export type FollowedArtist = { id: string, provider: ProviderKind, name: string, avatar_url: string | null, header_image_url?: string | null, monthly_listeners?: number | null, verified: boolean, added_at_ms: number, };

export type Playlist = { id: string, title: string, description: string, source_url: string | null, cover_url: string | null, tracks: Array<TrackRef>, created_at_ms: number, updated_at_ms: number, is_album: boolean, artist_name?: string | null, author_url?: string | null, 
/**
 * Публичный плейлист: разрешён к участию в глобальных чартах Vessel и просмотру по ID.
 * По умолчанию `true` при создании (`Playlist::new`) и при импорте безопасных публичных
 * плейлистов; `false` для приватных импортированных плейлистов или при ручном отключении.
 */
is_public: boolean, };

export type PlayerState = { status: PlaybackStatus, position_ms: number, buffered_ms: number, duration_ms: number, volume_percent: number, shuffle: boolean, repeat: RepeatMode, };

export type HistoryEntry = { track: TrackRef, played_at_ms: number, completed: boolean, skipped: boolean, };

export type AccountState = { "kind": "signed_out" } | { "kind": "restoring" } | { "kind": "authenticated", username: string, user_id: string, };

export type UserProfile = { id: string, display_name: string, created_at_ms: number, updated_at_ms: number, format_version: number, };

export type DiscordStatusFormat = "artist" | "title" | "artist_title" | "title_artist" | "app";

export type DiscordRpcSettings = { status_format: DiscordStatusFormat, show_time: boolean, show_artwork: boolean, custom_artwork_url: string, show_small_icon: boolean, show_paused: boolean, show_room: boolean, show_download_button: boolean, };

export type ImageProxyConfig = { server_url: string, routed_providers: Array<string>, };

export type ProviderStatus = { kind: string, label: string, connected: boolean, has_credentials: boolean, enabled: boolean, guest: boolean, origin: string, };

export type FullState = { seq: number, player: PlayerState, queue: Array<TrackRef>, queue_index: number | null, now_playing: TrackRef | null, library: Array<TrackRef>, playlists: Array<Playlist>, history: Array<HistoryEntry>, providers: Array<ProviderStatus>, volume_percent: number, soundcloud_enabled: boolean, yandex_enabled: boolean, deezer_enabled: boolean, spotify_enabled: boolean, youtube_music_enabled: boolean, vk_music_enabled: boolean, status_message: string, user_profile: UserProfile | null, account_state: AccountState, server_offline: boolean, needs_user_selection: boolean, language: string, wave_source: string, image_proxy: ImageProxyConfig | null, discord_rpc: boolean, };

export type StatePlaybackSlice = { seq: number, player: PlayerState, now_playing: TrackRef | null, volume_percent: number, status_message: string, };

export type StateQueueSlice = { seq: number, queue: Array<TrackRef>, queue_index: number | null, };

export type StateLibrarySlice = { seq: number, library: Array<TrackRef>, };

export type StateHistorySlice = { seq: number, history: Array<HistoryEntry>, };

export type StatePlaylistsSlice = { seq: number, playlists: Array<Playlist>, };

export type StateSessionSlice = { seq: number, providers: Array<ProviderStatus>, soundcloud_enabled: boolean, yandex_enabled: boolean, deezer_enabled: boolean, spotify_enabled: boolean, youtube_music_enabled: boolean, vk_music_enabled: boolean, user_profile: UserProfile | null, account_state: AccountState, server_offline: boolean, needs_user_selection: boolean, language: string, wave_source: string, image_proxy: ImageProxyConfig | null, discord_rpc: boolean, };

export type SearchOutcome = { tracks: Array<TrackRef>, failures: Array<string>, };

export type ProgressPayload = { status: PlaybackStatus, position_ms: number, buffered_ms: number, duration_ms: number, };

export type AuthResult = { user: UserInfo, has_local_data: boolean, };

export type CloudSyncResult = { tracks_count: number, playlists_count: number, };

export type StorageStats = { tracks_bytes: number, tracks_count: number, covers_bytes: number, lyrics_bytes: number, total_bytes: number, };

export type TrackTime = { key: string, timestamp_ms: number, };

export type LikesImportProgressPayload = { provider: string, target: string, loaded: number, synced: number, done: boolean, };

export type CacheProgressPayload = { completed: number, total: number, title: string, downloaded: number, skipped: number, failed: number, };

export type DownloadBatchResult = { downloaded: number, skipped: number, failed: number, total: number, };

export type RoomCurrentState = { room: RoomDetail | null, clock_offset_ms: number, };

export type SavedCustomFileInfo = { url: string, name: string, kind: string, };

export type UpdateProgressPayload = { downloaded: number, total: number | null, percent: number | null, stage: string, };

export type VerifiedUpdateInfo = { has_update: boolean, current_version: string, latest_version: string, release_name: string, release_notes: string, release_url: string, published_at: string, download_url: string, installer_name: string, installer_size: number, signature_verified: boolean, installer_sha256: string, };

export type EqualizerBandDto = { frequency: number, gainDb: number, q: number, };

export type GlobalHotkey = { id: string, ctrl: boolean, alt: boolean, shift: boolean, code: string, repeat: boolean, };

export type ResolvedArtistTarget = { provider: ProviderKind, id: string, };

export type ResolvedArtistProfile = { profile: ArtistProfile, target: ResolvedArtistTarget | null, fallback_tracks: Array<TrackRef> | null, };

export type MixItem = { id: number, pillColor: string, pillTextColor: string, title: string, artist: string, relatedArtists: Array<string>, coverUrl: string | null, tracks: Array<TrackRef>, };

export type ExploreContent = { artists: Array<CollectionItem>, albums: Array<CollectionItem>, };

export type QueueContext = { current_track: TrackRef | null, recent_played: Array<TrackRef>, remaining_queue: Array<TrackRef>, session_played_keys: Array<string>, feedback_skips: Array<string>, feedback_likes: Array<string>, };

export type SmartShuffleResult = { interleaved_queue: Array<TrackRef>, injected_track_keys: Array<string>, };

export type UserRole = "user" | "moderator" | "admin" | "unknown";

export type SubscriptionStatus = "active" | "trialing" | "past_due" | "canceled" | "expired" | "revoked" | "unknown";

export type CosmeticEntitlements = { badge?: string | null, 
/**
 * Подсветка бейджа подписки (доступна в Vessel+ и Елисей Pro).
 */
badge_glow: boolean, 
/**
 * Подсветка никнейма в профиле и комнатах.
 */
nick_glow: boolean, custom_profile_theme: boolean, animated_avatar: boolean, animated_banner: boolean, custom_status_emoji: boolean, 
/**
 * Отправка треков на оценку куратору @smokedope (Елисей Pro, скоро).
 */
smokedope_track_review: boolean, 
/**
 * Фановые перки поддержки автора (Елисей Pro).
 */
fun_perks: boolean, extra: Record<string, unknown> | undefined, };

export type PlanFeatures = { 
/**
 * Включена ли жёсткая проверка лимитов (false до запуска платёжного шлюза).
 */
paywall_enforced: boolean, max_room_members: number, max_saved_presets: number, max_liked_tracks: number, max_playlists: number, max_playlist_tracks: number, max_usernames: number, max_showcase_items: number, profile_links_limit: number, custom_discord_rpc: boolean, premium_themes: boolean, cosmetics: CosmeticEntitlements, };

export type PlanInfo = { code: string, name: string, active: boolean, sort_order: number, features: PlanFeatures, };

export type PlansListResponse = { plans: Array<PlanInfo>, };

export type AccountEntitlements = { user_id: string, role: UserRole, plan_code: string, plan_name: string, status: SubscriptionStatus, is_paid: boolean, provider?: string | null, current_period_end_ms?: number | null, features: PlanFeatures, };

export type BillingStatusResponse = { platega_enabled: boolean, methods: Array<string>, };

export type BillingCheckoutRequest = { plan_code: string, period: string, payment_method: string, email: string, gift_username?: string | null, };

export type BillingCheckoutResponse = { order_id: string, payment_url: string, amount_rub: number, status: string, };

export type BillingOrderStatusResponse = { order_id: string, status: string, plan_code: string, period_code: string, amount_rub: number, is_gift: boolean, confirmed_at_ms?: number | null, };

export type CollectionKind = "playlist" | "album" | "artist";

export type CollectionItem = { kind: CollectionKind, provider: ProviderKind, id: string, title: string, subtitle: string, artwork_url: string | null, web_url: string, track_count: number, };

export type ExternalLink = { name: string, url: string, };

export type ArtistProfile = { name: string, avatar_url: string | null, popular_tracks: Array<TrackRef>, releases: Array<CollectionItem>, header_image_url?: string | null, monthly_listeners?: number | null, followers?: number | null, verified: boolean, biography?: string | null, external_links: Array<ExternalLink>, };

export type ServerCapabilities = { 
/**
 * Сервер обрабатывает запросы к провайдерам.
 */
processing: boolean, 
/**
 * Полный Vessel Server: хранит пользователей (users/*).
 */
user_storage: boolean, 
/**
 * Сервер умеет транзитом отдавать аудио (`/api/v1/s/{token}`).
 */
playback_relay: boolean, };

export type ServerInfo = { name: string, version: string, api_version: string, 
/**
 * Минимальная версия клиента (SemVer, например `1.9.0`), поддерживаемая сервером.
 */
min_client_version?: string | null, capabilities: ServerCapabilities, 
/**
 * Сегменты провайдеров, доступных на этом сервере прямо сейчас.
 */
providers: Array<string>, 
/**
 * Сегменты провайдеров с активными проверенными гостевыми аккаунтами на сервере.
 */
guest_providers: Array<string>, };

export type ServerCompatibility = { "kind": "compatible" } | { "kind": "unsupported_api_version", server_api_version: string, expected_api_version: string, } | { "kind": "client_update_required", min_client_version: string, current_version: string, };

export type CaptchaItem = { id: number, symbol: string, x: number, y: number, };

export type CaptchaChallenge = { id: string, targets: Array<string>, items: Array<CaptchaItem>, expires_in_secs: number, prompt_svg?: string | null, board_svg?: string | null, };

export type RegisterRequest = { username: string, password: string, captcha_id: string, captcha_clicks: Array<number>, installation_id?: string | null, device_label?: string | null, 
/**
 * Клиенты v1.8.0+ передают `Some("v2")` для получения пары `access_token` + `refresh_token`.
 * Старые клиенты поле не шлют и получают обратно-совместимую 30-дневную сессию.
 */
token_mode?: string | null, };

export type LoginRequest = { username: string, password: string, captcha_id?: string | null, captcha_clicks?: Array<number> | null, installation_id?: string | null, device_label?: string | null, token_mode?: string | null, };

export type GeniusSocialLink = { name: string, url: string, };

export type GeniusArtistResponse = { name: string, header_image_url?: string | null, avatar_url?: string | null, biography?: string | null, biography_dom?: Record<string, unknown> | unknown[] | null, social_links: Array<GeniusSocialLink>, };

export type ProfileStyle = { accent_color?: string | null, banner_pos_x: number, banner_pos_y: number, banner_zoom: number, banner_blur: number, banner_dim: number, background_mode: string, background_url?: string | null, background_color?: string | null, background_blur: number, background_dim: number, layout: string, name_font: string, name_effect: string, };

export type ProfileLink = { kind: string, label: string, url: string, };

export type ProfileShowcaseItem = { kind: string, id: string, provider?: string | null, title: string, subtitle?: string | null, artwork_url?: string | null, web_url?: string | null, };

export type ProfileMediaUploadResponse = { url: string, media_id: string, mime: string, animated: boolean, };

export type ProfilePrivacySettings = { 
/**
 * "everyone" | "friends" | "nobody"
 */
online_status: string, 
/**
 * Статус и текущий трек: "everyone" | "friends" | "nobody"
 */
activity: string, 
/**
 * Количество друзей: "everyone" | "friends" | "nobody"
 */
friends_count: string, 
/**
 * Статистика прослушиваний профиля: "everyone" | "friends" | "nobody"
 */
profile_stats: string, 
/**
 * Дата регистрации / стаж: "everyone" | "friends" | "nobody"
 */
activity_dates: string, 
/**
 * Кто может отправлять заявки в друзья: "everyone" | "friends_of_friends" | "nobody"
 */
friend_requests: string, 
/**
 * Музыкальная витрина и любимые артисты: "everyone" | "friends" | "nobody"
 */
showcase: string, };

export type UserInfo = { id: string, username: string, created_at_ms: number, display_name?: string | null, avatar_url?: string | null, banner_url?: string | null, status?: string | null, bio?: string | null, profile_style?: ProfileStyle | null, profile_links?: Array<ProfileLink> | null, profile_showcase?: Array<ProfileShowcaseItem> | null, favorite_artists?: Array<ProfileShowcaseItem> | null, };

export type UpdateProfileRequest = { display_name?: string | null, avatar_url?: string | null, banner_url?: string | null, status?: string | null, bio?: string | null, profile_style?: ProfileStyle | null, profile_links?: Array<ProfileLink> | null, profile_showcase?: Array<ProfileShowcaseItem> | null, favorite_artists?: Array<ProfileShowcaseItem> | null, };

export type ActiveSessionInfo = { id: string, device_id?: string | null, device_label?: string | null, created_at_ms: number, last_active_at_ms: number, expires_at_ms: number, current: boolean, legacy: boolean, };

export type SyncedUserSettings = { schema_version: number, language?: string, theme?: string, customization?: unknown, user_presets?: unknown, font?: string, recommendation_providers?: string, include_playlists_in_recommendations?: boolean, excluded_recommendation_playlist_ids?: Array<string>, auto_similar?: boolean, audio_agc?: boolean, autoplay_last?: boolean, crossfade_enabled?: boolean, crossfade_sec?: number, history_limit?: number, };

export type UserSettingsResponse = { settings: SyncedUserSettings | null, version: number, updated_at_ms: number, };

export type SaveUserSettingsRequest = { settings: SyncedUserSettings, expected_version: number, };

export type SaveUserSettingsResponse = { version: number, updated_at_ms: number, };

export type PlaybackCollectionContext = { playlist_id?: string | null, playlist_url?: string | null, title?: string | null, author?: string | null, cover_url?: string | null, is_album: boolean, };

export type ServerWaveChunkResponse = { session_id: string, tracks: Array<TrackRef>, has_more: boolean, taste_profile_ready: boolean, impression_ids: Array<string>, };

export type TastePreference = "more" | "medium" | "less" | "none";

export type TasteArtistSummary = { artist_norm: string, display_name: string, artwork_url?: string | null, score: number, };

export type TasteClusterInfo = { cluster_id: string, percentage: number, preference: TastePreference, artists: Array<TasteArtistSummary>, };

export type TasteSubgenreInfo = { genre_id: string, title_ru: string, title_en: string, percentage: number, play_count: number, like_count: number, distinct_artists: number, preference: TastePreference, artists: Array<TasteArtistSummary>, };

export type TasteMacroGenreGroup = { macro_genre: string, title_ru: string, title_en: string, percentage: number, subgenres: Array<TasteSubgenreInfo>, artists: Array<TasteArtistSummary>, };

export type WaveStyleOption = { style_id: string, title_ru: string, title_en: string, percentage: number, is_subgenre: boolean, };

export type UserTasteResponse = { clusters: Array<TasteClusterInfo>, genres: Array<TasteMacroGenreGroup>, wave_styles: Array<WaveStyleOption>, excluded_artists: Array<string>, total_tracks_heard: number, total_artists: number, taste_profile_ready: boolean, };

export type ExcludeTrackResponse = { canonical_key: string, artist_norm: string, artist_auto_suppressed: boolean, excluded_count_for_artist: number, };

export type ExcludeArtistResponse = { artist_norm: string, excluded: boolean, };

export type StatTrackItem = { track: TrackRef, play_count: number, total_played_ms: number, };

export type StatArtistItem = { artist_norm: string, display_name: string, artwork_url?: string | null, play_count: number, total_played_ms: number, };

export type StatRecentItem = { track: TrackRef, played_at_ms: number, };

export type UserStatsResponse = { period: string, total_listened_ms: number, top_tracks: Array<StatTrackItem>, top_artists: Array<StatArtistItem>, recent_tracks: Array<StatRecentItem>, };

export type PlatformChartTrack = { rank: number, rank_delta?: number | null, track: TrackRef, play_count: number, unique_listeners: number, };

export type PlatformChartArtist = { rank: number, rank_delta?: number | null, artist_norm: string, name: string, provider?: ProviderKind | null, artist_id?: string | null, avatar_url?: string | null, play_count: number, unique_listeners: number, };

export type PlatformChartAlbum = { rank: number, rank_delta?: number | null, album_key: string, title: string, artist_name: string, provider?: ProviderKind | null, artwork_url?: string | null, album_url?: string | null, play_count: number, unique_listeners: number, };

export type PlatformChartPlaylist = { rank: number, rank_delta?: number | null, 
/**
 * "vessel" | "external"
 */
kind: string, 
/**
 * UUID (для kind == "vessel") или канонический ключ URL (для kind == "external")
 */
id: string, title: string, author_name?: string | null, author_url?: string | null, author_id?: string | null, provider?: ProviderKind | null, source_url?: string | null, cover_url?: string | null, mosaic_artworks: Array<string>, track_count: number, play_count: number, unique_listeners: number, };

export type PlatformChartsResponse = { tracks: Array<PlatformChartTrack>, playlists: Array<PlatformChartPlaylist>, artists: Array<PlatformChartArtist>, albums: Array<PlatformChartAlbum>, updated_at_ms: number, };

export type PublicPlaylistResponse = { playlist: Playlist, author_name?: string | null, author_username?: string | null, author_id?: string | null, };

export type CommunityUser = { id: string, username: string, display_name?: string | null, avatar_url?: string | null, status?: string | null, online: boolean, current_track?: TrackRef | null, current_room_id?: string | null, 
/**
 * Активный косметический бейдж подписки (`"plus"`, `"elisey_pro"`, `"pro"`).
 */
plan_badge?: string | null, 
/**
 * Компактный стиль ника пользователя для отображения в Слушателях, Друзьях и Комнатах.
 */
nick_color?: string | null, name_font?: string | null, name_effect?: string | null, };

export type FriendItem = { user: CommunityUser, since_ms: number, };

export type FriendRequestItem = { user: CommunityUser, 
/**
 * "incoming" | "outgoing"
 */
direction: string, created_at_ms: number, };

export type ListenerEntry = { rank: number, user: CommunityUser, play_count: number, total_played_ms: number, };

export type ListenersLeaderboard = { all_time: Array<ListenerEntry>, monthly: Array<ListenerEntry>, my_all_time?: ListenerEntry | null, my_monthly?: ListenerEntry | null, };

export type CommunityUserProfileResponse = { user: CommunityUser, created_at_ms: number, bio?: string | null, banner_url?: string | null, profile_style?: ProfileStyle | null, profile_links?: Array<ProfileLink> | null, profile_showcase?: Array<ProfileShowcaseItem> | null, favorite_artists?: Array<ProfileShowcaseItem> | null, 
/**
 * "self" | "friends" | "incoming" | "outgoing" | "none"
 */
friendship_status: string, friends_count: number, friends_count_visible: boolean, stats_visible: boolean, can_send_friend_request: boolean, all_time_rank?: number | null, all_time_plays: number, all_time_played_ms: number, monthly_rank?: number | null, monthly_plays: number, monthly_played_ms: number, stats: UserStatsResponse, };

export type RoomMemberInfo = { user: CommunityUser, 
/**
 * "host" | "co_host" | "guest"
 */
role: string, joined_at_ms: number, };

export type RoomPlaybackState = { track?: TrackRef | null, is_playing: boolean, anchor_pos_ms: number, anchor_server_ts_ms: number, seq: number, queue: Array<TrackRef>, queue_index?: number | null, 
/**
 * ID участника (`host` или `co_host`), который последним обновил воспроизведение/очередь.
 */
controller_user_id?: string | null, };

export type RoomTrackSuggestion = { id: string, room_id: string, track: TrackRef, 
/**
 * Для предложения альбома/плейлиста: список треков (если пуст — обычный одиночный трек `track`).
 */
tracks: Array<TrackRef>, 
/**
 * Название предложенного альбома/плейлиста.
 */
collection_title?: string | null, suggested_by: CommunityUser, 
/**
 * "pending" | "approved" | "rejected"
 */
status: string, created_at_ms: number, };

export type RoomChatMessage = { id: string, room_id: string, user?: CommunityUser | null, 
/**
 * "text" | "system" | "suggestion"
 */
kind: string, text: string, suggestion?: RoomTrackSuggestion | null, created_at_ms: number, };

export type RoomSummary = { id: string, code: string, title: string, owner: CommunityUser, is_private: boolean, max_members: number, member_count: number, members_preview: Array<CommunityUser>, current_track?: TrackRef | null, created_at_ms: number, };

export type RoomDetail = { summary: RoomSummary, members: Array<RoomMemberInfo>, playback: RoomPlaybackState, messages: Array<RoomChatMessage>, suggestions: Array<RoomTrackSuggestion>, };

export type CommunityOverviewResponse = { me?: CommunityUser | null, friends: Array<FriendItem>, incoming_requests: Array<FriendRequestItem>, outgoing_requests: Array<FriendRequestItem>, my_room?: RoomDetail | null, public_rooms: Array<RoomSummary>, listeners: ListenersLeaderboard, };

export type CommunityUsersSearchResponse = { users: Array<CommunityUser>, };

export type RoomResponse = { room: RoomDetail, server_ts_ms: number, };

export type RoomWsServerMsg = { "type": "pong", client_ts_ms: number, server_ts_ms: number, } | { "type": "room_snapshot", room: RoomDetail, server_ts_ms: number, } | { "type": "playback_updated", playback: RoomPlaybackState, server_ts_ms: number, reason: string, } | { "type": "members_updated", members: Array<RoomMemberInfo>, member_count: number, } | { "type": "chat_message", message: RoomChatMessage, } | { "type": "suggestions_updated", suggestions: Array<RoomTrackSuggestion>, } | { "type": "play_approved_track", track: TrackRef, tracks: Array<TrackRef>, play_immediately: boolean, approved_by_user_id?: string | null, } | { "type": "room_closed", room_id: string, reason: string, } | { "type": "kicked", room_id: string, reason: string, } | { "type": "error", detail: string, } | { "type": "unknown" };

export type CommunityWsServerMsg = { "type": "community_updated", kind: string, } | { "type": "entitlements_updated", entitlements: AccountEntitlements, } | { "type": "unknown" };

export type WorkshopKind = "preset" | "wallpaper" | "equalizer" | "unknown";

export type WorkshopSort = "popular" | "newest" | "downloads";

export type WorkshopItem = { id: string, kind: WorkshopKind, title: string, description: string, tags: Array<string>, author_id: string, author_username: string, author_display_name?: string | null, author_avatar_url?: string | null, preview_media_ids: Array<string>, wallpaper_media_id?: string | null, payload: Record<string, unknown>, downloads_count: number, installed: boolean, is_owner: boolean, created_at_ms: number, updated_at_ms: number, };

export type WorkshopListResponse = { items: Array<WorkshopItem>, total: number, has_more: boolean, };

export type WorkshopPublishRequest = { kind: WorkshopKind, title: string, description: string, tags: Array<string>, payload: Record<string, unknown>, preview_data_urls: Array<string>, wallpaper_data_url?: string | null, 
/**
 * Дополнительные растровые ассеты пресета (`custom_art`, `cursor`, `thumb`).
 */
extra_media_data_urls: Record<string, string> | undefined, };

export type WorkshopInstallResponse = { item_id: string, installed: boolean, downloads_count: number, };

export type WrappedGenreItem = { id: string, label: string, share_percent: number, sample_track?: TrackRef | null, };

export type WrappedTrackItem = { rank: number, track: TrackRef, play_count: number, total_played_ms: number, max_plays_in_day: number, max_streak_days: number, first_played_ms?: number | null, };

export type WrappedAlbumItem = { rank: number, title: string, artist_name: string, artwork_url?: string | null, album_url?: string | null, play_count: number, total_played_ms: number, sample_track?: TrackRef | null, };

export type WrappedArtistItem = { rank: number, artist_norm: string, display_name: string, artwork_url?: string | null, play_count: number, total_played_ms: number, 
/**
 * Топ % фанатов этого артиста среди слушателей Vessel (например, 0.5 или 5.0).
 */
top_fan_percent?: number | null, 
/**
 * 1-based ранг пользователя среди слушателей этого артиста в Vessel.
 */
global_fan_rank?: number | null, sample_track?: TrackRef | null, };

export type WrappedResponse = { year: number, eligible: boolean, total_listened_ms: number, total_plays: number, unique_tracks: number, unique_artists: number, listener_top_percent?: number | null, outplayed_listeners?: number | null, period_start_ms?: number | null, period_end_ms?: number | null, top_genres: Array<WrappedGenreItem>, top_tracks: Array<WrappedTrackItem>, top_albums: Array<WrappedAlbumItem>, top_artists: Array<WrappedArtistItem>, };

export type ResolveTrackUrlRequest = { url: string, };

export type ResolveTrackResponse = { track: TrackRef, };

export type PublicShareTrackResponse = { provider: ProviderKind, id: string, title: string, artists: Array<string>, artwork_url?: string | null, album_title?: string | null, duration_ms?: number | null, };

export type PublicShareArtistResponse = { provider: ProviderKind, id: string, name: string, avatar_url?: string | null, monthly_listeners?: number | null, followers?: number | null, verified: boolean, };

export type BugReportRequest = { platform: string, app_version: string, summary: string, details: string, log_tail: string, };

export type BugReportResponse = { report_id: string, accepted: boolean, };
