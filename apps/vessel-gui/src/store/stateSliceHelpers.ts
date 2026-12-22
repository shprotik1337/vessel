import type {
  FullState,
  StateHistorySlice,
  StateLibrarySlice,
  StatePlaybackSlice,
  StatePlaylistsSlice,
  StateQueueSlice,
  StateSessionSlice,
} from "../api/types";

export type PlaybackSliceState = Omit<StatePlaybackSlice, "seq"> & Omit<StateQueueSlice, "seq">;
export type LibrarySliceState = Omit<StateLibrarySlice, "seq"> &
  Omit<StateHistorySlice, "seq"> &
  Omit<StatePlaylistsSlice, "seq">;
export type SessionSliceState = Omit<StateSessionSlice, "seq">;

export function extractPlaybackSlice(full: FullState): PlaybackSliceState {
  return {
    player: full.player,
    now_playing: full.now_playing,
    volume_percent: full.volume_percent,
    status_message: full.status_message,
    queue: full.queue,
    queue_index: full.queue_index,
  };
}

export function extractLibrarySlice(full: FullState): LibrarySliceState {
  return {
    library: full.library,
    playlists: full.playlists,
    history: full.history,
  };
}

export function extractSessionSlice(full: FullState): SessionSliceState {
  return {
    providers: full.providers,
    soundcloud_enabled: full.soundcloud_enabled,
    yandex_enabled: full.yandex_enabled,
    deezer_enabled: full.deezer_enabled,
    spotify_enabled: full.spotify_enabled,
    youtube_music_enabled: full.youtube_music_enabled,
    vk_music_enabled: full.vk_music_enabled,
    user_profile: full.user_profile,
    account_state: full.account_state,
    server_offline: full.server_offline,
    needs_user_selection: full.needs_user_selection,
    language: full.language,
    wave_source: full.wave_source,
    image_proxy: full.image_proxy,
    discord_rpc: full.discord_rpc,
  };
}
