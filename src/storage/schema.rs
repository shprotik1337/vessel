use anyhow::Result;
use rusqlite::Connection;

pub fn initialize_schema(connection: &Connection) -> Result<()> {
    connection.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS schema_meta (
            version INTEGER NOT NULL
        );
        INSERT INTO schema_meta(version)
        SELECT 1 WHERE NOT EXISTS (SELECT 1 FROM schema_meta);

        CREATE TABLE IF NOT EXISTS playlists (
            id TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            description TEXT NOT NULL,
            source_url TEXT,
            cover_url TEXT,
            created_at_ms INTEGER NOT NULL,
            updated_at_ms INTEGER NOT NULL,
            is_public INTEGER NOT NULL DEFAULT 1
        );
        CREATE TABLE IF NOT EXISTS playlist_tracks (
            playlist_id TEXT NOT NULL,
            position INTEGER NOT NULL,
            provider_key TEXT NOT NULL,
            track_json TEXT NOT NULL,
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

    // Миграция: колонка cover_url для обложек плейлистов
    let has_cover = connection
        .prepare("PRAGMA table_info(playlists)")?
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<Result<Vec<_>, _>>()?
        .iter()
        .any(|name| name == "cover_url");
    if !has_cover {
        connection.execute("ALTER TABLE playlists ADD COLUMN cover_url TEXT", [])?;
    }

    // Миграция: колонка position для ручного порядка плейлистов
    let playlist_columns = connection
        .prepare("PRAGMA table_info(playlists)")?
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<Result<Vec<_>, _>>()?;
    if !playlist_columns.iter().any(|name| name == "position") {
        connection.execute("ALTER TABLE playlists ADD COLUMN position INTEGER", [])?;
    }

    // Миграция: колонки is_album и artist_name для разделения альбомов и плейлистов
    if !playlist_columns.iter().any(|name| name == "is_album") {
        connection.execute(
            "ALTER TABLE playlists ADD COLUMN is_album INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    if !playlist_columns.iter().any(|name| name == "artist_name") {
        connection.execute("ALTER TABLE playlists ADD COLUMN artist_name TEXT", [])?;
    }
    if !playlist_columns.iter().any(|name| name == "is_public") {
        connection.execute(
            "ALTER TABLE playlists ADD COLUMN is_public INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }

    // Автоматически размечаем уже импортированные альбомы до миграции публичности
    let _ = connection.execute(
        "UPDATE playlists SET is_album = 1 WHERE is_album = 0 AND (source_url LIKE '%/album/%' OR source_url LIKE '%/album' OR source_url LIKE 'spotify:album:%' OR source_url LIKE '%browse/MPRE%' OR source_url LIKE '%browse/mpre%' OR source_url LIKE '%list=OLAK5uy_%')",
        [],
    );

    // Миграция v3: все обычные пользовательские и публичные внешние плейлисты открыты по умолчанию,
    // а альбомы, «Лайки/Liked/Любимые» (только без source_url) и приватные внешние ссылки остаются приватными.
    let already_migrated_v3: Option<String> = connection
        .query_row(
            "SELECT value FROM telemetry_meta WHERE key = 'migrated_playlists_public_v3'",
            [],
            |r| r.get(0),
        )
        .ok();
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
                .filter_map(Result::ok)
                .collect();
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
                .filter_map(Result::ok)
                .collect();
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
        tx.commit()?;
    }

    // Миграция: колонка added_at_ms для даты добавления трека в плейлист
    let track_columns = connection
        .prepare("PRAGMA table_info(playlist_tracks)")?
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<Result<Vec<_>, _>>()?;
    if !track_columns.iter().any(|name| name == "added_at_ms") {
        connection.execute(
            "ALTER TABLE playlist_tracks ADD COLUMN added_at_ms INTEGER",
            [],
        )?;
    }

    // Миграция: составной PRIMARY KEY (provider, id) для followed_artists,
    // чтобы одинаковые числовые ID артистов разных провайдеров (Deezer, Yandex Music) не перезаписывали друг друга.
    let followed_pk_count: usize = connection
        .prepare("PRAGMA table_info(followed_artists)")?
        .query_map([], |row| row.get::<_, i64>(5))?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter(|&pk| pk > 0)
        .count();
    if followed_pk_count < 2 {
        connection.execute_batch(
            "
            BEGIN IMMEDIATE;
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
            COMMIT;
            ",
        )?;
    }
    Ok(())
}
