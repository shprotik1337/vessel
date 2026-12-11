use anyhow::{Context, Result};
use rusqlite::{Connection, params};
use std::collections::HashMap;
use uuid::Uuid;

use super::codec::{decode_track, encode_track, load_track_column};
use crate::model::{Playlist, TrackRef};

fn is_safe_http_url(url: &url::Url) -> bool {
    matches!(url.scheme(), "https" | "http")
        && url.username().is_empty()
        && url.password().is_none()
        && url.host_str().is_some()
}

fn is_safe_raster_data_image_url(url: &url::Url) -> bool {
    if url.scheme() != "data" {
        return false;
    }
    let lower = url.as_str().to_ascii_lowercase();
    lower.starts_with("data:image/png;base64,")
        || lower.starts_with("data:image/jpeg;base64,")
        || lower.starts_with("data:image/jpg;base64,")
        || lower.starts_with("data:image/webp;base64,")
        || lower.starts_with("data:image/gif;base64,")
        || lower.starts_with("data:image/avif;base64,")
}

fn sanitize_playlist_source_url(url: Option<&url::Url>) -> Option<String> {
    url.filter(|u| is_safe_http_url(u)).map(ToString::to_string)
}

fn sanitize_playlist_cover_url(url: Option<&url::Url>) -> Option<String> {
    url.filter(|u| is_safe_http_url(u) || is_safe_raster_data_image_url(u))
        .map(ToString::to_string)
}

fn parse_safe_playlist_source_url(raw: Option<String>) -> Option<url::Url> {
    raw.and_then(|value| url::Url::parse(&value).ok())
        .filter(is_safe_http_url)
}

fn parse_safe_playlist_cover_url(raw: Option<String>) -> Option<url::Url> {
    raw.and_then(|value| url::Url::parse(&value).ok())
        .filter(|u| is_safe_http_url(u) || is_safe_raster_data_image_url(u))
}

pub struct PlaylistRepository;

