//! Доменная логика гидрации облачной сессии, мержа плейлистов/подписок и классификации
//! сетевых/авторизационных ошибок (вынесена из `apps/vessel-gui/src-tauri`, Спринт A4).

use std::collections::HashSet;

use crate::{
    config::AppConfig,
    model::{FollowedArtist, Playlist, TrackRef},
    protocol::{SyncedUserSettings, TelemetrySeedPayload},
    storage::Storage,
};

pub fn is_unauthorized_error(err: &anyhow::Error) -> bool {
    if let Some(re) = err.downcast_ref::<crate::remote::RemoteError>() {
        return re.is_unauthorized();
    }
    is_unauthorized_error_text(&err.to_string())
}

pub fn is_probable_network_anyhow(err: &anyhow::Error) -> bool {
    if let Some(re) = err.downcast_ref::<crate::remote::RemoteError>() {
        return re.is_network_or_transient();
    }
    is_probable_network_error(&err.to_string())
}

pub fn is_unauthorized_error_text(err_str: &str) -> bool {
    err_str.contains("401")
        || err_str.contains("неавторизован")
        || err_str.contains("Unauthorized")
        || err_str.contains("Требуется вход в аккаунт")
        || err_str.contains("Сессия недействительна")
}

pub fn is_probable_network_error(err: &str) -> bool {
    let lower = err.to_ascii_lowercase();
    if lower.contains("401")
        || lower.contains("unauthorized")
        || lower.contains("неавторизован")
        || lower.contains("403")
        || lower.contains("404")
        || lower.contains("400")
    {
        return false;
    }
    lower.contains("недоступен")
        || lower.contains("таймаут")
        || lower.contains("timed out")
        || lower.contains("connect")
        || lower.contains("dns")
        || lower.contains("http 500")
        || lower.contains("http 502")
        || lower.contains("http 503")
        || lower.contains("http 504")
        || lower.contains("error sending request")
        || lower.contains("failed to lookup")
        || lower.contains("ошибка сети")
        || lower.contains("network")
}

/// Применяет кросс-платформенные облачные настройки к локальному `AppConfig`.
pub fn apply_cloud_settings(config: &mut AppConfig, s: SyncedUserSettings) {
    if let Some(lang) = s.language {
        config.language = lang;
    }
    if let Some(theme) = s.theme {
        config.theme = theme;
    }
    if let Some(rec) = s.recommendation_providers {
        config.recommendation_providers = Some(rec);
    }
    if let Some(incl) = s.include_playlists_in_recommendations {
        config.include_playlists_in_recommendations = incl;
    }
    if let Some(excl) = s.excluded_recommendation_playlist_ids {
        config.excluded_recommendation_playlist_ids = excl;
    }
    if let Some(hist) = s.history_limit {
        config.history_limit = hist.clamp(500, 10_000);
    }
}

/// Проверяет, указывает ли `source_url` на внешний альбом.
pub fn is_album_source_url(url: &url::Url) -> bool {
    let s = url.as_str().to_lowercase();
    s.contains("/album/") || s.contains("spotify:album:") || s.contains("browse/mpre")
}

/// Мержит облачные плейлисты с локальными метаданными (`is_album`, `artist_name`)
/// за O(P) и сохраняет их в локальный `Storage`.
pub fn merge_and_persist_cloud_playlists(
    mut cloud_playlists: Vec<Playlist>,
    mem_playlists: &[Playlist],
    storage: &Storage,
) -> Vec<Playlist> {
    use std::collections::HashMap;
    let local_db = storage.list_playlists().unwrap_or_default();
    let mem_by_id: HashMap<uuid::Uuid, &Playlist> =
        mem_playlists.iter().map(|p| (p.id, p)).collect();
    let db_by_id: HashMap<uuid::Uuid, &Playlist> =
        local_db.iter().map(|p| (p.id, p)).collect();

    for p in &mut cloud_playlists {
        let mem_local = mem_by_id.get(&p.id).copied();
        let db_stored = db_by_id.get(&p.id).copied();
        let is_album_from_url = p
            .source_url
            .as_ref()
            .is_some_and(is_album_source_url);
        if is_album_from_url
            || mem_local.is_some_and(|local| local.is_album)
            || db_stored.is_some_and(|stored| stored.is_album)
        {
            p.is_album = true;
        }
        if p.artist_name.is_none() {
            if let Some(artist) = mem_local.and_then(|l| l.artist_name.as_ref()) {
                p.artist_name = Some(artist.clone());
            } else if let Some(artist) = db_stored.and_then(|s| s.artist_name.as_ref()) {
                p.artist_name = Some(artist.clone());
            }
        }
        let _ = storage.save_playlist(p);
    }
    cloud_playlists
}

