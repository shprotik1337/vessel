use crate::model::TrackRef;
use anyhow::{Context, Result};
use rusqlite::Connection;

/// RAII-гард атомарного WAL-снимка чтения (`BEGIN DEFERRED` → `ROLLBACK`).
/// Гарантирует, что многозапросные чтения (`PlaylistRepository::list`, `QueueRepository::load`)
/// на RO-пуле видят единый согласованный снимок БД без гонки с writer-транзакциями.
pub(crate) struct ReadSnapshotGuard<'a> {
    conn: &'a Connection,
    active: bool,
}

impl<'a> ReadSnapshotGuard<'a> {
    pub(crate) fn begin(conn: &'a Connection) -> Result<Self> {
        if conn.is_autocommit() {
            conn.execute_batch("BEGIN DEFERRED;")?;
            Ok(Self { conn, active: true })
        } else {
            Ok(Self {
                conn,
                active: false,
            })
        }
    }
}

impl Drop for ReadSnapshotGuard<'_> {
    fn drop(&mut self) {
        if self.active && !self.conn.is_autocommit() {
            let _ = self.conn.execute_batch("ROLLBACK;");
        }
    }
}

pub fn encode_track(track: &TrackRef) -> Result<String> {
    serde_json::to_string(track).context("Не удалось сохранить трек")
}

pub fn decode_track(value: &str) -> Result<TrackRef> {
    serde_json::from_str(value).context("В БД найден повреждённый трек")
}

/// Forward-compatible декодирование трека из SQLite: неизвестный провайдер из более новой
/// версии или повреждённая запись пропускаются с предупреждением в лог, не роняя запуск ядра.
pub fn decode_track_opt(value: &str) -> Option<TrackRef> {
    match decode_track(value) {
        Ok(track) => Some(track),
        Err(err) => {
            crate::log_message(&format!(
                "[storage] пропускаем неподдерживаемый/повреждённый трек в БД: {err:#}"
            ));
            None
        }
    }
}

pub fn load_track_column(
    connection: &Connection,
    query: &str,
    params: &[&dyn rusqlite::ToSql],
) -> Result<Vec<TrackRef>> {
    let mut statement = connection.prepare(query)?;
    let rows = statement.query_map(params, |row| row.get::<_, String>(0))?;
    let mut tracks = Vec::new();
    for row in rows {
        if let Some(track) = decode_track_opt(&row?) {
            tracks.push(track);
        }
    }
    Ok(tracks)
}
