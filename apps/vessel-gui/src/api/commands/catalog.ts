import { invokeCommand } from "../invoke";
import type {
  ArtistProfile,
  CollectionItem,
  ExploreContent,
  GeniusArtistInfo,
  MixItem,
  QueueContext,
  SearchOutcome,
  SmartShuffleResult,
  ServerWaveChunkResponse,
  TastePreference,
  TrackRef,
  ExcludeArtistResponse,
  ExcludeTrackResponse,
  PlatformChartsResponse,
  PublicPlaylistResponse,
  ResolvedArtistProfile,
  UserStatsResponse,
  UserTasteResponse,
  WrappedResponse,
  BugReportResponse,
} from "../types";

export async function search(query: string, provider?: string): Promise<SearchOutcome> {
  return invokeCommand<SearchOutcome>("search", { query, provider });
}

export async function searchCollections(
  query: string,
  kind: "playlists" | "albums" | "artists",
  provider?: string,
): Promise<CollectionItem[]> {
  return invokeCommand<CollectionItem[]>("search_collections", { query, kind, provider });
}

export async function resolveArtistProfile(
  artist: string,
  provider?: string | null,
  artistId?: string | null,
): Promise<ResolvedArtistProfile> {
  return invokeCommand<ResolvedArtistProfile>("resolve_artist_profile", {
    artist,
    provider: provider ?? null,
    artistId: artistId ?? null,
  });
}

export async function artistProfile(
  provider: string,
  artistId: string,
): Promise<ArtistProfile> {
  return invokeCommand<ArtistProfile>("artist_profile", { provider, artistId });
}

export async function artistAllTracks(
  provider: string,
  artistId: string,
): Promise<TrackRef[]> {
  return invokeCommand<TrackRef[]>("artist_all_tracks", { provider, artistId });
}

export async function getArtistExtras(name: string): Promise<GeniusArtistInfo | null> {
  return invokeCommand<GeniusArtistInfo | null>("get_artist_extras", { name });
}

export async function fetchWikipediaArtistBio(
  lang: "ru" | "en",
  artistName: string,
): Promise<string | null> {
  return invokeCommand<string | null>("fetch_wikipedia_artist_bio", { lang, artistName });
}

export async function getRelated(
  track: TrackRef,
  limit?: number,
): Promise<TrackRef[]> {
  return invokeCommand<TrackRef[]>("get_related", { track, limit });
}

export async function getWaveRecommendations(
  source: string,
  size?: number,
  playlistId?: string | null,
  providers?: string | null,
): Promise<TrackRef[]> {
  return invokeCommand<TrackRef[]>("get_wave_recommendations", { source, size, playlistId, providers });
}

export async function getWaveSource(): Promise<string> {
  return invokeCommand<string>("get_wave_source");
}

export async function setWaveSource(source: string): Promise<void> {
  return invokeCommand("set_wave_source", { source });
}

export async function getWaveProviders(): Promise<string> {
  return invokeCommand<string>("get_wave_providers");
}

export async function setWaveProviders(providers: string): Promise<void> {
  return invokeCommand("set_wave_providers", { providers });
}

export async function getRecommendationProviders(): Promise<string> {
  return invokeCommand<string>("get_recommendation_providers");
}

export async function setRecommendationProviders(providers: string): Promise<void> {
  return invokeCommand("set_recommendation_providers", { providers });
}

export async function getIncludePlaylistsInRecommendations(): Promise<boolean> {
  return invokeCommand<boolean>("get_include_playlists_in_recommendations");
}

export async function setIncludePlaylistsInRecommendations(enabled: boolean): Promise<void> {
  return invokeCommand("set_include_playlists_in_recommendations", { enabled });
}

export async function getExcludedRecommendationPlaylists(): Promise<string[]> {
  return invokeCommand<string[]>("get_excluded_recommendation_playlists");
}

export async function togglePlaylistTasteExclusion(playlistId: string): Promise<boolean> {
  return invokeCommand<boolean>("toggle_playlist_taste_exclusion", { playlistId });
}

export async function getPersonalMixes(forceRefresh?: boolean, providers?: string): Promise<MixItem[]> {
  return invokeCommand<MixItem[]>("get_personal_mixes", { forceRefresh, providers });
}

export async function getExploreContent(forceRefresh?: boolean, providers?: string): Promise<ExploreContent> {
  return invokeCommand<ExploreContent>("get_explore_content", { forceRefresh, providers });
}

export async function getHomeRecommendations(
  size?: number,
  forceRefresh?: boolean,
  providers?: string,
): Promise<TrackRef[]> {
  return invokeCommand<TrackRef[]>("get_home_recommendations", { size, forceRefresh, providers });
}

export async function getNextAutoplayChunk(
  context: QueueContext,
  size?: number,
  providers?: string,
  extra?: {
    seedTracks?: TrackRef[];
    excludeCanonicalKeys?: string[];
    contextKind?: string | null;
  },
): Promise<TrackRef[]> {
  return invokeCommand<TrackRef[]>("get_next_autoplay_chunk", {
    context,
    size,
    providers,
    seedTracks: extra?.seedTracks ?? null,
    excludeCanonicalKeys: extra?.excludeCanonicalKeys ?? null,
    contextKind: extra?.contextKind ?? null,
  });
}

