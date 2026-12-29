use std::collections::HashMap;

use super::{App, PlaybackStatus, now_ms};
use crate::{
    effect::AppEffect,
    model::{Playlist, RepeatMode, TrackRef},
    util::shuffle_slice,
};

/// Собирает исходный (не перемешанный) порядок для восстановленной очереди: треки, известные
/// `base`, стоят на прежних местах, остальные занимают места пропавших и хвост.
fn rebuild_unshuffled(base: Vec<TrackRef>, tracks: &[TrackRef]) -> Vec<TrackRef> {
    let mut left: HashMap<String, usize> = HashMap::new();
    for track in &base {
        *left.entry(track.provider_key()).or_default() += 1;
    }
    let mut known: HashMap<String, Vec<TrackRef>> = HashMap::new();
    let mut unknown = Vec::new();
    for track in tracks {
        let key = track.provider_key();
        match left.get_mut(&key) {
            Some(count) if *count > 0 => {
                *count -= 1;
                known.entry(key).or_default().push(track.clone());
            }
            _ => unknown.push(track.clone()),
        }
    }
    let mut unknown = unknown.into_iter();
    let mut result: Vec<TrackRef> = base
        .iter()
        .filter_map(|track| {
            known
                .get_mut(&track.provider_key())
                .and_then(Vec::pop)
                .or_else(|| unknown.next())
        })
        .collect();
    result.extend(unknown);
    result
}

// ── GUI-методы ──────────────────────────────────────────────────────────────

impl App {
    pub fn gui_play_tracks(&mut self, mut tracks: Vec<TrackRef>, start: usize) -> bool {
        if tracks.is_empty() {
            return false;
        }
        let index = start.min(tracks.len() - 1);
        let target_index = if self.player.shuffle {
            self.unshuffled_queue = Some(tracks.clone());
            let selected = tracks.remove(index);
            shuffle_slice(&mut tracks);
            tracks.insert(0, selected);
            self.queue = tracks;
            0
        } else {
            self.unshuffled_queue = None;
            self.queue = tracks;
            index
        };
        self.start_track_at(target_index, true);
        true
    }

    /// Ставит очередь ровно в переданном порядке, даже при включённом перемешивании:
    /// возврат очищенной очереди, замена текущего трека на другую платформу.
    pub fn gui_play_tracks_in_order(&mut self, tracks: Vec<TrackRef>, start: usize) -> bool {
        if tracks.is_empty() {
            return false;
        }
        let index = start.min(tracks.len() - 1);
        let base = self
            .unshuffled_queue
            .take()
            .or_else(|| self.cleared_unshuffled_queue.take());
        self.cleared_unshuffled_queue = None;
        self.unshuffled_queue = self
            .player
            .shuffle
            .then(|| rebuild_unshuffled(base.unwrap_or_default(), &tracks));
        self.queue = tracks;
        self.start_track_at(index, true);
        true
    }

    pub fn gui_play_queue_index(&mut self, index: usize) -> bool {
        if self.queue.is_empty() || index >= self.queue.len() {
            return false;
        }
        self.start_track_at(index, true);
        true
    }

    pub fn gui_toggle_like_track(&mut self, track: &TrackRef) -> bool {
        let mut clean = track.clone();
        clean.origin = crate::model::TrackOrigin::Original;
        let key = clean.provider_key();
        let liked = !self
            .library
            .iter()
            .any(|current| current.provider_key() == key);
        if liked {
            self.library.insert(0, clean.clone());
        } else {
            self.library.retain(|current| current.provider_key() != key);
        }
        self.effects.push(AppEffect::SetLiked {
            track: Box::new(clean),
            liked,
        });
        liked
    }

    pub fn gui_seek_to(&mut self, position_ms: u64) {
        let clamped = if self.player.duration_ms > 0 {
            position_ms.min(self.player.duration_ms)
        } else {
            position_ms
        };
        self.player.position_ms = clamped;
        self.effects.push(AppEffect::Seek(clamped));
    }

