use anyhow::Result;
use rusqlite::{Connection, params};
use url::Url;

use crate::model::{FollowedArtist, ProviderKind};

fn sanitize_artist_media_url(url: Option<&Url>) -> Option<String> {
    url.filter(|u| {
        u.scheme() == "https" && u.username().is_empty() && u.password().is_none()
    })
    .map(ToString::to_string)
}

fn parse_safe_artist_media_url(raw: Option<String>) -> Option<Url> {
    raw.and_then(|u| Url::parse(&u).ok()).filter(|u| {
        u.scheme() == "https" && u.username().is_empty() && u.password().is_none()
    })
}

pub struct FollowedArtistsRepository;

impl FollowedArtistsRepository {
    pub fn save(connection: &Connection, artist: &FollowedArtist) -> Result<()> {
        connection.execute(
            "
            INSERT INTO followed_artists (
                id, provider, name, avatar_url, header_image_url, monthly_listeners, verified, added_at_ms
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
            ON CONFLICT(provider, id) DO UPDATE SET
                name = excluded.name,
                avatar_url = excluded.avatar_url,
                header_image_url = excluded.header_image_url,
                monthly_listeners = excluded.monthly_listeners,
                verified = excluded.verified,
                added_at_ms = excluded.added_at_ms
            ",
            params![
                artist.id,
                artist.provider.as_str(),
                artist.name,
                sanitize_artist_media_url(artist.avatar_url.as_ref()),
                sanitize_artist_media_url(artist.header_image_url.as_ref()),
                artist.monthly_listeners.map(|v| v as i64),
                if artist.verified { 1 } else { 0 },
                artist.added_at_ms,
            ],
        )?;
        Ok(())
    }

    pub fn delete(connection: &Connection, id: &str) -> Result<bool> {
        let changed = connection.execute("DELETE FROM followed_artists WHERE id = ?1", [id])?;
        Ok(changed > 0)
    }

    pub fn delete_by_provider(
        connection: &Connection,
        provider: ProviderKind,
        id: &str,
    ) -> Result<bool> {
        let mut changed = connection.execute(
            "DELETE FROM followed_artists WHERE provider = ?1 AND id = ?2",
            params![provider.as_str(), id],
        )?;
        for alias in provider.descriptor().aliases {
            changed += connection.execute(
                "DELETE FROM followed_artists WHERE LOWER(TRIM(provider)) = ?1 AND id = ?2",
                params![alias, id],
            )?;
        }
        Ok(changed > 0)
    }

    fn map_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<FollowedArtist> {
        let id: String = row.get(0)?;
        let provider_str: String = row.get(1)?;
        let name: String = row.get(2)?;
        let avatar_url_str: Option<String> = row.get(3)?;
        let header_image_url_str: Option<String> = row.get(4)?;
        let monthly_listeners: Option<i64> = row.get(5)?;
        let verified_int: i64 = row.get(6)?;
        let added_at_ms: i64 = row.get(7)?;

        let provider = ProviderKind::parse(&provider_str).ok_or_else(|| {
            rusqlite::Error::FromSqlConversionFailure(
                1,
                rusqlite::types::Type::Text,
                format!("неизвестный провайдер в followed_artists: {provider_str}").into(),
            )
        })?;

        let avatar_url = parse_safe_artist_media_url(avatar_url_str);
        let header_image_url = parse_safe_artist_media_url(header_image_url_str);

        Ok(FollowedArtist {
            id,
            provider,
            name,
            avatar_url,
            header_image_url,
            monthly_listeners: monthly_listeners.map(|v| v.max(0) as u64),
            verified: verified_int != 0,
            added_at_ms,
        })
    }

    pub fn get(connection: &Connection, id: &str) -> Result<Option<FollowedArtist>> {
        let mut statement = connection.prepare(
            "
            SELECT id, provider, name, avatar_url, header_image_url, monthly_listeners, verified, added_at_ms
            FROM followed_artists
            WHERE id = ?1
            ORDER BY added_at_ms DESC
            LIMIT 1
            ",
        )?;
        let mut rows = statement.query_map([id], Self::map_row)?;

        if let Some(row) = rows.next() {
            Ok(Some(row?))
        } else {
            Ok(None)
        }
    }

    pub fn get_by_provider(
        connection: &Connection,
        provider: ProviderKind,
        id: &str,
    ) -> Result<Option<FollowedArtist>> {
        let mut statement = connection.prepare(
            "
            SELECT id, provider, name, avatar_url, header_image_url, monthly_listeners, verified, added_at_ms
            FROM followed_artists
            WHERE provider = ?1 AND id = ?2
            ",
        )?;
        let mut rows = statement.query_map(params![provider.as_str(), id], Self::map_row)?;
        if let Some(row) = rows.next() {
            return Ok(Some(row?));
        }
        drop(rows);
        drop(statement);

        let mut legacy_stmt = connection.prepare(
            "
            SELECT id, provider, name, avatar_url, header_image_url, monthly_listeners, verified, added_at_ms
            FROM followed_artists
            WHERE id = ?1
            ORDER BY added_at_ms DESC
            ",
        )?;
        let legacy_rows = legacy_stmt.query_map([id], |row| {
            let p_str: String = row.get(1)?;
            if ProviderKind::parse(&p_str) == Some(provider) {
                Self::map_row(row).map(Some)
            } else {
                Ok(None)
            }
        })?;
        for row in legacy_rows {
            if let Some(artist) = row? {
                return Ok(Some(artist));
            }
        }
        Ok(None)
    }

    /// Ищет подписку по точному `id`, а при отсутствии — по нормализованному имени артиста.
    pub fn find(
        connection: &Connection,
        id: &str,
        name: Option<&str>,
    ) -> Result<Option<FollowedArtist>> {
        if let Some(found) = Self::get(connection, id)? {
            return Ok(Some(found));
        }
        let Some(clean_name) = name.map(str::trim).filter(|s| !s.is_empty()) else {
            return Ok(None);
        };
        let mut statement = connection.prepare(
            "
            SELECT id, provider, name, avatar_url, header_image_url, monthly_listeners, verified, added_at_ms
            FROM followed_artists
            WHERE LOWER(TRIM(name)) = LOWER(TRIM(?1))
            ORDER BY added_at_ms DESC
            LIMIT 1
            ",
        )?;
        let mut rows = statement.query_map([clean_name], Self::map_row)?;
        if let Some(row) = rows.next() {
            Ok(Some(row?))
        } else {
            Ok(None)
        }
    }

    /// Возвращает все записи с указанным именем (без учёта регистра/пробелов),
    /// чтобы при отписке очищались и старые дубликаты от других провайдеров.
    pub fn find_all_by_name(connection: &Connection, name: &str) -> Result<Vec<FollowedArtist>> {
        let clean_name = name.trim();
        if clean_name.is_empty() {
            return Ok(Vec::new());
        }
        let mut statement = connection.prepare(
            "
            SELECT id, provider, name, avatar_url, header_image_url, monthly_listeners, verified, added_at_ms
            FROM followed_artists
            WHERE LOWER(TRIM(name)) = LOWER(TRIM(?1))
            ",
        )?;
        let rows = statement.query_map([clean_name], |row| {
            let p_str: String = row.get(1)?;
            if ProviderKind::parse(&p_str).is_some() {
                Self::map_row(row).map(Some)
            } else {
                Ok(None)
            }
        })?;
        let mut out = Vec::new();
        for row in rows {
            if let Some(artist) = row? {
                out.push(artist);
            }
        }
        Ok(out)
    }

    pub fn record_pending_deletion(
        connection: &Connection,
        user_id: &str,
        provider: &str,
        artist_id: &str,
        created_at_ms: i64,
    ) -> Result<()> {
        connection.execute(
            "INSERT INTO pending_artist_deletions (user_id, provider, artist_id, created_at_ms)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(user_id, provider, artist_id) DO UPDATE SET created_at_ms = excluded.created_at_ms",
            params![user_id, provider, artist_id, created_at_ms],
        )?;
        Ok(())
    }

    pub fn remove_pending_deletion(
        connection: &Connection,
        user_id: &str,
        provider: &str,
        artist_id: &str,
    ) -> Result<bool> {
        let changed = connection.execute(
            "DELETE FROM pending_artist_deletions WHERE user_id = ?1 AND provider = ?2 AND artist_id = ?3",
            params![user_id, provider, artist_id],
        )?;
        Ok(changed > 0)
    }

    pub fn list_pending_deletions(
        connection: &Connection,
        user_id: &str,
    ) -> Result<Vec<(String, String)>> {
        let mut statement = connection.prepare(
            "SELECT provider, artist_id FROM pending_artist_deletions WHERE user_id = ?1 ORDER BY created_at_ms ASC",
        )?;
        let rows = statement.query_map([user_id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut res = Vec::new();
        for r in rows {
            res.push(r?);
        }
        Ok(res)
    }

    pub fn clear_pending_deletions(connection: &Connection, user_id: &str) -> Result<usize> {
        let changed = connection.execute(
            "DELETE FROM pending_artist_deletions WHERE user_id = ?1",
            [user_id],
        )?;
        Ok(changed)
    }

    pub fn is_followed(connection: &Connection, id: &str) -> Result<bool> {
        let count: i64 = connection.query_row(
            "SELECT COUNT(1) FROM followed_artists WHERE id = ?1",
            [id],
            |row| row.get(0),
        )?;
        Ok(count > 0)
    }

    pub fn is_followed_by_provider(
        connection: &Connection,
        provider: ProviderKind,
        id: &str,
    ) -> Result<bool> {
        let count: i64 = connection.query_row(
            "SELECT COUNT(1) FROM followed_artists WHERE provider = ?1 AND id = ?2",
            params![provider.as_str(), id],
            |row| row.get(0),
        )?;
        Ok(count > 0)
    }

    pub fn list(connection: &Connection) -> Result<Vec<FollowedArtist>> {
        let mut statement = connection.prepare(
            "
            SELECT id, provider, name, avatar_url, header_image_url, monthly_listeners, verified, added_at_ms
            FROM followed_artists
            ORDER BY added_at_ms DESC, name COLLATE NOCASE
            ",
        )?;
        let rows = statement.query_map([], Self::map_row)?;

        let mut artists = Vec::new();
        for row in rows {
            artists.push(row?);
        }
        Ok(artists)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::schema::initialize_schema;
    use rusqlite::Connection;

    fn make_test_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        initialize_schema(&conn).unwrap();
        conn
    }

    #[test]
    fn test_followed_artists_repository_crud() {
        let conn = make_test_db();

        let artist = FollowedArtist {
            id: "aurora".to_string(),
            provider: ProviderKind::Spotify,
            name: "AURORA".to_string(),
            avatar_url: Some(Url::parse("https://example.com/aurora.png").unwrap()),
            header_image_url: None,
            monthly_listeners: Some(4_500_000),
            verified: true,
            added_at_ms: 1000,
        };

        // 1. Сохранение
        FollowedArtistsRepository::save(&conn, &artist).unwrap();

        // 2. Проверка существования и получение
        assert!(FollowedArtistsRepository::is_followed(&conn, "aurora").unwrap());
        let loaded = FollowedArtistsRepository::get(&conn, "aurora")
            .unwrap()
            .unwrap();
        assert_eq!(loaded.id, "aurora");
        assert_eq!(loaded.name, "AURORA");
        assert_eq!(loaded.provider, ProviderKind::Spotify);
        assert!(loaded.verified);

        // 3. Список
        let list = FollowedArtistsRepository::list(&conn).unwrap();
        assert_eq!(list.len(), 1);

        // 4. Удаление
        let deleted = FollowedArtistsRepository::delete(&conn, "aurora").unwrap();
        assert!(deleted);
        assert!(!FollowedArtistsRepository::is_followed(&conn, "aurora").unwrap());
        assert!(
            FollowedArtistsRepository::get(&conn, "aurora")
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn test_pending_artist_deletions_flow_and_isolation() {
        let conn = make_test_db();

        // 1. Добавляем ожидающие удаления для пользователя user_1
        FollowedArtistsRepository::record_pending_deletion(
            &conn, "user_1", "spotify", "art_1", 100,
        )
        .unwrap();
        FollowedArtistsRepository::record_pending_deletion(
            &conn,
            "user_1",
            "youtube_music",
            "art_2",
            200,
        )
        .unwrap();

        // 2. Добавляем удаление для другого пользователя user_2
        FollowedArtistsRepository::record_pending_deletion(
            &conn, "user_2", "spotify", "art_3", 300,
        )
        .unwrap();

        // 3. Проверяем изоляцию по user_id
        let user1_deletions =
            FollowedArtistsRepository::list_pending_deletions(&conn, "user_1").unwrap();
        assert_eq!(user1_deletions.len(), 2);
        assert_eq!(
            user1_deletions[0],
            ("spotify".to_string(), "art_1".to_string())
        );
        assert_eq!(
            user1_deletions[1],
            ("youtube_music".to_string(), "art_2".to_string())
        );

        let user2_deletions =
            FollowedArtistsRepository::list_pending_deletions(&conn, "user_2").unwrap();
        assert_eq!(user2_deletions.len(), 1);
        assert_eq!(
            user2_deletions[0],
            ("spotify".to_string(), "art_3".to_string())
        );

        // 4. Удаляем одну запись для user_1
        let removed =
            FollowedArtistsRepository::remove_pending_deletion(&conn, "user_1", "spotify", "art_1")
                .unwrap();
        assert!(removed);

        let user1_remaining =
            FollowedArtistsRepository::list_pending_deletions(&conn, "user_1").unwrap();
        assert_eq!(user1_remaining.len(), 1);
        assert_eq!(user1_remaining[0].1, "art_2");

        // 5. Очистка для user_1 не трогает user_2
        let cleared = FollowedArtistsRepository::clear_pending_deletions(&conn, "user_1").unwrap();
        assert_eq!(cleared, 1);
        assert!(
            FollowedArtistsRepository::list_pending_deletions(&conn, "user_1")
                .unwrap()
                .is_empty()
        );

        let user2_still_intact =
            FollowedArtistsRepository::list_pending_deletions(&conn, "user_2").unwrap();
        assert_eq!(user2_still_intact.len(), 1);
    }

    #[test]
    fn test_followed_artist_find_falls_back_to_normalized_name() {
        let conn = make_test_db();
        let artist = FollowedArtist {
            id: "spotify_carti_id".to_string(),
            provider: ProviderKind::Spotify,
            name: "Playboi Carti".to_string(),
            avatar_url: None,
            header_image_url: None,
            monthly_listeners: None,
            verified: true,
            added_at_ms: 500,
        };
        FollowedArtistsRepository::save(&conn, &artist).unwrap();

        let matched = FollowedArtistsRepository::find(
            &conn,
            "deezer_other_id",
            Some("  playboi carti "),
        )
        .unwrap()
        .expect("should find artist by normalized name");
        assert_eq!(matched.id, "spotify_carti_id");
        assert_eq!(matched.provider, ProviderKind::Spotify);

        assert!(FollowedArtistsRepository::delete(&conn, &matched.id).unwrap());
        assert!(
            FollowedArtistsRepository::find(&conn, "deezer_other_id", Some("Playboi Carti"))
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn m12_followed_artists_allow_same_numeric_id_across_providers_and_migrates_legacy() {
        // 1. Legacy single-PK table migrates safely without losing rows
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "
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
            INSERT INTO followed_artists (id, provider, name, verified, added_at_ms)
            VALUES ('12345', 'deezer', 'Deezer Artist', 1, 100);
            ",
        )
        .unwrap();
        initialize_schema(&conn).unwrap();

        // 2. Saving same numeric ID under Yandex Music does NOT overwrite Deezer artist
        let yandex_artist = FollowedArtist {
            id: "12345".to_string(),
            provider: ProviderKind::YandexMusic,
            name: "Yandex Artist".to_string(),
            avatar_url: None,
            header_image_url: None,
            monthly_listeners: None,
            verified: false,
            added_at_ms: 200,
        };
        FollowedArtistsRepository::save(&conn, &yandex_artist).unwrap();

        let all = FollowedArtistsRepository::list(&conn).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(
            FollowedArtistsRepository::get_by_provider(&conn, ProviderKind::Deezer, "12345")
                .unwrap()
                .unwrap()
                .name,
            "Deezer Artist"
        );
        assert_eq!(
            FollowedArtistsRepository::get_by_provider(&conn, ProviderKind::YandexMusic, "12345")
                .unwrap()
                .unwrap()
                .name,
            "Yandex Artist"
        );
    }

    #[test]
    fn find_all_by_name_skips_unknown_legacy_provider_rows() {
        let conn = make_test_db();
        let valid = FollowedArtist {
            id: "dz_99".to_string(),
            provider: ProviderKind::Deezer,
            name: "Legacy Artist".to_string(),
            avatar_url: None,
            header_image_url: None,
            monthly_listeners: None,
            verified: false,
            added_at_ms: 100,
        };
        FollowedArtistsRepository::save(&conn, &valid).unwrap();
        conn.execute(
            "INSERT INTO followed_artists (id, provider, name, verified, added_at_ms)
             VALUES ('corrupt_1', 'unknown_legacy_provider', 'Legacy Artist', 0, 200)",
            [],
        )
        .unwrap();

        let matches = FollowedArtistsRepository::find_all_by_name(&conn, "legacy artist").unwrap();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].id, "dz_99");
        assert_eq!(matches[0].provider, ProviderKind::Deezer);
    }
}
