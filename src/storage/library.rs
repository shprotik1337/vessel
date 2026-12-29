use std::collections::HashSet;

use anyhow::Result;
use rusqlite::{Connection, TransactionBehavior, params};

use super::codec::{
    decode_persisted_track_opt, encode_persisted_track, load_persisted_track_column,
};
use crate::model::{ProviderKind, TrackOrigin, TrackRef};

pub struct LibraryRepository;

impl LibraryRepository {
    pub fn like_track(connection: &Connection, track: &TrackRef, liked_at_ms: i64) -> Result<()> {
        connection.execute(
            "
            INSERT INTO library_tracks(provider_key, canonical_key, track_json, liked_at_ms)
            VALUES (?1, ?2, ?3, ?4)
            ON CONFLICT(provider_key) DO UPDATE SET
                canonical_key = excluded.canonical_key,
                track_json = excluded.track_json,
                liked_at_ms = excluded.liked_at_ms
            ",
            params![
                track.provider_key(),
                track.canonical_key(),
                encode_persisted_track(track)?,
                liked_at_ms,
            ],
        )?;
        Ok(())
    }

    /// Безопасный ленивый backfill `artist_ids` в локальной `library_tracks`:
    /// обновляет только треки того же провайдера с точным совпадением имени артиста,
    /// у которых `artist_ids[idx]` ещё отсутствует (`None`).
    pub fn backfill_artist_id(
        connection: &mut Connection,
        provider: ProviderKind,
        artist_name: &str,
        artist_id: &str,
    ) -> Result<usize> {
        let Some(clean_id) = crate::model::sanitize_artist_id(artist_id) else {
            return Ok(0);
        };
        let norm_target = crate::artist_resolver::normalize_artist_name(artist_name);
        if norm_target.is_empty() {
            return Ok(0);
        }
        let rows: Vec<(String, String)> = {
            let mut stmt = connection.prepare_cached(
                "SELECT provider_key, track_json FROM library_tracks WHERE provider_key LIKE ?1",
            )?;
            let prefix = format!("{}:%", provider.label());
            let mapped = stmt.query_map(params![prefix], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?;
            mapped.flatten().collect()
        };
        let mut updates: Vec<(String, String)> = Vec::new();
        for (pkey, raw_json) in rows {
            let Some(mut track) = decode_persisted_track_opt(&raw_json) else {
                continue;
            };
            if track.provider != provider {
                continue;
            }
            let mut changed = false;
            for (idx, a) in track.artists.iter().enumerate() {
                if crate::artist_resolver::normalize_artist_name(a) == norm_target {
                    if track.artist_ids.len() <= idx {
                        track.artist_ids.resize(idx + 1, None);
                    }
                    if track.artist_ids[idx].is_none() {
                        track.artist_ids[idx] = Some(clean_id.clone());
                        changed = true;
                    }
                }
            }
            if changed {
                if let Ok(encoded) = encode_persisted_track(&track) {
                    updates.push((pkey, encoded));
                }
            }
        }
        if updates.is_empty() {
            return Ok(0);
        }
        let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        {
            let mut upd = tx.prepare_cached(
                "UPDATE library_tracks SET track_json = ?1 WHERE provider_key = ?2",
            )?;
            for (pkey, encoded) in &updates {
                upd.execute(params![encoded, pkey])?;
            }
        }
        tx.commit()?;
        Ok(updates.len())
    }

    /// Пакетное добавление треков в локальную `library_tracks` за одну транзакцию
    /// (с опциональной постановкой не-локальных треков в `pending_library_imports` для гарантированной
    /// доотправки в облако при сбое сети). Сохраняет существующие `liked_at_ms` и `sort_position`.
    pub fn like_tracks_batch(
        connection: &mut Connection,
        tracks: &[TrackRef],
        base_liked_at_ms: i64,
        pending_user_id: Option<&str>,
    ) -> Result<usize> {
        if tracks.is_empty() {
            return Ok(0);
        }
        let mut seen = HashSet::with_capacity(tracks.len());
        let mut prepared = Vec::with_capacity(tracks.len());
        for (idx, track) in tracks.iter().enumerate() {
            let pkey = track.provider_key();
            if !seen.insert(pkey.clone()) {
                continue;
            }
            let ckey = track.canonical_key();
            let json = encode_persisted_track(track)?;
            let liked_at = base_liked_at_ms.saturating_sub(idx as i64);
            let is_local = track.provider == ProviderKind::Local || track.web_url.scheme() == "file";
            prepared.push((pkey, ckey, json, liked_at, is_local));
        }

        let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut added = 0usize;
        {
            let mut insert_lib = tx.prepare_cached(
                "INSERT INTO library_tracks(provider_key, canonical_key, track_json, liked_at_ms)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(provider_key) DO NOTHING",
            )?;
            let mut insert_pending = tx.prepare_cached(
                "INSERT INTO pending_library_imports(user_id, provider_key, track_json, liked_at_ms)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(user_id, provider_key) DO NOTHING",
            )?;
            for (pkey, ckey, json, liked_at, is_local) in &prepared {
                let inserted = insert_lib.execute(params![pkey, ckey, json, liked_at])?;
                if inserted > 0 {
                    added += 1;
                }
                if let Some(uid) = pending_user_id
                    && !*is_local
                {
                    insert_pending.execute(params![uid, pkey, json, liked_at])?;
                }
            }
        }
        tx.commit()?;
        Ok(added)
    }

    pub fn list_pending_imports(
        connection: &Connection,
        user_id: &str,
        limit: usize,
    ) -> Result<Vec<(String, TrackRef, i64)>> {
        let mut stmt = connection.prepare_cached(
            "SELECT provider_key, track_json, liked_at_ms
             FROM pending_library_imports
             WHERE user_id = ?1
             ORDER BY liked_at_ms DESC
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![user_id, limit.clamp(1, 1000) as i64], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (pkey, json, liked_at_ms) = row?;
            if let Some(track) = decode_persisted_track_opt(&json) {
                out.push((pkey, track, liked_at_ms));
            }
        }
        Ok(out)
    }

    pub fn remove_pending_imports(
        connection: &mut Connection,
        user_id: &str,
        provider_keys: &[String],
    ) -> Result<usize> {
        if provider_keys.is_empty() {
            return Ok(0);
        }
        let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut removed = 0usize;
        {
            let mut stmt = tx.prepare_cached(
                "DELETE FROM pending_library_imports WHERE user_id = ?1 AND provider_key = ?2",
            )?;
            for key in provider_keys {
                removed += stmt.execute(params![user_id, key])?;
            }
        }
        tx.commit()?;
        Ok(removed)
    }

    /// Синхронизирует локальную таблицу `library_tracks` с облачным снимком за одну транзакцию,
    /// сохраняя локальные (`ProviderKind::Local` / `file://`) треки и уже имеющиеся `liked_at_ms` / `sort_position`.
    pub fn sync_from_cloud(
        connection: &mut Connection,
        cloud_tracks: &[TrackRef],
        base_now_ms: i64,
    ) -> Result<Vec<TrackRef>> {
        let mut cloud_keys: HashSet<String> = HashSet::with_capacity(cloud_tracks.len());
        let mut prepared_cloud = Vec::with_capacity(cloud_tracks.len());
        for (idx, track) in cloud_tracks.iter().enumerate() {
            let pkey = track.provider_key();
            if !cloud_keys.insert(pkey.clone()) {
                continue;
            }
            let ckey = track.canonical_key();
            let mut clean_track = track.clone();
            clean_track.origin = TrackOrigin::Original;
            let json = encode_persisted_track(&clean_track)?;
            let liked_at = base_now_ms.saturating_sub(idx as i64);
            prepared_cloud.push((pkey, ckey, json, liked_at, clean_track));
        }

        let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;

        let mut existing_to_delete: Vec<String> = Vec::new();
        let mut local_preserved: Vec<TrackRef> = Vec::new();
        {
            let mut stmt = tx.prepare_cached(
                "SELECT provider_key, track_json FROM library_tracks
                 ORDER BY sort_position IS NOT NULL ASC, sort_position ASC, liked_at_ms DESC",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?;
            for row in rows {
                let (pkey, json) = row?;
                if cloud_keys.contains(&pkey) {
                    continue;
                }
                if let Some(track) = decode_persisted_track_opt(&json)
                    && (track.provider == ProviderKind::Local || track.web_url.scheme() == "file")
                {
                    local_preserved.push(track);
                } else {
                    existing_to_delete.push(pkey);
                }
            }
        }

        if !existing_to_delete.is_empty() {
            let mut del_stmt =
                tx.prepare_cached("DELETE FROM library_tracks WHERE provider_key = ?1")?;
            for pkey in &existing_to_delete {
                del_stmt.execute(params![pkey])?;
            }
        }

        {
            let mut ins_stmt = tx.prepare_cached(
                "INSERT INTO library_tracks(provider_key, canonical_key, track_json, liked_at_ms)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(provider_key) DO NOTHING",
            )?;
            for (pkey, ckey, json, liked_at, _) in &prepared_cloud {
                ins_stmt.execute(params![pkey, ckey, json, liked_at])?;
            }
        }

        tx.commit()?;

        let mut merged = Vec::with_capacity(prepared_cloud.len() + local_preserved.len());
        merged.extend(prepared_cloud.into_iter().map(|(_, _, _, _, track)| track));
        merged.extend(local_preserved);
        Ok(merged)
    }

    pub fn unlike_track(connection: &Connection, track: &TrackRef) -> Result<bool> {
        let pkey = track.provider_key();
        let _ = connection.execute(
            "DELETE FROM pending_library_imports WHERE provider_key = ?1",
            [&pkey],
        );
        let changed = connection.execute(
            "DELETE FROM library_tracks WHERE provider_key = ?1",
            [&pkey],
        )?;
        Ok(changed > 0)
    }

    pub fn reorder(connection: &mut Connection, order: &[String]) -> Result<()> {
        let transaction = connection.transaction()?;
        {
            let mut stmt = transaction.prepare_cached(
                "UPDATE library_tracks SET sort_position = ?1 WHERE provider_key = ?2",
            )?;
            for (index, key) in order.iter().enumerate() {
                stmt.execute(params![index as i64, key])?;
            }
        }
        transaction.commit()?;
        Ok(())
    }

    pub fn list(connection: &Connection) -> Result<Vec<TrackRef>> {
        load_persisted_track_column(
            connection,
            "SELECT track_json FROM library_tracks
             ORDER BY sort_position IS NOT NULL ASC, sort_position ASC, liked_at_ms DESC",
            &[],
        )
    }

    pub fn list_with_time(connection: &Connection) -> Result<Vec<(TrackRef, i64)>> {
        let mut statement = connection.prepare_cached(
            "SELECT track_json, liked_at_ms FROM library_tracks
             ORDER BY sort_position IS NOT NULL ASC, sort_position ASC, liked_at_ms DESC",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })?;
        let mut tracks = Vec::new();
        for row in rows {
            let (track, liked_at_ms) = row?;
            if let Some(decoded) = decode_persisted_track_opt(&track) {
                tracks.push((decoded, liked_at_ms));
            }
        }
        Ok(tracks)
    }
}
