import { invokeCommand } from "../invoke";
import type { FollowedArtist, HistoryEntry, Playlist, TrackRef, TrackTime } from "../types";

export type { TrackTime };

export async function toggleFavorite(track: TrackRef): Promise<boolean> {
  return invokeCommand<boolean>("toggle_favorite", { track });
}

export async function getPlaylists(): Promise<Playlist[]> {
  return invokeCommand<Playlist[]>("get_playlists");
}

export async function importPlaylistUrl(url: string): Promise<Playlist> {
  return invokeCommand<Playlist>("import_playlist_url", { url });
}

export async function previewPlaylistUrl(url: string): Promise<Playlist> {
  return invokeCommand<Playlist>("preview_playlist_url", { url });
}

export async function saveImportedPlaylist(playlist: Playlist): Promise<void> {
  return invokeCommand("save_imported_playlist", { playlist });
}

export async function createPlaylist(title: string, isPublic = false): Promise<Playlist> {
  return invokeCommand<Playlist>("create_playlist", { title, isPublic });
}

export async function renamePlaylist(id: string, title: string): Promise<void> {
  return invokeCommand("rename_playlist", { id, title });
}

export async function setPlaylistDescription(id: string, description: string): Promise<void> {
  return invokeCommand("set_playlist_description", { id, description });
}

export async function deletePlaylist(id: string): Promise<void> {
  return invokeCommand("delete_playlist", { id });
}

export async function addToPlaylist(id: string, track: TrackRef): Promise<boolean> {
  return invokeCommand<boolean>("add_to_playlist", { id, track });
}

export async function removeFromPlaylist(id: string, index: number): Promise<void> {
  return invokeCommand("remove_from_playlist", { id, index });
}

export async function reorderPlaylist(
  id: string,
  from: number,
  to: number,
): Promise<void> {
  return invokeCommand("reorder_playlist", { id, from, to });
}

export async function reorderLibrary(from: number, to: number): Promise<void> {
  return invokeCommand("reorder_library", { from, to });
}

export async function reorderPlaylists(order: string[]): Promise<void> {
  return invokeCommand("reorder_playlists", { order });
}

export async function getLibraryTimes(): Promise<TrackTime[]> {
  return invokeCommand<TrackTime[]>("get_library_times");
}

export async function getPlaylistTrackTimes(id: string): Promise<TrackTime[]> {
  return invokeCommand<TrackTime[]>("get_playlist_track_times", { id });
}

export async function playPlaylist(id: string): Promise<void> {
  return invokeCommand("play_playlist", { id });
}

export async function setPlaylistCover(
  id: string,
  coverUrl: string | null,
): Promise<void> {
  return invokeCommand("set_playlist_cover", { id, coverUrl });
}

export async function setPlaylistPublic(
  id: string,
  isPublic: boolean,
): Promise<boolean> {
  return invokeCommand<boolean>("set_playlist_public", { id, isPublic });
}

export async function getHistory(): Promise<HistoryEntry[]> {
  return invokeCommand<HistoryEntry[]>("get_history");
}

export async function clearHistory(): Promise<void> {
  return invokeCommand("clear_history");
}

export async function importLikes(
  provider: string,
  target: string,
  profileUrl?: string | null,
  playlistTitle?: string | null,
): Promise<number> {
  return invokeCommand<number>("import_likes", { provider, target, profileUrl, playlistTitle });
}

export async function importTracksBatch(tracks: TrackRef[]): Promise<number> {
  return invokeCommand<number>("import_tracks_batch", { tracks });
}

export async function getFollowedArtists(): Promise<FollowedArtist[]> {
  return invokeCommand<FollowedArtist[]>("get_followed_artists");
}

export async function followArtist(artist: FollowedArtist): Promise<void> {
  return invokeCommand("follow_artist", { artist });
}

export async function unfollowArtist(
  id: string,
  provider?: string,
  name?: string,
): Promise<boolean> {
  return invokeCommand<boolean>("unfollow_artist", { id, provider, name });
}

export async function isArtistFollowed(id: string, name?: string): Promise<boolean> {
  return invokeCommand<boolean>("is_artist_followed", { id, name });
}

export async function syncFollowedArtists(): Promise<FollowedArtist[]> {
  return invokeCommand<FollowedArtist[]>("auth_sync_followed_artists");
}

export async function setPlaylistIsAlbum(id: string, isAlbum: boolean): Promise<void> {
  return invokeCommand("set_playlist_is_album", { id, isAlbum });
}
