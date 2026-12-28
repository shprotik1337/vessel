import type { Playlist, TrackRef } from "../../api/types";
import * as api from "../../api/commands";

/**
 * Переход к релизу/альбому текущего трека по клику на название в BottomPlayer.
 * Соблюдает ADR-0017: кросс-платформенный fallback разрешён ТОЛЬКО для Spotify.
 */
export async function navigateToTrackRelease(
  track: TrackRef,
  setExternalPlaylist: (pl: Playlist | null) => void,
  navigateTo: (view: string, opts?: { playlistId?: string; artist?: string; provider?: string; artistId?: string }) => void,
): Promise<void> {
  // 1. Прямой переход к альбому/релизу, если ссылка уже известна у трека
  if (track.album_url) {
    try {
      const pl = await api.previewPlaylistUrl(track.album_url);
      if (pl && pl.tracks && pl.tracks.length > 0) {
        setExternalPlaylist(pl);
        navigateTo("playlist", { playlistId: "external" });
        return;
      }
    } catch (err) {
      console.warn("Direct album preview failed:", err);
    }
  }

  const primaryArtist = track.artists?.[0] || "";
  const cleanTitle = track.title.replace(/\s*\([^)]*\)|\s*\[[^\]]*\]/g, "").trim();
  const query = `${cleanTitle} ${primaryArtist}`.trim();

  // 2. Поиск релиза в каталоге со строгим сопоставлением названия (чужие платформы только для Spotify)
  const isSpotifyTrack = track.provider === "spotify";
  try {
    const albums = await api.searchCollections(
      query,
      "albums",
      isSpotifyTrack ? undefined : track.provider,
    );
    const normTitle = cleanTitle.toLowerCase();
    const matched =
      albums.find(
        (a) => a.provider === track.provider && a.web_url && a.title.toLowerCase().includes(normTitle),
      ) ||
      (isSpotifyTrack
        ? albums.find((a) => a.web_url && a.title.toLowerCase().includes(normTitle))
        : undefined);

    if (matched && matched.web_url) {
      const pl = await api.previewPlaylistUrl(matched.web_url);
      if (pl && pl.tracks && pl.tracks.length > 0) {
        setExternalPlaylist(pl);
        navigateTo("playlist", { playlistId: "external" });
        return;
      }
    }
  } catch (err) {
    console.warn("Release search failed:", err);
  }

  // 3. Сингл-релиз по собственной ссылке трека (работает для SoundCloud и других)
  if (track.web_url) {
    try {
      const pl = await api.previewPlaylistUrl(track.web_url);
      if (pl && pl.tracks && pl.tracks.length > 0) {
        setExternalPlaylist(pl);
        navigateTo("playlist", { playlistId: "external" });
        return;
      }
    } catch {}
  }

  // 4. Fallback на профиль артиста
  if (primaryArtist && track.provider !== "local") {
    const primaryIdx = track.artists.findIndex((a) => a.trim() === primaryArtist.trim());
    const primaryArtistId =
      primaryIdx >= 0 ? (track.artist_ids?.[primaryIdx] ?? undefined) : (track.artist_ids?.[0] ?? undefined);
    navigateTo("artist", {
      artist: primaryArtist,
      provider: track.provider,
      artistId: primaryArtistId ?? undefined,
    });
  }
}
