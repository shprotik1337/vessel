use crate::model::{TrackOrigin, TrackRef};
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

/// Сериализует трек для постоянных коллекций (Избранное, плейлисты, история),
/// всегда сбрасывая эфемерный маркер очереди `origin` в `TrackOrigin::Original`.
pub fn encode_persisted_track(track: &TrackRef) -> Result<String> {
    if track.origin == TrackOrigin::Original {
        encode_track(track)
    } else {
        let mut clean = track.clone();
        clean.origin = TrackOrigin::Original;
        encode_track(&clean)
    }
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

/// Декодирует трек из постоянной коллекции (Избранное, плейлисты, история),
/// гарантируя `origin = TrackOrigin::Original` для исцеления уже сохранённых строк.
pub fn decode_persisted_track_opt(value: &str) -> Option<TrackRef> {
    decode_track_opt(value).map(|mut track| {
        track.origin = TrackOrigin::Original;
        track
    })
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

pub fn load_persisted_track_column(
    connection: &Connection,
    query: &str,
    params: &[&dyn rusqlite::ToSql],
) -> Result<Vec<TrackRef>> {
    let mut tracks = load_track_column(connection, query, params)?;
    for track in &mut tracks {
        track.origin = TrackOrigin::Original;
    }
    Ok(tracks)
}