/// Гидрирует подписки на артистов из облака, не восстанавливая артистов из `pending_artist_deletions`.
pub fn hydrate_followed_artists(
    user_id: &str,
    artists: Vec<FollowedArtist>,
    storage: &Storage,
) {
    let pending_del = storage
        .list_pending_artist_deletions(user_id)
        .unwrap_or_default();
    for a in artists {
        let is_deleted = pending_del.iter().any(|(p, id)| {
            id == &a.id
                && crate::model::ProviderKind::parse(p)
                    .map(|parsed| parsed == a.provider)
                    .unwrap_or_else(|| p == a.provider.as_str())
        });
        if !is_deleted {
            let _ = storage.follow_artist(&a);
        }
    }
}

/// Собирает seed-снимок вкуса пользователя для телеметрии (исключая локальные файлы и исключённые плейлисты).
pub fn build_telemetry_seed(
    storage: &Storage,
    excluded_playlist_ids: &[String],
) -> Option<TelemetrySeedPayload> {
    let liked = storage.library_tracks().unwrap_or_default();
    let playlists = storage.list_playlists().unwrap_or_default();
    let followed = storage.list_followed_artists().unwrap_or_default();

    let mut seen_keys = HashSet::new();
    let mut pl_tracks: Vec<TrackRef> = Vec::new();
    for pl in playlists {
        if excluded_playlist_ids.iter().any(|id| id == &pl.id.to_string()) {
            continue;
        }
        for tr in pl.tracks {
            if crate::community_domain::is_local_or_file_track(&tr) {
                continue;
            }
            if seen_keys.insert(tr.canonical_key()) {
                pl_tracks.push(tr);
                if pl_tracks.len() >= 150 {
                    break;
                }
            }
        }
        if pl_tracks.len() >= 150 {
            break;
        }
    }

    let liked_tracks: Vec<TrackRef> = liked
        .into_iter()
        .filter(|tr| !crate::community_domain::is_local_or_file_track(tr))
        .take(200)
        .collect();
    let followed_artists: Vec<String> = followed.into_iter().map(|a| a.name).take(100).collect();

    if liked_tracks.is_empty() && pl_tracks.is_empty() && followed_artists.is_empty() {
        None
    } else {
        Some(TelemetrySeedPayload {
            liked_tracks,
            playlist_tracks: pl_tracks,
            followed_artists,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_network_and_unauthorized_errors_accurately() {
        assert!(is_unauthorized_error_text("HTTP 401 Unauthorized"));
        assert!(is_unauthorized_error_text("Сессия недействительна"));
        assert!(!is_unauthorized_error_text("connection timed out"));

        assert!(is_probable_network_error("HTTP 503 Service Unavailable"));
        assert!(is_probable_network_error("error sending request: dns failure"));
        assert!(!is_probable_network_error("HTTP 401 Unauthorized"));
        assert!(!is_probable_network_error("HTTP 404 Not Found"));
    }

    #[test]
    fn apply_cloud_settings_clamps_history_limit() {
        let mut cfg = AppConfig::default();
        apply_cloud_settings(
            &mut cfg,
            SyncedUserSettings {
                language: Some("en".to_string()),
                history_limit: Some(999_999),
                ..SyncedUserSettings::default()
            },
        );
        assert_eq!(cfg.language, "en");
        assert_eq!(cfg.history_limit, 10_000);
    }
}
