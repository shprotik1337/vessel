use anyhow::Result;
use rusqlite::Connection;

const MAX_CACHE_ROW_AGE_SECS: i64 = 24 * 60 * 60;
const MAX_CACHE_ROWS: i64 = 128;

pub struct RecommendationCacheRepository;

impl RecommendationCacheRepository {
    pub fn get(connection: &Connection, key: &str, max_age_secs: i64) -> Result<Option<String>> {
        let now = chrono::Utc::now().timestamp();
        let min_updated = now - max_age_secs;
        let mut statement = connection.prepare_cached(
            "SELECT payload_json FROM recommendation_cache WHERE key = ?1 AND updated_at >= ?2",
        )?;
        let mut rows = statement.query(rusqlite::params![key, min_updated])?;
        if let Some(row) = rows.next()? {
            Ok(Some(row.get(0)?))
        } else {
            Ok(None)
        }
    }

    pub fn set(connection: &Connection, key: &str, payload_json: &str) -> Result<()> {
        let now = chrono::Utc::now().timestamp();
        let mut stmt = connection.prepare_cached(
            "INSERT INTO recommendation_cache (key, payload_json, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET payload_json = excluded.payload_json, updated_at = excluded.updated_at",
        )?;
        stmt.execute(rusqlite::params![key, payload_json, now])?;

        // Прунинг устаревших и лишних записей кэша рекомендаций (предотвращает бесконечный рост таблицы).
        let expire_before = now - MAX_CACHE_ROW_AGE_SECS;
        let _ = connection.execute(
            "DELETE FROM recommendation_cache WHERE updated_at < ?1",
            rusqlite::params![expire_before],
        );
        let _ = connection.execute(
            "DELETE FROM recommendation_cache WHERE key NOT IN (
                 SELECT key FROM recommendation_cache ORDER BY updated_at DESC LIMIT ?1
             )",
            rusqlite::params![MAX_CACHE_ROWS],
        );
        Ok(())
    }

    pub fn clear(connection: &Connection) -> Result<()> {
        connection.execute("DELETE FROM recommendation_cache", [])?;
        Ok(())
    }
}
