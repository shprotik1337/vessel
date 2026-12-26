import { invokeCommand } from "../invoke";
import type {
  EqBand,
  PlaybackCollectionContext,
  RepeatMode,
  ServerLyricsResponse,
  TrackRef,
} from "../types";

export async function play(
  track: TrackRef,
  context?: string,
  waveSessionId?: string,
  collection?: PlaybackCollectionContext,
): Promise<void> {
  return invokeCommand("play", { track, context, waveSessionId, collection });
}

export async function playTracks(
  tracks: TrackRef[],
  start: number,
  context?: string,
  waveSessionId?: string,
  collection?: PlaybackCollectionContext,
  /** Поставить очередь ровно в этом порядке, даже если включено перемешивание. */
  keepOrder?: boolean,
): Promise<void> {
  return invokeCommand("play_tracks", { tracks, start, context, waveSessionId, collection, keepOrder });
}

export async function playQueueIndex(
  index: number,
  context?: string,
  waveSessionId?: string,
): Promise<void> {
  return invokeCommand("play_queue_index", { index, context, waveSessionId });
}

export async function setPlaybackContext(
  context?: string,
  waveSessionId?: string,
  collection?: PlaybackCollectionContext,
): Promise<void> {
  return invokeCommand("set_playback_context", { context, waveSessionId, collection });
}

export async function togglePlayback(): Promise<void> {
  return invokeCommand("toggle_playback");
}

export async function next(): Promise<void> {
  return invokeCommand("next");
}

export async function previous(): Promise<void> {
  return invokeCommand("previous");
}

export async function seek(positionMs: number): Promise<void> {
  return invokeCommand("seek", { positionMs: Math.max(0, Math.round(positionMs)) });
}

export async function setVolume(volumePercent: number): Promise<void> {
  return invokeCommand("set_volume", { volumePercent });
}

export async function setCrossfade(durationMs: number): Promise<void> {
  return invokeCommand("set_crossfade", { durationMs: Math.max(0, Math.round(durationMs)) });
}

export async function setAudioAgc(enabled: boolean): Promise<void> {
  return invokeCommand("set_audio_agc", { enabled });
}

/** Возвращает частоту дискретизации DSP или `null`, если аудиовыход недоступен. */
export async function setEqualizer(enabled: boolean, bands: EqBand[]): Promise<number | null> {
  return invokeCommand("set_equalizer", { enabled, bands });
}

export async function setAudioPreamp(db: number): Promise<void> {
  return invokeCommand("set_audio_preamp", { db });
}

export async function setPlaybackSpeed(rate: number): Promise<void> {
  return invokeCommand("set_playback_speed", { rate });
}

export async function stopPlayback(): Promise<void> {
  return invokeCommand("stop");
}

export async function setShuffle(on: boolean): Promise<void> {
  return invokeCommand("set_shuffle", { on });
}

export async function setRepeat(mode: RepeatMode): Promise<void> {
  return invokeCommand("set_repeat", { mode });
}

export async function addToQueue(track: TrackRef): Promise<void> {
  return invokeCommand("add_to_queue", { track });
}

export async function addToQueueBatch(tracks: TrackRef[]): Promise<void> {
  if (tracks.length === 0) return;
  return invokeCommand("add_to_queue_batch", { tracks });
}

export async function playNext(track: TrackRef): Promise<void> {
  return invokeCommand("play_next", { track });
}

export async function removeFromQueue(index: number): Promise<void> {
  return invokeCommand("remove_from_queue", { index });
}

export async function moveQueueItem(from: number, to: number): Promise<void> {
  return invokeCommand("move_queue_item", { from, to });
}

export async function reorderQueue(tracks: TrackRef[]): Promise<void> {
  return invokeCommand("reorder_queue", { tracks });
}

export async function clearQueue(): Promise<void> {
  return invokeCommand("clear_queue");
}

export async function fetchServerLyrics(params: {
  trackName?: string;
  artistName?: string;
  albumName?: string;
  duration?: number;
  q?: string;
  search?: boolean;
}): Promise<ServerLyricsResponse> {
  return invokeCommand<ServerLyricsResponse>("fetch_server_lyrics", {
    trackName: params.trackName ?? null,
    artistName: params.artistName ?? null,
    albumName: params.albumName ?? null,
    duration: params.duration ?? null,
    q: params.q ?? null,
    search: params.search ?? null,
  });
}
