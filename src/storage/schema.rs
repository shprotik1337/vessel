use anyhow::Result;
use rusqlite::Connection;

/// Текущая версия схемы клиентской БД `library.sqlite3`.
/// Увеличивать строго вместе с добавлением нового идемпотентного шага миграции `migrate_to_vN`.
pub const CURRENT_SCHEMA_VERSION: i64 = 7;

fn current_schema_version(connection: &Connection) -> i64 {
    connection
        .query_row(
            "SELECT version FROM schema_meta ORDER BY rowid DESC LIMIT 1",
            [],
            |row| row.get::<_, i64>(0),
        )
        .unwrap_or(0)
}

fn set_schema_version(connection: &Connection, version: i64) -> Result<()> {
    let updated = connection.execute("UPDATE schema_meta SET version = ?1", [version])?;
    if updated == 0 {
        connection.execute("INSERT INTO schema_meta(version) VALUES (?1)", [version])?;
    }
    Ok(())
}

fn table_columns(connection: &Connection, table: &str) -> Result<Vec<String>> {
    let sql = format!("PRAGMA table_info({table})");
    let mut stmt = connection.prepare(&sql)?;
    let cols = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(cols)
}

pub fn initialize_schema(connection: &Connection) -> Result<()> {
    connection.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS schema_meta (
            version INTEGER NOT NULL
        );
        ",
    )?;

    let mut version = current_schema_version(connection);
    if version > CURRENT_SCHEMA_VERSION {
        anyhow::bail!(
            "База данных создана более новой версией Vessel (schema v{version}, поддерживается до v{CURRENT_SCHEMA_VERSION}). Обновите приложение."
        );
    }
    let has_telemetry_meta_table: bool = connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'telemetry_meta')",
            [],
            |row| row.get::<_, i64>(0),
        )?
        != 0;
    let has_v3_flag = if has_telemetry_meta_table {
        rusqlite::OptionalExtension::optional(connection.query_row(
            "SELECT 1 FROM telemetry_meta WHERE key = 'migrated_playlists_public_v3'",
            [],
            |_| Ok(()),
        ))?
        .is_some()
    } else {
        false
    };
    if version == CURRENT_SCHEMA_VERSION && has_v3_flag {
        return Ok(());
    }

    let existing_user_tables: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name != 'schema_meta' AND name NOT LIKE 'sqlite_%'",
            [],
            |row| row.get(0),
        )
        .unwrap_or(0);

    // Абсолютно новая БД: создаём сразу актуальную схему v4 без прогона исторических миграций
    if version < 1 && existing_user_tables == 0 {
        connection.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS playlists (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                description TEXT NOT NULL,
                source_url TEXT,
                cover_url TEXT,
                created_at_ms INTEGER NOT NULL,
                updated_at_ms INTEGER NOT NULL,
                position INTEGER,
                is_album INTEGER NOT NULL DEFAULT 0,
                artist_name TEXT,
                author_url TEXT,
                is_public INTEGER NOT NULL DEFAULT 1
            );
            CREATE TABLE IF NOT EXISTS playlist_tracks (
                playlist_id TEXT NOT NULL,
                position INTEGER NOT NULL,
                provider_key TEXT NOT NULL,
                track_json TEXT NOT NULL,
                added_at_ms INTEGER,
                PRIMARY KEY (playlist_id, position),
                FOREIGN KEY (playlist_id) REFERENCES playlists(id) ON DELETE CASCADE
            );
            CREATE UNIQUE INDEX IF NOT EXISTS idx_playlist_track_provider
                ON playlist_tracks(playlist_id, provider_key);

            CREATE TABLE IF NOT EXISTS library_tracks (
                provider_key TEXT PRIMARY KEY,
                canonical_key TEXT NOT NULL,
                track_json TEXT NOT NULL,
                liked_at_ms INTEGER NOT NULL,
                sort_position INTEGER
            );
            CREATE INDEX IF NOT EXISTS idx_library_canonical
                ON library_tracks(canonical_key);

            CREATE TABLE IF NOT EXISTS history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                provider_key TEXT NOT NULL,
                track_json TEXT NOT NULL,
                played_at_ms INTEGER NOT NULL,
                completed INTEGER NOT NULL,
                skipped INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_history_played
                ON history(played_at_ms DESC);

            CREATE TABLE IF NOT EXISTS queue_tracks (
                position INTEGER PRIMARY KEY,
                track_json TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS queue_state (
                singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
                current_index INTEGER,
                shuffle INTEGER NOT NULL,
                repeat_mode TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS recommendation_cache (
                key TEXT PRIMARY KEY,
                payload_json TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS followed_artists (
                id TEXT NOT NULL,
                provider TEXT NOT NULL,
                name TEXT NOT NULL,
                avatar_url TEXT,
                header_image_url TEXT,
                monthly_listeners INTEGER,
                verified INTEGER NOT NULL DEFAULT 0,
                added_at_ms INTEGER NOT NULL,
                PRIMARY KEY (provider, id)
            );
            CREATE INDEX IF NOT EXISTS idx_followed_artists_provider
                ON followed_artists(provider);
            CREATE INDEX IF NOT EXISTS idx_followed_artists_added
                ON followed_artists(added_at_ms DESC);

            CREATE TABLE IF NOT EXISTS pending_artist_deletions (
                user_id TEXT NOT NULL,
                provider TEXT NOT NULL,
                artist_id TEXT NOT NULL,
                created_at_ms INTEGER NOT NULL,
                PRIMARY KEY (user_id, provider, artist_id)
            );
            CREATE INDEX IF NOT EXISTS idx_pending_artist_deletions_user
                ON pending_artist_deletions(user_id);

            CREATE TABLE IF NOT EXISTS pending_library_imports (
                user_id TEXT NOT NULL,
                provider_key TEXT NOT NULL,
                track_json TEXT NOT NULL,
                liked_at_ms INTEGER NOT NULL,
                PRIMARY KEY (user_id, provider_key)
            );
            CREATE INDEX IF NOT EXISTS idx_pending_library_imports_user
                ON pending_library_imports(user_id, liked_at_ms DESC);

            CREATE TABLE IF NOT EXISTS local_tracks (
                id TEXT PRIMARY KEY,
                file_path TEXT NOT NULL UNIQUE,
                track_json TEXT NOT NULL,
                added_at_ms INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_local_tracks_added
                ON local_tracks(added_at_ms DESC);

            CREATE TABLE IF NOT EXISTS telemetry_outbox (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                event_id TEXT NOT NULL UNIQUE,
                payload_json TEXT NOT NULL,
                occurred_at_ms INTEGER NOT NULL,
                attempts INTEGER NOT NULL DEFAULT 0,
                last_attempt_ms INTEGER
            );
            CREATE INDEX IF NOT EXISTS idx_telemetry_outbox_time
                ON telemetry_outbox(occurred_at_ms ASC, id ASC);

            CREATE TABLE IF NOT EXISTS telemetry_meta (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            ",
        )?;
        // Новая БД сразу получает актуальную схему со всеми колонками и составным PK.
        connection.execute(
            "INSERT OR IGNORE INTO telemetry_meta (key, value) VALUES ('migrated_playlists_public_v3', '1')",
            [],
        )?;
        set_schema_version(connection, CURRENT_SCHEMA_VERSION)?;
        return Ok(());
    }

    // Гарантируем наличие всех таблиц при обновлении legacy-БД без schema_meta или с v1
    connection.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS playlists (
            id TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            description TEXT NOT NULL,
            source_url TEXT,
            cover_url TEXT,
            created_at_ms INTEGER NOT NULL,
            updated_at_ms INTEGER NOT NULL,
            position INTEGER,
            is_album INTEGER NOT NULL DEFAULT 0,
            artist_name TEXT,
            author_url TEXT,
            is_public INTEGER NOT NULL DEFAULT 1
        );
        CREATE TABLE IF NOT EXISTS playlist_tracks (
            playlist_id TEXT NOT NULL,
            position INTEGER NOT NULL,
            provider_key TEXT NOT NULL,
            track_json TEXT NOT NULL,
            added_at_ms INTEGER,
            PRIMARY KEY (playlist_id, position),
            FOREIGN KEY (playlist_id) REFERENCES playlists(id) ON DELETE CASCADE
        );
        CREATE UNIQUE INDEX IF NOT EXISTS idx_playlist_track_provider
            ON playlist_tracks(playlist_id, provider_key);
        CREATE TABLE IF NOT EXISTS library_tracks (
            provider_key TEXT PRIMARY KEY,
            canonical_key TEXT NOT NULL,
            track_json TEXT NOT NULL,
            liked_at_ms INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_library_canonical
            ON library_tracks(canonical_key);
        CREATE TABLE IF NOT EXISTS history (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            provider_key TEXT NOT NULL,
            track_json TEXT NOT NULL,
            played_at_ms INTEGER NOT NULL,
            completed INTEGER NOT NULL,
            skipped INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_history_played
            ON history(played_at_ms DESC);
        CREATE TABLE IF NOT EXISTS queue_tracks (
            position INTEGER PRIMARY KEY,
            track_json TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS queue_state (
            singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
            current_index INTEGER,
            shuffle INTEGER NOT NULL,
            repeat_mode TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS recommendation_cache (
            key TEXT PRIMARY KEY,
            payload_json TEXT NOT NULL,
            updated_at INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS followed_artists (
            id TEXT NOT NULL,
            provider TEXT NOT NULL,
            name TEXT NOT NULL,
            avatar_url TEXT,
            header_image_url TEXT,
            monthly_listeners INTEGER,
            verified INTEGER NOT NULL DEFAULT 0,
            added_at_ms INTEGER NOT NULL,
            PRIMARY KEY (provider, id)
        );
        CREATE INDEX IF NOT EXISTS idx_followed_artists_provider
            ON followed_artists(provider);
        CREATE INDEX IF NOT EXISTS idx_followed_artists_added
            ON followed_artists(added_at_ms DESC);
        CREATE TABLE IF NOT EXISTS pending_artist_deletions (
            user_id TEXT NOT NULL,
            provider TEXT NOT NULL,
            artist_id TEXT NOT NULL,
            created_at_ms INTEGER NOT NULL,
            PRIMARY KEY (user_id, provider, artist_id)
        );
        CREATE INDEX IF NOT EXISTS idx_pending_artist_deletions_user
            ON pending_artist_deletions(user_id);
        CREATE TABLE IF NOT EXISTS pending_library_imports (
            user_id TEXT NOT NULL,
            provider_key TEXT NOT NULL,
            track_json TEXT NOT NULL,
            liked_at_ms INTEGER NOT NULL,
            PRIMARY KEY (user_id, provider_key)
        );
        CREATE INDEX IF NOT EXISTS idx_pending_library_imports_user
            ON pending_library_imports(user_id, liked_at_ms DESC);
        CREATE TABLE IF NOT EXISTS local_tracks (
            id TEXT PRIMARY KEY,
            file_path TEXT NOT NULL UNIQUE,
            track_json TEXT NOT NULL,
            added_at_ms INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_local_tracks_added
            ON local_tracks(added_at_ms DESC);
        CREATE TABLE IF NOT EXISTS telemetry_outbox (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            event_id TEXT NOT NULL UNIQUE,
            payload_json TEXT NOT NULL,
            occurred_at_ms INTEGER NOT NULL,
            attempts INTEGER NOT NULL DEFAULT 0,
            last_attempt_ms INTEGER
        );
        CREATE INDEX IF NOT EXISTS idx_telemetry_outbox_time
            ON telemetry_outbox(occurred_at_ms ASC, id ASC);
        CREATE TABLE IF NOT EXISTS telemetry_meta (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
        ",
    )?;

    // Миграция v1 -> v2: расширение колонок playlists / playlist_tracks и разметка альбомов
    if version < 2 {
        let tx = connection.unchecked_transaction()?;
        let playlist_columns = table_columns(&tx, "playlists")?;
        if !playlist_columns.iter().any(|name| name == "cover_url") {
            tx.execute("ALTER TABLE playlists ADD COLUMN cover_url TEXT", [])?;
        }
        if !playlist_columns.iter().any(|name| name == "position") {
            tx.execute("ALTER TABLE playlists ADD COLUMN position INTEGER", [])?;
        }
        if !playlist_columns.iter().any(|name| name == "is_album") {
            tx.execute(
                "ALTER TABLE playlists ADD COLUMN is_album INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
        }
        if !playlist_columns.iter().any(|name| name == "artist_name") {
            tx.execute("ALTER TABLE playlists ADD COLUMN artist_name TEXT", [])?;
        }
        if !playlist_columns.iter().any(|name| name == "author_url") {
            tx.execute("ALTER TABLE playlists ADD COLUMN author_url TEXT", [])?;
        }
        if !playlist_columns.iter().any(|name| name == "is_public") {
            tx.execute(
                "ALTER TABLE playlists ADD COLUMN is_public INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
        }

        let track_columns = table_columns(&tx, "playlist_tracks")?;
        if !track_columns.iter().any(|name| name == "added_at_ms") {
            tx.execute(
                "ALTER TABLE playlist_tracks ADD COLUMN added_at_ms INTEGER",
                [],
            )?;
        }

        tx.execute(
            "UPDATE playlists SET is_album = 1 WHERE is_album = 0 AND (source_url LIKE '%/album/%' OR source_url LIKE '%/album' OR source_url LIKE 'spotify:album:%' OR source_url LIKE '%browse/MPRE%' OR source_url LIKE '%browse/mpre%' OR source_url LIKE '%list=OLAK5uy_%')",
            [],
        )?;

        set_schema_version(&tx, 2)?;
        tx.commit()?;
        version = 2;
    }

    // Миграция v2 -> v3: публичность обычных плейлистов и защита приватных ссылок/альбомов
    if version < 3 || !has_v3_flag {
        let already_migrated_v3: Option<String> = rusqlite::OptionalExtension::optional(
            connection.query_row(
                "SELECT value FROM telemetry_meta WHERE key = 'migrated_playlists_public_v3'",
                [],
                |r| r.get(0),
            ),
        )?;
        if already_migrated_v3.is_none() {
            let tx = connection.unchecked_transaction()?;
            tx.execute(
                "UPDATE playlists SET is_public = 0 WHERE is_album = 1 AND is_public = 1",
                [],
            )?;
            let opened_priv: Vec<(String, String)> = {
                let mut stmt = tx.prepare(
                    "SELECT id, source_url FROM playlists WHERE is_public = 1 AND source_url IS NOT NULL",
                )?;
                let rows = stmt
                    .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
                    .collect::<std::result::Result<Vec<_>, _>>()?;
                rows
            };
            for (id, source_url) in opened_priv {
                if crate::model::is_private_external_playlist_url_str(&source_url) {
                    tx.execute(
                        "UPDATE playlists SET is_public = 0 WHERE id = ?1",
                        rusqlite::params![id],
                    )?;
                }
            }
            let candidates: Vec<(String, String, Option<String>)> = {
                let mut stmt = tx.prepare(
                    "SELECT id, title, source_url FROM playlists WHERE is_public = 0 AND is_album = 0",
                )?;
                let rows = stmt
                    .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
                    .collect::<std::result::Result<Vec<_>, _>>()?;
                rows
            };
            for (id, title, source_url) in candidates {
                let clean_source = source_url
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let is_priv = match clean_source {
                    Some(url) => crate::model::is_private_external_playlist_url_str(url),
                    None => crate::model::is_private_playlist_title(&title),
                };
                if is_priv {
                    continue;
                }
                tx.execute(
                    "UPDATE playlists SET is_public = 1 WHERE id = ?1",
                    rusqlite::params![id],
                )?;
            }
            tx.execute(
                "INSERT OR IGNORE INTO telemetry_meta (key, value) VALUES ('migrated_playlists_public_v3', '1')",
                [],
            )?;
            if version < 3 {
                set_schema_version(&tx, 3)?;
            }
            tx.commit()?;
        } else if version < 3 {
            set_schema_version(connection, 3)?;
        }
        if version < 3 {
            version = 3;
        }
    }

    // Миграция v3 -> v4: составной PRIMARY KEY (provider, id) для followed_artists
    if version < 4 {
        let followed_pk_count: usize = connection
            .prepare("PRAGMA table_info(followed_artists)")?
            .query_map([], |row| row.get::<_, i64>(5))?
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .filter(|&pk| pk > 0)
            .count();
        if followed_pk_count < 2 {
            let tx = connection.unchecked_transaction()?;
            tx.execute_batch(
                "
                CREATE TABLE followed_artists_new (
                    id TEXT NOT NULL,
                    provider TEXT NOT NULL,
                    name TEXT NOT NULL,
                    avatar_url TEXT,
                    header_image_url TEXT,
                    monthly_listeners INTEGER,
                    verified INTEGER NOT NULL DEFAULT 0,
                    added_at_ms INTEGER NOT NULL,
                    PRIMARY KEY (provider, id)
                );
                INSERT OR REPLACE INTO followed_artists_new (
                    id, provider, name, avatar_url, header_image_url, monthly_listeners, verified, added_at_ms
                )
                SELECT id, provider, name, avatar_url, header_image_url, monthly_listeners, verified, added_at_ms
                FROM followed_artists;
                DROP TABLE followed_artists;
                ALTER TABLE followed_artists_new RENAME TO followed_artists;
                CREATE INDEX IF NOT EXISTS idx_followed_artists_provider
                    ON followed_artists(provider);
                CREATE INDEX IF NOT EXISTS idx_followed_artists_added
                    ON followed_artists(added_at_ms DESC);
                ",
            )?;
            set_schema_version(&tx, 4)?;
            tx.commit()?;
        } else {
            set_schema_version(connection, 4)?;
        }
        version = 4;
    }

    // Миграция v4 -> v5: отдельная колонка `sort_position` в `library_tracks`
    // (ручная сортировка больше не портит реальные timestamps `liked_at_ms`).
    if version < 5 {
        let tx = connection.unchecked_transaction()?;
        let lib_cols = table_columns(&tx, "library_tracks")?;
        if !lib_cols.iter().any(|name| name == "sort_position") {
            tx.execute(
                "ALTER TABLE library_tracks ADD COLUMN sort_position INTEGER",
                [],
            )?;
        }
        set_schema_version(&tx, 5)?;
        tx.commit()?;
    }

    // Миграция v5 -> v6: унификация строкового идентификатора Яндекс Музыки ('yandex' -> 'yandex_music')
    // в `followed_artists` и `pending_artist_deletions` (Single Source of Truth, Спринт D1).
    if version < 6 {
        let tx = connection.unchecked_transaction()?;
        tx.execute_batch(
            "
            INSERT OR IGNORE INTO followed_artists (
                id, provider, name, avatar_url, header_image_url, monthly_listeners, verified, added_at_ms
            )
            SELECT id, 'yandex_music', name, avatar_url, header_image_url, monthly_listeners, verified, added_at_ms
            FROM followed_artists
            WHERE provider = 'yandex';
            DELETE FROM followed_artists WHERE provider = 'yandex';

            INSERT OR IGNORE INTO pending_artist_deletions (user_id, provider, artist_id, created_at_ms)
            SELECT user_id, 'yandex_music', artist_id, created_at_ms
            FROM pending_artist_deletions
            WHERE provider = 'yandex';
            DELETE FROM pending_artist_deletions WHERE provider = 'yandex';
            ",
        )?;
        set_schema_version(&tx, 6)?;
        tx.commit()?;
    }

    // Миграция v6 -> v7: очередь недоотправленных в облако импортов избранного `pending_library_imports`.
    if version < 7 {
        let tx = connection.unchecked_transaction()?;
        tx.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS pending_library_imports (
                user_id TEXT NOT NULL,
                provider_key TEXT NOT NULL,
                track_json TEXT NOT NULL,
                liked_at_ms INTEGER NOT NULL,
                PRIMARY KEY (user_id, provider_key)
            );
            CREATE INDEX IF NOT EXISTS idx_pending_library_imports_user
                ON pending_library_imports(user_id, liked_at_ms DESC);
            ",
        )?;
        set_schema_version(&tx, 7)?;
        tx.commit()?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_schema_starts_at_current_version_and_is_idempotent() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_schema(&conn).unwrap();
        assert_eq!(current_schema_version(&conn), CURRENT_SCHEMA_VERSION);
        // Повторный запуск мгновенно завершается без ошибок
        initialize_schema(&conn).unwrap();
        assert_eq!(current_schema_version(&conn), CURRENT_SCHEMA_VERSION);
    }

    #[test]
    fn legacy_v1_database_migrates_cleanly_to_current_version() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "
            CREATE TABLE schema_meta (version INTEGER NOT NULL);
            INSERT INTO schema_meta(version) VALUES (1);
            CREATE TABLE playlists (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                description TEXT NOT NULL,
                source_url TEXT,
                created_at_ms INTEGER NOT NULL,
                updated_at_ms INTEGER NOT NULL
            );
            CREATE TABLE playlist_tracks (
                playlist_id TEXT NOT NULL,
                position INTEGER NOT NULL,
                provider_key TEXT NOT NULL,
                track_json TEXT NOT NULL,
                PRIMARY KEY (playlist_id, position)
            );
            CREATE TABLE followed_artists (
                id TEXT PRIMARY KEY,
                provider TEXT NOT NULL,
                name TEXT NOT NULL,
                avatar_url TEXT,
                header_image_url TEXT,
                monthly_listeners INTEGER,
                verified INTEGER NOT NULL DEFAULT 0,
                added_at_ms INTEGER NOT NULL
            );
            INSERT INTO playlists(id, title, description, source_url, created_at_ms, updated_at_ms)
            VALUES ('00000000-0000-0000-0000-000000000001', 'Мой плейлист', '', NULL, 1, 1);
            INSERT INTO followed_artists(id, provider, name, added_at_ms)
            VALUES ('42', 'deezer', 'Artist', 100);
            ",
        )
        .unwrap();

        initialize_schema(&conn).unwrap();
        assert_eq!(current_schema_version(&conn), CURRENT_SCHEMA_VERSION);

        let is_public: i64 = conn
            .query_row(
                "SELECT is_public FROM playlists WHERE id = '00000000-0000-0000-0000-000000000001'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(is_public, 1);

        // Составной PK (provider, id) позволяет тот же id для другого провайдера
        conn.execute(
            "INSERT INTO followed_artists(id, provider, name, added_at_ms) VALUES ('42', 'yandex_music', 'Artist YA', 200)",
            [],
        )
        .unwrap();
    }
}
