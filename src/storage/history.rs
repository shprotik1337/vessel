use anyhow::Result;
use rusqlite::{Connection, params};

use super::codec::{decode_persisted_track_opt, encode_persisted_track};
pub use vessel_protocol::ipc::HistoryEntry;

pub struct HistoryRepository;

impl HistoryRepository {
    pub fn record(
        connection: &Connection,
        entry: &HistoryEntry,
        history_limit: usize,
    ) -> Result<()> {
        connection.execute(
            "
            INSERT INTO history(provider_key, track_json, played_at_ms, completed, skipped)
            VALUES (?1, ?2, ?3, ?4, ?5)
            ",
            params![
                entry.track.provider_key(),
                encode_persisted_track(&entry.track)?,
                entry.played_at_ms,
                entry.completed,
                entry.skipped,
            ],
        )?;
        Self::prune(connection, history_limit)?;
        Ok(())
    }

    /// Завершает ранее созданную стартовую запись прослушивания (`completed = 0, skipped = 0`)
    /// вместо вставки второй дублирующей строки за тот же трек. Если стартовая запись уже удалена
    /// (например, пользователь очистил историю во время трека), вставляет новую запись.
    pub fn finish_or_record(
        connection: &Connection,
        entry: &HistoryEntry,
        started_at_ms: Option<i64>,
        history_limit: usize,
    ) -> Result<()> {
        if let Some(start_ms) = started_at_ms {
            let updated = connection.execute(
                "
                UPDATE history
                SET completed = ?1, skipped = ?2
                WHERE id = (
                    SELECT id FROM history
                    WHERE provider_key = ?3
                      AND played_at_ms = ?4
                      AND completed = 0
                      AND skipped = 0
                    ORDER BY id DESC
                    LIMIT 1
                )
                ",
                params![
                    entry.completed,
                    entry.skipped,
                    entry.track.provider_key(),
                    start_ms,
                ],
            )?;
            if updated > 0 {
                return Ok(());
            }
        }
        Self::record(connection, entry, history_limit)
    }

    pub fn prune(connection: &Connection, limit: usize) -> Result<usize> {
        let deleted = connection.execute(
            "DELETE FROM history WHERE id IN (
                SELECT id FROM history ORDER BY played_at_ms DESC LIMIT -1 OFFSET ?1
            )",
            [limit.clamp(1, 10_000) as i64],
        )?;
        Ok(deleted)
    }

    pub fn recent(connection: &Connection, limit: usize) -> Result<Vec<HistoryEntry>> {
        let mut statement = connection.prepare(
            "
            SELECT track_json, played_at_ms, completed, skipped
            FROM history
            ORDER BY played_at_ms DESC
            LIMIT ?1
            ",
        )?;
        let rows = statement.query_map([limit.clamp(1, 10_000) as i64], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, bool>(2)?,
                row.get::<_, bool>(3)?,
            ))
        })?;
        let mut history = Vec::new();
        for row in rows {
            let (track, played_at_ms, completed, skipped) = row?;
            let Some(track) = decode_persisted_track_opt(&track) else {
                continue;
            };
            history.push(HistoryEntry {
                track,
                played_at_ms,
                completed,
                skipped,
            });
        }
        Ok(history)
    }

    pub fn between(
        connection: &Connection,
        start_ms: i64,
        end_ms: i64,
        limit: usize,
    ) -> Result<Vec<HistoryEntry>> {
        let mut statement = connection.prepare(
            "
            SELECT track_json, played_at_ms, completed, skipped
            FROM history
            WHERE played_at_ms >= ?1 AND played_at_ms < ?2
            ORDER BY played_at_ms DESC
            LIMIT ?3
            ",
        )?;
        let rows = statement.query_map(
            params![start_ms, end_ms, limit.clamp(1, 10_000) as i64],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, bool>(2)?,
                    row.get::<_, bool>(3)?,
                ))
            },
        )?;
        let mut history = Vec::new();
        for row in rows {
            let (track, played_at_ms, completed, skipped) = row?;
            let Some(track) = decode_persisted_track_opt(&track) else {
                continue;
            };
            history.push(HistoryEntry {
                track,
                played_at_ms,
                completed,
                skipped,
            });
        }
        Ok(history)
    }

    pub fn clear(connection: &Connection) -> Result<()> {
        connection.execute("DELETE FROM history", [])?;
        Ok(())
    }
}
