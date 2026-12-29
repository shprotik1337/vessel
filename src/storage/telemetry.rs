use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};

use crate::protocol::TelemetryEventPayload;

const MAX_OUTBOX_ROWS: i64 = 5_000;
const MAX_ATTEMPTS: i64 = 25;

pub struct TelemetryRepository;

impl TelemetryRepository {
    /// Кладёт событие телеметрии в локальную очередь (outbox).
    pub fn enqueue(conn: &Connection, event: &TelemetryEventPayload) -> Result<()> {
        let payload_json =
            serde_json::to_string(event).context("не удалось сериализовать событие телеметрии")?;
        conn.execute(
            "INSERT OR IGNORE INTO telemetry_outbox (event_id, payload_json, occurred_at_ms)
             VALUES (?1, ?2, ?3)",
            params![event.event_id, payload_json, event.occurred_at_ms],
        )?;

        // Ограничиваем размер офлайн-очереди без полного `SELECT COUNT(*)` на каждую вставку:
        // проверяем наличие (MAX_OUTBOX_ROWS + 1)-й строки через LIMIT 1 OFFSET MAX_OUTBOX_ROWS.
        let overflow: Option<i64> = conn
            .query_row(
                "SELECT id FROM telemetry_outbox ORDER BY occurred_at_ms DESC, id DESC LIMIT 1 OFFSET ?1",
                params![MAX_OUTBOX_ROWS],
                |row| row.get(0),
            )
            .optional()?;
        if overflow.is_some() {
            conn.execute(
                "DELETE FROM telemetry_outbox WHERE id IN (
                     SELECT id FROM telemetry_outbox ORDER BY occurred_at_ms DESC, id DESC LIMIT -1 OFFSET ?1
                 )",
                params![MAX_OUTBOX_ROWS],
            )?;
        }
        Ok(())
    }

    /// Вычисляет минимальную задержку ретрая (экспоненциальный backoff 5с..300с).
    pub fn retry_backoff_ms(attempts: i64) -> i64 {
        if attempts <= 0 {
            return 0;
        }
        let shift = (attempts - 1).clamp(0, 6) as u32;
        (5_000i64 << shift).min(300_000)
    }

    /// Возвращает до `limit` старейших готовых к отправке событий для батч-доставки
    /// с учётом экспоненциального backoff для ранее провалившихся попыток.
    pub fn peek_batch(
        conn: &Connection,
        limit: usize,
    ) -> Result<Vec<(i64, TelemetryEventPayload)>> {
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        Self::peek_batch_at(conn, limit, now_ms)
    }

    pub fn peek_batch_at(
        conn: &Connection,
        limit: usize,
        now_ms: i64,
    ) -> Result<Vec<(i64, TelemetryEventPayload)>> {
        let limit = limit.clamp(1, 200);
        // Фильтрация backoff прямо в SQL исключает head-of-line блокировку свежих событий
        // за большим числом старых записей, находящихся в экспоненциальном backoff.
        let mut stmt = conn.prepare_cached(
            "SELECT id, payload_json
             FROM telemetry_outbox
             WHERE attempts <= 0
                OR last_attempt_ms IS NULL
                OR (?1 - last_attempt_ms) >= CASE
                    WHEN attempts = 1 THEN 5000
                    WHEN attempts = 2 THEN 10000
                    WHEN attempts = 3 THEN 20000
                    WHEN attempts = 4 THEN 40000
                    WHEN attempts = 5 THEN 80000
                    WHEN attempts = 6 THEN 160000
                    ELSE 300000
                END
             ORDER BY occurred_at_ms ASC, id ASC
             LIMIT ?2",
        )?;
        let rows = stmt
            .query_map(params![now_ms, limit as i64], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let mut items = Vec::with_capacity(rows.len());
        let mut corrupt_ids = Vec::new();
        for (id, json) in rows {
            match serde_json::from_str::<TelemetryEventPayload>(&json) {
                Ok(payload) => items.push((id, payload)),
                Err(_) => corrupt_ids.push(id),
            }
        }
        if !corrupt_ids.is_empty() {
            let _ = Self::delete_ids(conn, &corrupt_ids);
        }
        Ok(items)
    }

    pub fn delete_ids(conn: &Connection, ids: &[i64]) -> Result<usize> {
        if ids.is_empty() {
            return Ok(0);
        }
        let mut deleted = 0usize;
        for chunk in ids.chunks(100) {
            let placeholders = chunk.iter().map(|_| "?").collect::<Vec<_>>().join(",");
            let sql = format!("DELETE FROM telemetry_outbox WHERE id IN ({placeholders})");
            deleted += conn.execute(&sql, rusqlite::params_from_iter(chunk.iter()))?;
        }
        Ok(deleted)
    }

    pub fn mark_attempt_failed(conn: &Connection, ids: &[i64], now_ms: i64) -> Result<()> {
        if ids.is_empty() {
            return Ok(());
        }
        conn.execute_batch("SAVEPOINT telemetry_mark_failed;")?;
        let res = (|| -> Result<()> {
            for chunk in ids.chunks(100) {
                let placeholders = chunk.iter().map(|_| "?").collect::<Vec<_>>().join(",");
                let sql = format!(
                    "UPDATE telemetry_outbox
                     SET attempts = attempts + 1, last_attempt_ms = ?
                     WHERE id IN ({placeholders})"
                );
                let mut params_vec: Vec<i64> = Vec::with_capacity(chunk.len() + 1);
                params_vec.push(now_ms);
                params_vec.extend_from_slice(chunk);
                conn.execute(&sql, rusqlite::params_from_iter(params_vec))?;
            }
            conn.execute(
                "DELETE FROM telemetry_outbox WHERE attempts > ?1",
                params![MAX_ATTEMPTS],
            )?;
            Ok(())
        })();
        match res {
            Ok(()) => {
                conn.execute_batch("RELEASE SAVEPOINT telemetry_mark_failed;")?;
                Ok(())
            }
            Err(err) => {
                let _ = conn.execute_batch(
                    "ROLLBACK TO SAVEPOINT telemetry_mark_failed; RELEASE SAVEPOINT telemetry_mark_failed;",
                );
                Err(err)
            }
        }
    }

    pub fn pending_count(conn: &Connection) -> Result<usize> {
        let count: i64 =
            conn.query_row("SELECT COUNT(*) FROM telemetry_outbox", [], |row| row.get(0))?;
        Ok(count.max(0) as usize)
    }

    pub fn get_meta(conn: &Connection, key: &str) -> Result<Option<String>> {
        conn.query_row(
            "SELECT value FROM telemetry_meta WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn set_meta(conn: &Connection, key: &str, value: &str) -> Result<()> {
        conn.execute(
            "INSERT INTO telemetry_meta (key, value)
             VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{PlaybackCapability, ProviderKind, TrackOrigin, TrackRef};
    use crate::protocol::{TelemetryContext, TelemetryOutcome};
    use crate::storage::schema::initialize_schema;
    use url::Url;

    fn sample_track(id: &str) -> TrackRef {
        TrackRef {
            provider: ProviderKind::YandexMusic,
            id: id.to_string(),
            title: format!("Трек {id}"),
            artists: vec!["madk1d".to_string()],
            duration_ms: Some(150_000),
            artwork_url: None,
            web_url: Url::parse("https://music.yandex.ru/track/1").unwrap(),
            capability: PlaybackCapability::Full,
            genres: vec!["rusrap".to_string()],
            explicit: false,
            drm: false,
            isrc: None,
            origin: TrackOrigin::Original,
            album_url: None,
            album_title: None,
            artist_ids: Vec::new(),
            play_count: None,
        }
    }

    #[test]
    fn telemetry_outbox_enqueue_peek_ack_roundtrip() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_schema(&conn).unwrap();

        let ev = TelemetryEventPayload {
            event_id: "ev-1".to_string(),
            track: sample_track("1"),
            outcome: TelemetryOutcome::Completed,
            context: TelemetryContext::Wave,
            active_played_ms: 145_000,
            duration_ms: Some(150_000),
            occurred_at_ms: 1_000_000,
            wave_session_id: Some("sess-1".to_string()),
            context_playlist_id: None,
            context_playlist_url: None,
            context_playlist_title: None,
            context_playlist_author: None,
            context_playlist_cover: None,
            context_is_album: None,
            impression_id: None,
            local_hour: None,
            day_of_week: None,
            skip_at_ms: None,
        };

        TelemetryRepository::enqueue(&conn, &ev).unwrap();
        TelemetryRepository::enqueue(&conn, &ev).unwrap(); // dedup by event_id
        assert_eq!(TelemetryRepository::pending_count(&conn).unwrap(), 1);

        let batch = TelemetryRepository::peek_batch(&conn, 10).unwrap();
        assert_eq!(batch.len(), 1);
        assert_eq!(batch[0].1.event_id, "ev-1");

        TelemetryRepository::delete_ids(&conn, &[batch[0].0]).unwrap();
        assert_eq!(TelemetryRepository::pending_count(&conn).unwrap(), 0);
    }

    #[test]
    #[cfg(feature = "desktop-client")]
    fn playback_outcome_classification_handles_seek_replay_and_skips() {
        use crate::runtime::playback::classify_playback_outcome;
        assert_eq!(
            classify_playback_outcome(1_500, Some(180_000), false, false),
            TelemetryOutcome::Skim
        );
        assert_eq!(
            classify_playback_outcome(8_000, Some(180_000), false, false),
            TelemetryOutcome::EarlySkip
        );
        assert_eq!(
            classify_playback_outcome(45_000, Some(180_000), false, false),
            TelemetryOutcome::MidSkip
        );
        assert_eq!(
            classify_playback_outcome(150_000, Some(180_000), false, false),
            TelemetryOutcome::Completed
        );
        assert_eq!(
            classify_playback_outcome(280_000, Some(180_000), true, false),
            TelemetryOutcome::Replay
        );
        assert_eq!(
            classify_playback_outcome(5_000, Some(180_000), true, false),
            TelemetryOutcome::MidSkip
        );
        assert_eq!(
            classify_playback_outcome(5_000, Some(180_000), false, true),
            TelemetryOutcome::Error
        );
    }

    #[test]
    fn c4_telemetry_outbox_peek_skips_backoff_rows_without_hol_blocking() {
        let mut conn = Connection::open_in_memory().unwrap();
        initialize_schema(&conn).unwrap();
        let now_ms = 1_700_000_000_000i64;

        let make_ev = |id: &str| TelemetryEventPayload {
            event_id: id.to_string(),
            track: sample_track(id),
            outcome: TelemetryOutcome::Completed,
            context: TelemetryContext::Search,
            active_played_ms: 150_000,
            duration_ms: Some(150_000),
            occurred_at_ms: now_ms,
            wave_session_id: None,
            context_playlist_id: None,
            context_playlist_url: None,
            context_playlist_title: None,
            context_playlist_author: None,
            context_playlist_cover: None,
            context_is_album: None,
            impression_id: None,
            local_hour: None,
            day_of_week: None,
            skip_at_ms: None,
        };

        // Заполняем >800 старых строк в backoff (attempts=5 => backoff 80s),
        // чтобы при наивном LIMIT 800 свежие строки в конце оказались заблокированы (HoL).
        let tx = conn.transaction().unwrap();
        for i in 0..850 {
            let ev = make_ev(&format!("backoff_{i}"));
            let payload = serde_json::to_string(&ev).unwrap();
            tx.execute(
                "INSERT INTO telemetry_outbox(event_id, payload_json, occurred_at_ms, attempts, last_attempt_ms)
                 VALUES (?1, ?2, ?3, 5, ?4)",
                params![ev.event_id, payload, now_ms - 10_000 + i as i64, now_ms - 1_000],
            )
            .unwrap();
        }
        tx.commit().unwrap();

        TelemetryRepository::enqueue(&conn, &make_ev("fresh_1")).unwrap();
        TelemetryRepository::enqueue(&conn, &make_ev("fresh_2")).unwrap();

        let batch = TelemetryRepository::peek_batch_at(&conn, 10, now_ms).unwrap();
        let ids: Vec<&str> = batch.iter().map(|(_, e)| e.event_id.as_str()).collect();
        assert_eq!(ids, vec!["fresh_1", "fresh_2"]);
    }
}