export async function applySmartShuffle(
  currentQueue: TrackRef[],
  currentIndex: number,
  providers?: string,
  commitQueue?: boolean,
): Promise<SmartShuffleResult> {
  return invokeCommand<SmartShuffleResult>("apply_smart_shuffle", {
    currentQueue,
    currentIndex,
    providers,
    commitQueue,
  });
}

export async function reportNowPlaying(track: TrackRef): Promise<void> {
  return invokeCommand<void>("report_now_playing", { track });
}

export async function getPlatformNowPlaying(): Promise<TrackRef[]> {
  return invokeCommand<TrackRef[]>("get_platform_now_playing");
}

export async function startServerWave(params: {
  mood?: string;
  language?: string;
  styleClusterId?: string | null;
  novelty?: string;
  size?: number;
  providers?: string | null;
  excludeCanonicalKeys?: string[];
}): Promise<ServerWaveChunkResponse> {
  return invokeCommand<ServerWaveChunkResponse>("start_server_wave", {
    mood: params.mood ?? null,
    language: params.language ?? null,
    styleClusterId: params.styleClusterId ?? null,
    novelty: params.novelty ?? null,
    size: params.size ?? null,
    providers: params.providers ?? null,
    excludeCanonicalKeys: params.excludeCanonicalKeys ?? null,
  });
}

export async function nextServerWave(params: {
  sessionId: string;
  size?: number;
  excludeCanonicalKeys?: string[];
}): Promise<ServerWaveChunkResponse> {
  return invokeCommand<ServerWaveChunkResponse>("next_server_wave", {
    sessionId: params.sessionId,
    size: params.size ?? null,
    excludeCanonicalKeys: params.excludeCanonicalKeys ?? null,
  });
}

export async function getUserTaste(): Promise<UserTasteResponse> {
  return invokeCommand<UserTasteResponse>("get_user_taste");
}

export async function setTastePreference(params: {
  clusterId: string;
  preference: TastePreference;
  artistNorms?: string[];
}): Promise<UserTasteResponse> {
  return invokeCommand<UserTasteResponse>("set_taste_preference", {
    clusterId: params.clusterId,
    preference: params.preference,
    artistNorms: params.artistNorms ?? null,
  });
}

export async function setGenrePreference(params: {
  genreId: string;
  preference: TastePreference;
}): Promise<UserTasteResponse> {
  return invokeCommand<UserTasteResponse>("set_genre_preference", {
    genreId: params.genreId,
    preference: params.preference,
  });
}

export async function getUserStats(period?: "week" | "month" | "all"): Promise<UserStatsResponse> {
  return invokeCommand<UserStatsResponse>("get_user_stats", { period: period ?? "month" });
}

export async function getUserWrapped(year?: number): Promise<WrappedResponse> {
  return invokeCommand<WrappedResponse>("get_user_wrapped", { year: year ?? null });
}

export async function resolveTrackUrl(url: string): Promise<TrackRef> {
  return invokeCommand<TrackRef>("resolve_track_url", { url });
}

export async function resolveTrackById(provider: string, trackId: string): Promise<TrackRef> {
  return invokeCommand<TrackRef>("resolve_track_by_id", { provider, trackId });
}

export async function submitBugReport(params: {
  summary: string;
  details?: string;
  includeLogs?: boolean;
}): Promise<BugReportResponse> {
  return invokeCommand<BugReportResponse>("submit_bug_report", {
    summary: params.summary,
    details: params.details ?? null,
    includeLogs: params.includeLogs ?? true,
  });
}

export async function takePendingDeepLink(): Promise<string | null> {
  return invokeCommand<string | null>("take_pending_deep_link");
}

export async function excludeTrackFromTaste(track: TrackRef): Promise<ExcludeTrackResponse> {
  return invokeCommand<ExcludeTrackResponse>("exclude_track_from_taste", { track });
}

export async function unexcludeTrackFromTaste(track: TrackRef): Promise<void> {
  return invokeCommand<void>("unexclude_track_from_taste", { track });
}

export async function excludeArtistFromTaste(
  artistName: string,
  excluded: boolean,
): Promise<ExcludeArtistResponse> {
  return invokeCommand<ExcludeArtistResponse>("exclude_artist_from_taste", {
    artistName,
    excluded,
  });
}

export async function startTrackStation(params: {
  seedTrack: TrackRef;
  size?: number;
  providers?: string | null;
  excludeCanonicalKeys?: string[];
}): Promise<ServerWaveChunkResponse> {
  return invokeCommand<ServerWaveChunkResponse>("start_track_station", {
    seedTrack: params.seedTrack,
    size: params.size ?? null,
    providers: params.providers ?? null,
    excludeCanonicalKeys: params.excludeCanonicalKeys ?? null,
  });
}

export async function getPlatformCharts(limit = 10): Promise<PlatformChartsResponse> {
  return invokeCommand<PlatformChartsResponse>("get_platform_charts", { limit });
}

export async function getPublicPlaylist(id: string): Promise<PublicPlaylistResponse> {
  return invokeCommand<PublicPlaylistResponse>("get_public_playlist", { id });
}