    pub fn gui_play_next(&mut self, track: TrackRef) {
        let index = self.queue_index.map(|i| i + 1).unwrap_or(self.queue.len());
        if let Some(orig) = &mut self.unshuffled_queue {
            let insert_at = self
                .now_playing
                .as_ref()
                .and_then(|now| orig.iter().position(|t| t.provider_key() == now.provider_key()))
                .map(|i| i + 1)
                .unwrap_or(orig.len());
            orig.insert(insert_at.min(orig.len()), track.clone());
        }
        self.queue.insert(index.min(self.queue.len()), track);
        self.queue_dirty = true;
    }

    pub fn gui_add_to_queue(&mut self, track: TrackRef) {
        self.control_queue_add(track);
    }

    pub fn gui_remove_from_queue(&mut self, index: usize) {
        if index < self.queue.len() {
            let removed = self.queue.remove(index);
            if let Some(orig) = &mut self.unshuffled_queue {
                let removed_key = removed.provider_key();
                if let Some(pos) = orig.iter().position(|t| t.provider_key() == removed_key) {
                    orig.remove(pos);
                }
            }
            self.queue_index = match self.queue_index {
                Some(current) if current == index => self.replace_removed_current(index),
                Some(current) if current > index => Some(current - 1),
                Some(_current) if self.queue.is_empty() => None,
                Some(current) => Some(current.min(self.queue.len() - 1)),
                None => None,
            };
            self.queue_dirty = true;
        }
    }

    /// Играющий трек убрали из очереди: его место занимает следующий, а если он был последним —
    /// предыдущий. На паузе и после остановки новый трек только подставляется, без запуска.
    fn replace_removed_current(&mut self, index: usize) -> Option<usize> {
        let next = index.min(self.queue.len().saturating_sub(1));
        let was_live = matches!(
            self.player.status,
            PlaybackStatus::Playing | PlaybackStatus::Buffering
        );
        if was_live && !self.queue.is_empty() {
            self.start_track_at(next, true);
            return Some(next);
        }
        let generation = self.bump_playback_generation();
        self.now_playing = self.queue.get(next).cloned();
        // Именно Stopped: «играть» после него запускает трек заново, а не продолжает убранный
        self.player.status = PlaybackStatus::Stopped;
        self.player.position_ms = 0;
        self.player.buffered_ms = 0;
        self.player.duration_ms = self
            .now_playing
            .as_ref()
            .and_then(|track| track.duration_ms)
            .unwrap_or_default();
        self.effects.push(AppEffect::Stop { generation });
        self.now_playing.is_some().then_some(next)
    }

    pub fn gui_clear_history(&mut self) {
        self.home_tracks.clear();
    }

    /// Полностью сбрасывает пользовательское состояние сессии при выходе или смене аккаунта.
    pub fn gui_reset_session(&mut self) {
        let generation = self.bump_playback_generation();
        crate::recommendation::clear_session_recommendation_memory();
        self.consecutive_playback_failures = 0;
        self.failed_cache_fallbacks.clear();
        self.library.clear();
        self.playlists.clear();
        self.home_tracks.clear();
        self.queue.clear();
        self.queue_index = None;
        self.now_playing = None;
        self.now_playing_is_cached = false;
        self.unshuffled_queue = None;
        self.cleared_unshuffled_queue = None;
        self.player.status = PlaybackStatus::Stopped;
        self.player.position_ms = 0;
        self.player.buffered_ms = 0;
        self.player.duration_ms = 0;
        self.queue_dirty = false;
        self.playlists_dirty = false;
        self.dirty_playlist_ids.clear();
        self.user_dirty = false;
        // Очищаем накопленные эффекты предыдущего аккаунта (например, SetLiked),
        // чтобы они не выполнились против SQLite/облака следующего аккаунта.
        self.effects.clear();
        self.effects.push(AppEffect::Stop { generation });
    }