impl PlaylistRepository {
    pub fn save(connection: &mut Connection, playlist: &Playlist) -> Result<()> {
        let transaction = connection.transaction()?;
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_millis() as i64)
            .unwrap_or_default();
        // Помним, когда трек добавляли: пересохранение не должно обнулять даты (NULL-safe для старых БД)
        let existing_dates: HashMap<String, i64> = transaction
            .prepare(
                "SELECT provider_key, added_at_ms FROM playlist_tracks WHERE playlist_id = ?1",
            )?
            .query_map([playlist.id.to_string()], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<i64>>(1)?.unwrap_or(now_ms),
                ))
            })?
            .collect::<Result<HashMap<_, _>, _>>()?;
        transaction.execute(
            "
            INSERT INTO playlists(id, title, description, source_url, cover_url, created_at_ms, updated_at_ms, is_album, artist_name, is_public)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
            ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                description = excluded.description,
                source_url = excluded.source_url,
                cover_url = excluded.cover_url,
                updated_at_ms = excluded.updated_at_ms,
                is_album = excluded.is_album,
                artist_name = excluded.artist_name,
                is_public = excluded.is_public
            ",
            params![
                playlist.id.to_string(),
                playlist.title,
                playlist.description,
                sanitize_playlist_source_url(playlist.source_url.as_ref()),
                sanitize_playlist_cover_url(playlist.cover_url.as_ref()),
                playlist.created_at_ms,
                playlist.updated_at_ms,
                if playlist.is_album { 1 } else { 0 },
                playlist.artist_name.as_deref(),
                if playlist.is_public { 1 } else { 0 },
            ],
        )?;
        transaction.execute(
            "DELETE FROM playlist_tracks WHERE playlist_id = ?1",
            [playlist.id.to_string()],
        )?;
        let mut seen_keys = std::collections::HashSet::with_capacity(playlist.tracks.len());
        let mut pos_idx: i64 = 0;
        for track in &playlist.tracks {
            let pkey = track.provider_key();
            if !seen_keys.insert(pkey.clone()) {
                continue;
            }
            let added_at_ms = existing_dates.get(&pkey).copied().unwrap_or(now_ms);
            transaction.execute(
                "
                INSERT INTO playlist_tracks(playlist_id, position, provider_key, track_json, added_at_ms)
                VALUES (?1, ?2, ?3, ?4, ?5)
                ",
                params![
                    playlist.id.to_string(),
                    pos_idx,
                    pkey,
                    encode_track(track)?,
                    added_at_ms,
                ],
            )?;
            pos_idx += 1;
        }
        transaction.commit()?;
        Ok(())
    }

    /// Ручной порядок плейлистов: id в нужном порядке получают position.
    pub fn save_order(connection: &mut Connection, order: &[String]) -> Result<()> {
        let transaction = connection.transaction()?;
        for (index, id) in order.iter().enumerate() {
            transaction.execute(
                "UPDATE playlists SET position = ?1 WHERE id = ?2",
                params![index as i64, id],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// Даты добавления треков плейлиста: (трек, added_at_ms).
    pub fn track_times(connection: &Connection, id: Uuid) -> Result<Vec<(TrackRef, i64)>> {
        let mut statement = connection.prepare(
            "SELECT track_json, added_at_ms FROM playlist_tracks WHERE playlist_id = ?1",
        )?;
        let rows = statement.query_map([id.to_string()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<i64>>(1)?.unwrap_or(0),
            ))
        })?;
        let mut times = Vec::new();
        for row in rows {
            let (track_json, added_at_ms) = row?;
            times.push((decode_track(&track_json)?, added_at_ms));
        }
        Ok(times)
    }

    pub fn delete(connection: &Connection, id: Uuid) -> Result<bool> {
        let changed =
            connection.execute("DELETE FROM playlists WHERE id = ?1", [id.to_string()])?;
        Ok(changed > 0)
    }

    pub fn list(connection: &Connection) -> Result<Vec<Playlist>> {
        let mut statement = connection.prepare(
            "
            SELECT id, title, description, source_url, cover_url, created_at_ms, updated_at_ms, is_album, artist_name, is_public
            FROM playlists
            ORDER BY (position IS NULL), position, updated_at_ms DESC, title COLLATE NOCASE
            ",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, i64>(5)?,
                row.get::<_, i64>(6)?,
                row.get::<_, Option<i64>>(7)?.unwrap_or(0),
                row.get::<_, Option<String>>(8)?,
                row.get::<_, Option<i64>>(9)?.unwrap_or(0),
            ))
        })?;
        let mut playlists = Vec::new();
        for row in rows {
            let (
                id,
                title,
                description,
                source_url,
                cover_url,
                created_at_ms,
                updated_at_ms,
                is_album_int,
                artist_name,
                is_public_int,
            ) = row?;
            let id = Uuid::parse_str(&id).context("В БД найден повреждённый плейлист")?;
            let source_url = parse_safe_playlist_source_url(source_url);
            let cover_url = parse_safe_playlist_cover_url(cover_url);
            let tracks = load_playlist_tracks(connection, id)?;
            playlists.push(Playlist {
                id,
                title,
                description,
                source_url,
                cover_url,
                tracks,
                created_at_ms,
                updated_at_ms,
                is_album: is_album_int != 0,
                artist_name,
                is_public: is_public_int != 0,
            });
        }
        Ok(playlists)
    }
}

pub fn load_playlist_tracks(connection: &Connection, id: Uuid) -> Result<Vec<TrackRef>> {
    load_track_column(
        connection,
        "SELECT track_json FROM playlist_tracks WHERE playlist_id = ?1 ORDER BY position",
        &[&id.to_string()],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::schema::initialize_schema;

    #[test]
    fn m12_playlist_sanitizes_unsafe_source_and_cover_urls() {
        let mut conn = Connection::open_in_memory().unwrap();
        initialize_schema(&conn).unwrap();

        let mut bad = Playlist::new("Bad URLs", 10);
        bad.source_url = Some(url::Url::parse("javascript:alert(1)").unwrap());
        bad.cover_url = Some(url::Url::parse("data:image/svg+xml;base64,PHN2Zz4=").unwrap());
        PlaylistRepository::save(&mut conn, &bad).unwrap();

        let mut good = Playlist::new("Good URLs", 20);
        good.source_url = Some(url::Url::parse("https://open.spotify.com/playlist/abc").unwrap());
        good.cover_url = Some(url::Url::parse("data:image/png;base64,iVBORw0KGgo=").unwrap());
        PlaylistRepository::save(&mut conn, &good).unwrap();

        let loaded = PlaylistRepository::list(&conn).unwrap();
        let bad_loaded = loaded.iter().find(|p| p.id == bad.id).unwrap();
        assert!(bad_loaded.source_url.is_none());
        assert!(bad_loaded.cover_url.is_none());

        let good_loaded = loaded.iter().find(|p| p.id == good.id).unwrap();
        assert_eq!(
            good_loaded.source_url.as_ref().map(|u| u.as_str()),
            Some("https://open.spotify.com/playlist/abc")
        );
        assert_eq!(
            good_loaded.cover_url.as_ref().map(|u| u.as_str()),
            Some("data:image/png;base64,iVBORw0KGgo=")
        );
    }
}
