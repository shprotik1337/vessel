use anyhow::{Context, Result};
use rusqlite::{Connection, params};
use std::collections::HashMap;
use uuid::Uuid;

use super::codec::{
    decode_persisted_track_opt, encode_persisted_track, load_persisted_track_column,
};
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
        let transaction =
            connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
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
            INSERT INTO playlists(id, title, description, source_url, cover_url, created_at_ms, updated_at_ms, is_album, artist_name, author_url, is_public)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
            ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                description = excluded.description,
                source_url = excluded.source_url,
                cover_url = excluded.cover_url,
                updated_at_ms = excluded.updated_at_ms,
                is_album = excluded.is_album,
                artist_name = excluded.artist_name,
                author_url = excluded.author_url,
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
                sanitize_playlist_source_url(playlist.author_url.as_ref()),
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
                    encode_persisted_track(track)?,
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
        let transaction =
            connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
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
            if let Some(track) = decode_persisted_track_opt(&track_json) {
                times.push((track, added_at_ms));
            }
        }
        Ok(times)
    }

    pub fn delete(connection: &Connection, id: Uuid) -> Result<bool> {
        let changed =
            connection.execute("DELETE FROM playlists WHERE id = ?1", [id.to_string()])?;
        Ok(changed > 0)
    }

    pub fn list(connection: &Connection) -> Result<Vec<Playlist>> {
        let _snap = super::codec::ReadSnapshotGuard::begin(connection)?;
        // Загружаем все треки всех плейлистов одним запросом в едином WAL-снимке (без N+1).
        let mut tracks_by_playlist: HashMap<String, Vec<TrackRef>> = HashMap::new();
        {
            let mut track_stmt = connection.prepare(
                "SELECT playlist_id, track_json FROM playlist_tracks ORDER BY playlist_id, position",
            )?;
            let track_rows = track_stmt.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?;
            for row in track_rows {
                let (playlist_id, track_json) = row?;
                if let Some(track) = decode_persisted_track_opt(&track_json) {
                    tracks_by_playlist
                        .entry(playlist_id)
                        .or_default()
                        .push(track);
                }
            }
        }

        let mut statement = connection.prepare(
            "
            SELECT id, title, description, source_url, cover_url, created_at_ms, updated_at_ms, is_album, artist_name, author_url, is_public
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
                row.get::<_, Option<String>>(9)?,
                row.get::<_, Option<i64>>(10)?.unwrap_or(0),
            ))
        })?;
        let mut playlists = Vec::new();
        for row in rows {
            let (
                id_raw,
                title,
                description,
                source_url,
                cover_url,
                created_at_ms,
                updated_at_ms,
                is_album_int,
                artist_name,
                author_url,
                is_public_int,
            ) = row?;
            let id = Uuid::parse_str(&id_raw).context("В БД найден повреждённый плейлист")?;
            let source_url = parse_safe_playlist_source_url(source_url);
            let cover_url = parse_safe_playlist_cover_url(cover_url);
            let author_url = parse_safe_playlist_source_url(author_url);
            let tracks = tracks_by_playlist.remove(&id_raw).unwrap_or_default();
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
                author_url,
                is_public: is_public_int != 0,
            });
        }
        Ok(playlists)
    }
}

pub fn load_playlist_tracks(connection: &Connection, id: Uuid) -> Result<Vec<TrackRef>> {
    load_persisted_track_column(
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

    #[test]
    fn list_loads_multiple_playlists_with_tracks_in_position_order() {
        let mut conn = Connection::open_in_memory().unwrap();
        initialize_schema(&conn).unwrap();

        let make_track = |id: &str| TrackRef {
            provider: crate::model::ProviderKind::Deezer,
            id: id.to_string(),
            title: format!("Track {id}"),
            artists: vec!["Artist".to_string()],
            duration_ms: Some(120_000),
            artwork_url: None,
            web_url: url::Url::parse("https://www.deezer.com/track/1").unwrap(),
            capability: crate::model::PlaybackCapability::Full,
            genres: Vec::new(),
            explicit: false,
            drm: false,
            isrc: None,
            origin: crate::model::TrackOrigin::Original,
            album_url: None,
            album_title: None,
            artist_ids: Vec::new(),
            play_count: None,
        };

        let mut p1 = Playlist::new("First", 10);
        p1.tracks = vec![make_track("a1"), make_track("a2"), make_track("a3")];
        let mut p2 = Playlist::new("Second", 20);
        p2.tracks = vec![make_track("b1")];
        PlaylistRepository::save(&mut conn, &p1).unwrap();
        PlaylistRepository::save(&mut conn, &p2).unwrap();

        let loaded = PlaylistRepository::list(&conn).unwrap();
        assert_eq!(loaded.len(), 2);
        let first = loaded.iter().find(|p| p.id == p1.id).unwrap();
        let ids: Vec<&str> = first.tracks.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, vec!["a1", "a2", "a3"]);
        let second = loaded.iter().find(|p| p.id == p2.id).unwrap();
        assert_eq!(second.tracks.len(), 1);
        assert_eq!(second.tracks[0].id, "b1");
    }
}