    pub fn gui_move_queue_item(&mut self, from: usize, to: usize) {
        if from >= self.queue.len() || to >= self.queue.len() || from == to {
            return;
        }
        let track = self.queue.remove(from);
        let moved_key = track.provider_key();
        self.queue.insert(to, track);
        if !self.player.shuffle {
            self.unshuffled_queue = None;
        } else if let Some(orig) = &mut self.unshuffled_queue {
            if let Some(orig_from) = orig.iter().position(|t| t.provider_key() == moved_key) {
                let item = orig.remove(orig_from);
                let orig_to = to.min(orig.len());
                orig.insert(orig_to, item);
            }
        }
        if let Some(current) = self.queue_index {
            self.queue_index = Some(match (from, current, to) {
                (_, _, _) if from == current => to,
                (_, _, _) if from < current && to >= current => current - 1,
                (_, _, _) if from > current && to <= current => current + 1,
                _ => current,
            });
        }
        self.queue_dirty = true;
    }

    pub fn gui_set_shuffle(&mut self, on: bool) {
        if self.player.shuffle == on {
            return;
        }
        self.player.shuffle = on;
        if on {
            if self.unshuffled_queue.is_none() {
                self.unshuffled_queue = Some(self.queue.clone());
            }
            if !self.queue.is_empty() {
                if let Some(current) = self.queue_index {
                    if current + 1 < self.queue.len() {
                        shuffle_slice(&mut self.queue[current + 1..]);
                    }
                } else {
                    shuffle_slice(&mut self.queue);
                }
            }
        } else if let Some(orig) = self.unshuffled_queue.take() {
            if let Some(now) = &self.now_playing {
                let key = now.provider_key();
                if let Some(orig_idx) = orig.iter().position(|t| t.provider_key() == key) {
                    self.queue = orig;
                    self.queue_index = Some(orig_idx);
                } else {
                    self.queue = orig;
                    self.queue_index = if self.queue.is_empty() {
                        None
                    } else {
                        self.queue_index.map(|i| i.min(self.queue.len() - 1))
                    };
                }
            } else {
                self.queue = orig;
                self.queue_index = if self.queue.is_empty() {
                    None
                } else {
                    self.queue_index.map(|i| i.min(self.queue.len() - 1))
                };
            }
        }
        self.queue_dirty = true;
    }

    pub fn gui_apply_smart_shuffle(&mut self, mut recommendations: Vec<TrackRef>) -> Vec<TrackRef> {
        if self.queue.is_empty() {
            return self.queue.clone();
        }
        if self.unshuffled_queue.is_none() {
            self.unshuffled_queue = Some(self.queue.clone());
        }
        self.player.shuffle = true;

        for r in &mut recommendations {
            r.origin = crate::model::TrackOrigin::SmartShuffle;
        }

        if let Some(current) = self.queue_index.filter(|&i| i < self.queue.len()) {
            let mut unplayed: Vec<TrackRef> = self.queue[current + 1..]
                .iter()
                .filter(|t| t.origin != crate::model::TrackOrigin::SmartShuffle)
                .cloned()
                .collect();
            self.queue.truncate(current + 1);
            if unplayed.is_empty() {
                self.queue.extend(recommendations);
            } else {
                shuffle_slice(&mut unplayed);
                let shuffle_res = crate::wave::SmartShuffleInterleaver::interleave(
                    &unplayed,
                    &recommendations,
                    2,
                );
                self.queue.extend(shuffle_res.interleaved_queue);
            }
        } else {
            let mut base: Vec<TrackRef> = self
                .queue
                .iter()
                .filter(|t| t.origin != crate::model::TrackOrigin::SmartShuffle)
                .cloned()
                .collect();
            shuffle_slice(&mut base);
            let shuffle_res =
                crate::wave::SmartShuffleInterleaver::interleave(&base, &recommendations, 2);
            self.queue = shuffle_res.interleaved_queue;
        }
        self.queue_dirty = true;
        self.queue.clone()
    }

    pub fn gui_set_repeat(&mut self, mode: RepeatMode) {
        if self.player.repeat != mode {
            self.player.repeat = mode;
            self.queue_dirty = true;
        }
    }

    pub fn gui_play_playlist(&mut self, id: uuid::Uuid) -> bool {
        let Some(playlist) = self.playlists.iter().find(|item| item.id == id) else {
            return false;
        };
        let tracks: Vec<TrackRef> = playlist
            .tracks
            .iter()
            .cloned()
            .map(|mut t| {
                t.origin = crate::model::TrackOrigin::Original;
                t
            })
            .collect();
        self.gui_play_tracks(tracks, 0)
    }

    pub fn gui_create_playlist(&mut self, title: String) -> uuid::Uuid {
        let playlist = Playlist::new(title, now_ms());
        let id = playlist.id;
        self.playlists.insert(0, playlist);
        self.mark_playlist_dirty(id);
        id
    }

    pub fn gui_rename_playlist(&mut self, id: uuid::Uuid, title: String) {
        if let Some(playlist) = self.playlists.iter_mut().find(|item| item.id == id) {
            if playlist.is_album {
                return;
            }
            playlist.title = title;
            playlist.updated_at_ms = now_ms();
            self.mark_playlist_dirty(id);
        }
    }

    pub fn gui_set_playlist_description(&mut self, id: uuid::Uuid, description: String) {
        if let Some(playlist) = self.playlists.iter_mut().find(|item| item.id == id) {
            if playlist.is_album {
                return;
            }
            playlist.description = description;
            playlist.updated_at_ms = now_ms();
            self.mark_playlist_dirty(id);
        }
    }

    pub fn gui_delete_playlist(&mut self, id: uuid::Uuid) {
        self.playlists.retain(|item| item.id != id);
        self.dirty_playlist_ids.remove(&id);
    }

    pub fn gui_set_playlist_cover(&mut self, id: uuid::Uuid, cover_url: Option<url::Url>) {
        if let Some(playlist) = self.playlists.iter_mut().find(|item| item.id == id) {
            if playlist.is_album {
                return;
            }
            playlist.cover_url = cover_url;
            playlist.updated_at_ms = now_ms();
            self.mark_playlist_dirty(id);
        }
    }

    pub fn gui_add_to_playlist(&mut self, id: uuid::Uuid, mut track: TrackRef) -> bool {
        track.origin = crate::model::TrackOrigin::Original;
        if let Some(playlist) = self.playlists.iter_mut().find(|item| item.id == id) {
            if playlist.push_unique(track) {
                playlist.updated_at_ms = now_ms();
                self.mark_playlist_dirty(id);
                return true;
            }
        }
        false
    }

    pub fn gui_remove_from_playlist(&mut self, id: uuid::Uuid, index: usize) {
        if let Some(playlist) = self.playlists.iter_mut().find(|item| item.id == id)
            && index < playlist.tracks.len()
        {
            playlist.tracks.remove(index);
            playlist.updated_at_ms = now_ms();
            self.mark_playlist_dirty(id);
        }
    }

    pub fn gui_reorder_playlist(&mut self, id: uuid::Uuid, from: usize, to: usize) {
        if let Some(playlist) = self.playlists.iter_mut().find(|item| item.id == id)
            && from < playlist.tracks.len()
            && to < playlist.tracks.len()
            && from != to
        {
            let track = playlist.tracks.remove(from);
            playlist.tracks.insert(to, track);
            playlist.updated_at_ms = now_ms();
            self.mark_playlist_dirty(id);
        }
    }

    pub fn gui_dispatch(&mut self, effect: AppEffect) {
        self.effects.push(effect);
    }
}
