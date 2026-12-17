use serde::Serialize;
use vessel_core::model::{Playlist, TrackRef};

use super::common::{lock, now_ms, provider_kind_from_str, CoreState};
use crate::GuiCore;

#[derive(Serialize)]
pub struct TrackTime {
    pub key: String,
    pub timestamp_ms: i64,
}

/// Ключ трека в формате фронтенда: provider (snake_case) + id.
fn frontend_track_key(track: &TrackRef) -> String {
    use vessel_core::model::ProviderKind;
    let provider = match track.provider {
        ProviderKind::SoundCloud => "soundcloud",
        ProviderKind::YandexMusic => "yandex_music",
        ProviderKind::Deezer => "deezer",
        ProviderKind::Spotify => "spotify",
        ProviderKind::YouTubeMusic => "youtube_music",
        ProviderKind::VkMusic => "vk_music",
        ProviderKind::Local => "local",
    };
    format!("{}:{}", provider, track.id.trim())
}

/// Пишет position для всех плейлистов в порядке app.playlists.
fn persist_playlist_order(core: &mut GuiCore) {
    let order: Vec<String> = core
        .app
        .playlists
        .iter()
        .map(|p| p.id.to_string())
        .collect();
    if let Err(error) = core.storage.save_playlists_order(&order) {
        vessel_core::dlog!("[vessel] save_playlists_order: {error}");
    }
}

fn sync_playlist_if_authenticated(core: &GuiCore, playlist_id: uuid::Uuid) {
    if !core.account_state.is_authenticated() {
        return;
    }
    let Some(mut playlist) = core
        .app
        .playlists
        .iter()
        .find(|p| p.id == playlist_id)
        .cloned()
    else {
        return;
    };
    // Локальные файлы (`ProviderKind::Local` / `file://`) никогда не уходят в облако
    playlist
        .tracks
        .retain(|t| !super::common::is_local_or_file_track(t));
    let secrets = vessel_core::secrets::SecretStore::new(core.paths.secrets_file.clone());
    let Some(token) = secrets.get_named("vessel-user-session").ok().flatten() else {
        return;
    };
    tokio::spawn(async move {
        if let Ok(client) = super::auth::official_client_with_secrets(secrets).await {
            let req = vessel_core::protocol::SavePlaylistRequest { playlist };
            let _ = client.user_playlists_save(&token, &req).await;
        }
    });
}

#[tauri::command]
pub async fn toggle_favorite(core: CoreState<'_>, track: TrackRef) -> Result<bool, String> {
    let is_local = super::common::is_local_or_file_track(&track);
    let (liked, auth_ctx) = {
        let mut core = lock(&core);
        let already_liked = core
            .app
            .library
            .iter()
            .any(|t| t.provider_key() == track.provider_key());
        if !already_liked {
            super::common::validate_playable_track(&core, &track)?;
        }
        let liked = core.app.gui_toggle_like_track(&track);
        let ctx = if core.account_state.is_authenticated() && !is_local {
            let secrets = vessel_core::secrets::SecretStore::new(core.paths.secrets_file.clone());
            secrets
                .get_named("vessel-user-session")
                .ok()
                .flatten()
                .map(|token| (secrets, token))
        } else {
            None
        };
        (liked, ctx)
    };

    if let Some((secrets, token)) = auth_ctx {
        let track_clone = track.clone();
        tokio::spawn(async move {
            if let Ok(client) = super::auth::official_client_with_secrets(secrets).await {
                let req = vessel_core::protocol::ToggleLikeRequest { track: track_clone };
                let _ = client.user_library_toggle(&token, &req).await;
            }
        });
    }

    Ok(liked)
}

#[tauri::command]
pub async fn reorder_library(core: CoreState<'_>, from: usize, to: usize) -> Result<(), String> {
    let mut core = lock(&core);
    let len = core.app.library.len();
    if from >= len || to >= len {
        return Err("индекс вне библиотеки".to_string());
    }
    let mut order: Vec<String> = core.app.library.iter().map(|t| t.provider_key()).collect();
    let key = order.remove(from);
    order.insert(to, key);
    core.storage
        .reorder_library(&order)
        .map_err(|e| e.to_string())?;
    let track = core.app.library.remove(from);
    core.app.library.insert(to, track);
    Ok(())
}

#[tauri::command]
pub async fn get_playlists(core: CoreState<'_>) -> Result<Vec<Playlist>, String> {
    let core = lock(&core);
    Ok(core.app.playlists.clone())
}

#[tauri::command]
pub async fn preview_playlist_url(core: CoreState<'_>, url: String) -> Result<Playlist, String> {
    let parsed = url::Url::parse(&url).map_err(|e| format!("Неверный URL: {e}"))?;
    let registry = {
        let core = lock(&core);
        core.runtime.provider_registry()
    };
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    registry
        .import_url(&parsed, now_ms)
        .await
        .map_err(|e| format!("{e:#}"))
}

fn validate_http_url(url: &url::Url, label: &str) -> Result<(), String> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err(format!("{label}: разрешены только схемы http:// и https://"));
    }
    if url.as_str().chars().any(|c| c.is_control()) {
        return Err(format!("{label}: URL содержит управляющие символы"));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(format!("{label}: URL не должен содержать учётные данные"));
    }
    Ok(())
}

#[tauri::command]
pub async fn save_imported_playlist(core: CoreState<'_>, playlist: Playlist) -> Result<(), String> {
    let mut playlist = playlist;
    if let Some(ref src) = playlist.source_url {
        validate_http_url(src, "source_url")?;
    }
    if let Some(ref cover) = playlist.cover_url {
        validate_http_url(cover, "cover_url")?;
    }
    if playlist
        .tracks
        .iter()
        .any(super::common::is_local_or_file_track)
    {
        playlist
            .tracks
            .retain(|t| !super::common::is_local_or_file_track(t));
        if playlist.tracks.is_empty() {
            return Err("Импортируемый плейлист не может содержать локальные файлы".to_string());
        }
    }
    let url_lower = playlist
        .source_url
        .as_ref()
        .map(|u| u.as_str().to_lowercase())
        .unwrap_or_default();
    if url_lower.contains("/album/")
        || url_lower.contains("spotify:album:")
        || url_lower.contains("browse/mpre")
    {
        playlist.is_album = true;
    }
    if playlist.source_url.is_none() {
        // При сохранении чужого публичного плейлиста Vessel создаём собственную копию с новым UUID.
        playlist.id = uuid::Uuid::new_v4();
        playlist.is_public = true;
    } else {
        playlist.is_public = !playlist.is_album
            && !playlist
                .source_url
                .as_ref()
                .map(|u| u.as_str())
                .is_some_and(vessel_core::model::is_private_external_playlist_url_str);
    }
    let kind_label = if playlist.is_album {
        "альбом"
    } else {
        "плейлист"
    };

    let mut core = lock(&core);
    // Дубли по ссылке нельзя: один плейлист/альбом — одна запись
    if playlist.source_url.as_ref().is_some_and(|url| {
        core.app
            .playlists
            .iter()
            .any(|p| p.source_url.as_ref() == Some(url))
    }) {
        return Err(format!("Этот {kind_label} уже добавлен в библиотеку"));
    }
    if core.app.playlists.iter().any(|p| {
        p.source_url.is_none() && p.title == playlist.title && playlist.source_url.is_none()
    }) {
        return Err(format!("Этот {kind_label} уже добавлен в библиотеку"));
    }
    core.storage
        .save_playlist(&playlist)
        .map_err(|e| e.to_string())?;
    core.app.playlists.insert(0, playlist.clone());
    persist_playlist_order(&mut core);
    core.app.playlists_dirty = true;
    sync_playlist_if_authenticated(&core, playlist.id);
    Ok(())
}

#[tauri::command]
pub async fn reorder_playlists(core: CoreState<'_>, order: Vec<String>) -> Result<(), String> {
    let mut core = lock(&core);
    core.storage
        .save_playlists_order(&order)
        .map_err(|e| e.to_string())?;
    core.app.playlists.sort_by_key(|p| {
        order
            .iter()
            .position(|id| id == &p.id.to_string())
            .unwrap_or(usize::MAX)
    });
    Ok(())
}

#[tauri::command]
pub async fn get_library_times(core: CoreState<'_>) -> Result<Vec<TrackTime>, String> {
    let core = lock(&core);
    let times = core
        .storage
        .liked_tracks_with_time()
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|(track, ts)| TrackTime {
            key: frontend_track_key(&track),
            timestamp_ms: ts,
        })
        .collect();
    Ok(times)
}

#[tauri::command]
pub async fn get_playlist_track_times(
    core: CoreState<'_>,
    id: String,
) -> Result<Vec<TrackTime>, String> {
    let core = lock(&core);
    let id = uuid::Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let times = core
        .storage
        .playlist_track_times(id)
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|(track, ts)| TrackTime {
            key: frontend_track_key(&track),
            timestamp_ms: ts,
        })
        .collect();
    Ok(times)
}

#[tauri::command]
pub async fn import_playlist_url(core: CoreState<'_>, url: String) -> Result<Playlist, String> {
    let parsed = url::Url::parse(&url).map_err(|e| format!("Неверный URL: {e}"))?;
    let is_album = {
        let url_lower = url.to_lowercase();
        url_lower.contains("/album/")
            || url_lower.contains("spotify:album:")
            || url_lower.contains("browse/mpre")
    };
    let kind_label = if is_album {
        "альбом"
    } else {
        "плейлист"
    };
    // Дубли по ссылке нельзя: один плейлист/альбом — одна запись
    {
        let core = lock(&core);
        if core
            .app
            .playlists
            .iter()
            .any(|p| p.source_url.as_ref() == Some(&parsed))
        {
            return Err(format!("Этот {kind_label} уже добавлен в библиотеку"));
        }
    }
    let registry = {
        let core = lock(&core);
        core.runtime.provider_registry()
    };
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let mut playlist = registry
        .import_url(&parsed, now_ms)
        .await
        .map_err(|err| format!("{err:#}"))?;
    let url_lower = url.to_lowercase();
    if url_lower.contains("/album/")
        || url_lower.contains("spotify:album:")
        || url_lower.contains("browse/mpre")
    {
        playlist.is_album = true;
        playlist.is_public = false;
    }
    let mut core = lock(&core);
    core.storage
        .save_playlist(&playlist)
        .map_err(|e| e.to_string())?;
    core.app.playlists.insert(0, playlist.clone());
    persist_playlist_order(&mut core);
    core.app.playlists_dirty = true;
    sync_playlist_if_authenticated(&core, playlist.id);
    Ok(playlist)
}

#[tauri::command]
pub async fn create_playlist(core: CoreState<'_>, title: String) -> Result<Playlist, String> {
    let trimmed = title.trim().to_string();
    if trimmed.is_empty() {
        return Err("Название плейлиста не может быть пустым".to_string());
    }
    let mut core = lock(&core);
    let id = core.app.gui_create_playlist(trimmed);
    let playlist = core
        .app
        .playlists
        .iter()
        .find(|p| p.id == id)
        .cloned()
        .ok_or_else(|| "плейлист не создался".to_string())?;
    core.storage
        .save_playlist(&playlist)
        .map_err(|e| e.to_string())?;
    persist_playlist_order(&mut core);
    sync_playlist_if_authenticated(&core, playlist.id);
    Ok(playlist)
}

#[tauri::command]
pub async fn rename_playlist(core: CoreState<'_>, id: String, title: String) -> Result<(), String> {
    let trimmed = title.trim().to_string();
    if trimmed.is_empty() {
        return Err("Название плейлиста не может быть пустым".to_string());
    }
    let mut core = lock(&core);
    let id = uuid::Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    if core
        .app
        .playlists
        .iter()
        .find(|p| p.id == id)
        .is_some_and(|p| p.is_album)
    {
        return Err("Альбом нельзя переименовать".to_string());
    }
    core.app.gui_rename_playlist(id, trimmed);
    if let Some(pl) = core.app.playlists.iter().find(|p| p.id == id).cloned() {
        core.storage.save_playlist(&pl).map_err(|e| e.to_string())?;
    }
    sync_playlist_if_authenticated(&core, id);
    Ok(())
}

#[tauri::command]
pub async fn set_playlist_description(
    core: CoreState<'_>,
    id: String,
    description: String,
) -> Result<(), String> {
    let trimmed = description.trim().chars().take(300).collect::<String>();
    let mut core = lock(&core);
    let id = uuid::Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    if core
        .app
        .playlists
        .iter()
        .find(|p| p.id == id)
        .is_some_and(|p| p.is_album)
    {
        return Err("Описание альбома нельзя изменить".to_string());
    }
    core.app.gui_set_playlist_description(id, trimmed);
    if let Some(pl) = core.app.playlists.iter().find(|p| p.id == id).cloned() {
        core.storage.save_playlist(&pl).map_err(|e| e.to_string())?;
    }
    sync_playlist_if_authenticated(&core, id);
    Ok(())
}

#[tauri::command]
pub async fn delete_playlist(core: CoreState<'_>, id: String) -> Result<(), String> {
    let mut core = lock(&core);
    let id = uuid::Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    core.storage
        .delete_playlist(id)
        .map_err(|e| e.to_string())?;
    core.app.gui_delete_playlist(id);
    if core.account_state.is_authenticated() {
        let secrets = vessel_core::secrets::SecretStore::new(core.paths.secrets_file.clone());
        if let Some(token) = secrets.get_named("vessel-user-session").ok().flatten() {
            tokio::spawn(async move {
                if let Ok(client) = super::auth::official_client_with_secrets(secrets).await {
                    let req = vessel_core::protocol::DeletePlaylistRequest { id };
                    let _ = client.user_playlists_delete(&token, &req).await;
                }
            });
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn add_to_playlist(
    core: CoreState<'_>,
    id: String,
    track: TrackRef,
) -> Result<bool, String> {
    let mut core = lock(&core);
    super::common::validate_playable_track(&core, &track)?;
    let uuid = uuid::Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let res = core.app.gui_add_to_playlist(uuid, track.clone());
    if res
        && !super::common::is_local_or_file_track(&track)
        && !core
            .config
            .excluded_recommendation_playlist_ids
            .iter()
            .any(|excl| excl == &id)
    {
        let occurred_at_ms = now_ms();
        let ev = vessel_core::protocol::TelemetryEventPayload {
            event_id: format!("pl-add:{id}:{}:{occurred_at_ms}", track.canonical_key()),
            duration_ms: track.duration_ms,
            track,
            outcome: vessel_core::protocol::TelemetryOutcome::Completed,
            context: vessel_core::protocol::TelemetryContext::Playlist,
            active_played_ms: 0,
            occurred_at_ms,
            wave_session_id: None,
            context_playlist_id: None,
            context_playlist_url: None,
            context_playlist_title: None,
            context_playlist_author: None,
            context_playlist_cover: None,
            context_is_album: None,
        };
        let storage = core.storage.clone();
        std::thread::spawn(move || {
            let _ = storage.enqueue_telemetry(&ev);
        });
    }
    sync_playlist_if_authenticated(&core, uuid);
    Ok(res)
}

#[tauri::command]
pub async fn remove_from_playlist(
    core: CoreState<'_>,
    id: String,
    index: usize,
) -> Result<(), String> {
    let mut core = lock(&core);
    let id = uuid::Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    core.app.gui_remove_from_playlist(id, index);
    sync_playlist_if_authenticated(&core, id);
    Ok(())
}

#[tauri::command]
pub async fn reorder_playlist(
    core: CoreState<'_>,
    id: String,
    from: usize,
    to: usize,
) -> Result<(), String> {
    let mut core = lock(&core);
    let id = uuid::Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    core.app.gui_reorder_playlist(id, from, to);
    sync_playlist_if_authenticated(&core, id);
    Ok(())
}

#[tauri::command]
pub async fn set_playlist_public(
    core: CoreState<'_>,
    id: String,
    is_public: bool,
) -> Result<bool, String> {
    let mut core = lock(&core);
    let id = uuid::Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let Some(playlist) = core.app.playlists.iter_mut().find(|p| p.id == id) else {
        return Err("Плейлист не найден".to_string());
    };
    if playlist.is_album {
        return Err("Альбом нельзя сделать публичным плейлистом".to_string());
    }
    playlist.is_public = is_public;
    playlist.updated_at_ms = now_ms();
    let updated = playlist.clone();
    core.storage
        .save_playlist(&updated)
        .map_err(|e| e.to_string())?;
    core.app.playlists_dirty = true;
    sync_playlist_if_authenticated(&core, id);
    Ok(is_public)
}

#[tauri::command]
pub async fn set_playlist_cover(
    core: CoreState<'_>,
    id: String,
    cover_url: Option<String>,
) -> Result<(), String> {
    let mut core = lock(&core);
    let id = uuid::Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    if core
        .app
        .playlists
        .iter()
        .find(|p| p.id == id)
        .is_some_and(|p| p.is_album)
    {
        return Err("Обложку альбома нельзя изменить".to_string());
    }
    let parsed_cover = match cover_url {
        Some(value) if !value.trim().is_empty() => {
            let trimmed = value.trim();
            if trimmed.len() > 1_500_000 {
                return Err("Изображение обложки слишком большое (макс. 1.5 МБ)".to_string());
            }
            let parsed = url::Url::parse(trimmed).map_err(|e| e.to_string())?;
            match parsed.scheme() {
                "https" => {
                    validate_http_url(&parsed, "cover_url")?;
                    let official_url = vessel_core::config::active_official_server_url();
                    if !vessel_core::protocol::is_allowed_image_url_with_official(
                        trimmed,
                        official_url,
                    ) {
                        return Err(
                            "Внешняя ссылка обложки должна вести на доверенный медиа-CDN или используйте загрузку файла"
                                .to_string(),
                        );
                    }
                }
                "http" => {
                    return Err(
                        "Для обложки допустимы только https:// ссылки доверенных медиа-CDN или растровые data:image/"
                            .to_string(),
                    );
                }
                "data" => {
                    use base64::Engine;
                    let (header, b64_payload) = trimmed
                        .split_once(";base64,")
                        .ok_or_else(|| {
                            "Допустимы только растровые data:image/(png|jpeg|webp|gif);base64,... изображения"
                                .to_string()
                        })?;
                    let mime_lower = header.to_ascii_lowercase();
                    let allowed_header = matches!(
                        mime_lower.as_str(),
                        "data:image/png"
                            | "data:image/jpeg"
                            | "data:image/jpg"
                            | "data:image/webp"
                            | "data:image/gif"
                    );
                    if !allowed_header {
                        return Err(
                            "Неподдерживаемый формат обложки (SVG и нерастровые data URI запрещены)"
                                .to_string(),
                        );
                    }
                    let decoded = base64::engine::general_purpose::STANDARD
                        .decode(b64_payload.trim())
                        .map_err(|_| "Некорректные base64-данные изображения обложки".to_string())?;
                    if super::common::detect_safe_raster_mime(&decoded).is_none() {
                        return Err(
                            "Содержимое обложки не прошло проверку магических байтов растрового изображения"
                                .to_string(),
                        );
                    }
                }
                _ => {
                    return Err(
                        "Допустимы только ссылки http(s):// или растровые изображения data:image/"
                            .to_string(),
                    );
                }
            }
            Some(parsed)
        }
        _ => None,
    };
    core.app.gui_set_playlist_cover(id, parsed_cover);
    if let Some(pl) = core.app.playlists.iter().find(|p| p.id == id).cloned() {
        core.storage.save_playlist(&pl).map_err(|e| e.to_string())?;
    }
    sync_playlist_if_authenticated(&core, id);
    Ok(())
}

#[tauri::command]
pub async fn import_likes(
    core: CoreState<'_>,
    provider: String,
    target: String,
    profile_url: Option<String>,
    playlist_title: Option<String>,
) -> Result<usize, String> {
    let kind = provider_kind_from_str(&provider)?;
    let clean_url = profile_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let registry = {
        let core = lock(&core);
        core.runtime.provider_registry()
    };
    let Some(provider_impl) = registry.get(kind) else {
        return Err(format!("{} не подключён", kind.label()));
    };
    let tracks = match provider_impl.liked_tracks(clean_url).await {
        Ok(tracks) => tracks,
        Err(err) => return Err(format!("{err:#}")),
    };
    if tracks.is_empty() {
        return Err("лайков не найдено".to_string());
    }

    let mut core = lock(&core);
    match target.as_str() {
        "favorites" => {
            let now = now_ms();
            let mut added = 0;
            for track in &tracks {
                if core.storage.like_track(track, now).is_ok() {
                    added += 1;
                }
            }
            core.app.library = core.storage.library_tracks().map_err(|e| e.to_string())?;
            core.app.config_dirty = true;
            Ok(added)
        }
        "playlist" => {
            let title = playlist_title
                .filter(|t| !t.trim().is_empty())
                .map(|t| t.trim().to_string())
                .unwrap_or_else(|| format!("Лайки {}", kind.label()));
            let mut playlist = vessel_core::model::Playlist::new(title, now_ms());
            playlist.is_public = false;
            for track in tracks {
                playlist.push_unique(track);
            }
            core.storage
                .save_playlist(&playlist)
                .map_err(|e| e.to_string())?;
            core.app.playlists.insert(0, playlist.clone());
            core.app.playlists_dirty = true;
            sync_playlist_if_authenticated(&core, playlist.id);
            Ok(playlist.tracks.len())
        }
        _ => Err("неизвестная цель импорта".to_string()),
    }
}

#[tauri::command]
pub async fn import_tracks_batch(
    core: CoreState<'_>,
    tracks: Vec<TrackRef>,
) -> Result<usize, String> {
    let mut added = 0;
    let mut core = lock(&core);
    super::common::validate_playable_tracks(&core, &tracks)?;
    let now = now_ms();
    for track in tracks {
        let key = track.provider_key();
        if !core.app.library.iter().any(|t| t.provider_key() == key) {
            if let Ok(()) = core.storage.like_track(&track, now) {
                core.app.library.push(track);
                added += 1;
            }
        }
    }
    Ok(added)
}

#[tauri::command]
pub async fn get_followed_artists(
    core: CoreState<'_>,
) -> Result<Vec<vessel_core::model::FollowedArtist>, String> {
    let core = lock(&core);
    core.storage
        .list_followed_artists()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn follow_artist(
    core: CoreState<'_>,
    artist: vessel_core::model::FollowedArtist,
) -> Result<(), String> {
    let auth_ctx = {
        let core = lock(&core);
        core.storage
            .follow_artist(&artist)
            .map_err(|e| e.to_string())?;

        if let vessel_core::user::AccountState::Authenticated { user_id, .. } = &core.account_state
        {
            let _ = core.storage.remove_pending_artist_deletion(
                user_id,
                artist.provider.as_str(),
                &artist.id,
            );
            let secrets = vessel_core::secrets::SecretStore::new(core.paths.secrets_file.clone());
            secrets
                .get_named("vessel-user-session")
                .ok()
                .flatten()
                .map(|token| (secrets, token))
        } else {
            None
        }
    };

    if let Some((secrets, token)) = auth_ctx {
        let artist_clone = artist.clone();
        tokio::spawn(async move {
            if let Ok(client) = super::auth::official_client_with_secrets(secrets).await {
                let req = vessel_core::protocol::FollowArtistRequest {
                    artist: artist_clone,
                };
                if let Err(e) = client.user_follow_artist(&token, &req).await {
                    vessel_core::dlog!("[vessel] follow_artist network sync failed: {e}");
                }
            }
        });
    }

    Ok(())
}

#[tauri::command]
pub async fn unfollow_artist(
    core: CoreState<'_>,
    id: String,
    provider: Option<String>,
    name: Option<String>,
) -> Result<bool, String> {
    let (deleted_any, targets_to_sync, auth_ctx) = {
        let core = lock(&core);
        let mut targets: Vec<(String, String)> = Vec::new();
        let primary = core
            .storage
            .find_followed_artist(&id, name.as_deref())
            .ok()
            .flatten();

        let fallback_prov = provider.unwrap_or_else(|| "spotify".to_string());
        if let Some(ref found) = primary {
            targets.push((found.provider.as_str().to_string(), found.id.clone()));
            for dup in core
                .storage
                .find_followed_artists_by_name(&found.name)
                .unwrap_or_default()
            {
                let pair = (dup.provider.as_str().to_string(), dup.id);
                if !targets.contains(&pair) {
                    targets.push(pair);
                }
            }
        } else {
            targets.push((fallback_prov.clone(), id.clone()));
            if let Some(ref raw_name) = name {
                for dup in core
                    .storage
                    .find_followed_artists_by_name(raw_name)
                    .unwrap_or_default()
                {
                    let pair = (dup.provider.as_str().to_string(), dup.id);
                    if !targets.contains(&pair) {
                        targets.push(pair);
                    }
                }
            }
        }

        let mut deleted_any = false;
        for (_, target_id) in &targets {
            if core
                .storage
                .unfollow_artist(target_id)
                .map_err(|e| e.to_string())?
            {
                deleted_any = true;
            }
        }

        if let vessel_core::user::AccountState::Authenticated { user_id, .. } = &core.account_state
        {
            for (prov_str, target_id) in &targets {
                let _ = core
                    .storage
                    .record_pending_artist_deletion(user_id, prov_str, target_id);
            }
            let secrets = vessel_core::secrets::SecretStore::new(core.paths.secrets_file.clone());
            let ctx = secrets
                .get_named("vessel-user-session")
                .ok()
                .flatten()
                .map(|token| (secrets, token, user_id.clone()));
            (deleted_any, targets, ctx)
        } else {
            (deleted_any, targets, None)
        }
    };

    if let Some((secrets, token, uid)) = auth_ctx {
        let core_storage = {
            let core = lock(&core);
            core.storage.clone()
        };
        tokio::spawn(async move {
            if let Ok(client) = super::auth::official_client_with_secrets(secrets).await {
                for (prov_clone, id_clone) in targets_to_sync {
                    let prov_kind = match prov_clone.as_str() {
                        "soundcloud" | "sound_cloud" => {
                            vessel_core::model::ProviderKind::SoundCloud
                        }
                        "yandex" | "yandex_music" => vessel_core::model::ProviderKind::YandexMusic,
                        "deezer" => vessel_core::model::ProviderKind::Deezer,
                        "spotify" => vessel_core::model::ProviderKind::Spotify,
                        "youtube_music" | "you_tube_music" => {
                            vessel_core::model::ProviderKind::YouTubeMusic
                        }
                        _ => vessel_core::model::ProviderKind::Spotify,
                    };
                    let req = vessel_core::protocol::UnfollowArtistRequest {
                        provider: prov_kind,
                        id: id_clone.clone(),
                    };
                    match client.user_unfollow_artist(&token, &req).await {
                        Ok(_) => {
                            let _ = core_storage.remove_pending_artist_deletion(
                                &uid,
                                &prov_clone,
                                &id_clone,
                            );
                        }
                        Err(e) => {
                            vessel_core::dlog!("[vessel] unfollow_artist network sync failed: {e}");
                        }
                    }
                }
            }
        });
    }

    Ok(deleted_any)
}

#[tauri::command]
pub async fn auth_sync_followed_artists(
    core: CoreState<'_>,
) -> Result<Vec<vessel_core::model::FollowedArtist>, String> {
    let (secrets, token, user_id) = {
        let core = lock(&core);
        if let vessel_core::user::AccountState::Authenticated { user_id, .. } = &core.account_state
        {
            let secrets = vessel_core::secrets::SecretStore::new(core.paths.secrets_file.clone());
            let token = secrets
                .get_named("vessel-user-session")
                .ok()
                .flatten()
                .ok_or_else(|| "Нет активной сессии пользователя".to_string())?;
            (secrets, token, user_id.clone())
        } else {
            return Err("Пользователь не авторизован".to_string());
        }
    };

    let client = super::auth::official_client_with_secrets(secrets).await?;

    // 1. Сбрасываем накопленные локальные удаления
    let pending_deletions = {
        let core = lock(&core);
        core.storage
            .list_pending_artist_deletions(&user_id)
            .unwrap_or_default()
    };

    for (prov_str, art_id) in pending_deletions {
        let prov_kind = match prov_str.as_str() {
            "soundcloud" | "sound_cloud" => vessel_core::model::ProviderKind::SoundCloud,
            "yandex" | "yandex_music" => vessel_core::model::ProviderKind::YandexMusic,
            "deezer" => vessel_core::model::ProviderKind::Deezer,
            "spotify" => vessel_core::model::ProviderKind::Spotify,
            "youtube_music" | "you_tube_music" => vessel_core::model::ProviderKind::YouTubeMusic,
            _ => vessel_core::model::ProviderKind::Spotify,
        };
        let req = vessel_core::protocol::UnfollowArtistRequest {
            provider: prov_kind,
            id: art_id.clone(),
        };
        if client.user_unfollow_artist(&token, &req).await.is_ok() {
            let core = lock(&core);
            let _ = core
                .storage
                .remove_pending_artist_deletion(&user_id, &prov_str, &art_id);
        }
    }

    // 2. Получаем актуальный локальный список подписок
    let local_artists = {
        let core = lock(&core);
        core.storage.list_followed_artists().unwrap_or_default()
    };

    // 3. Отправляем на сервер для двухстороннего слияния
    let sync_req = vessel_core::protocol::SyncArtistsRequest {
        artists: local_artists,
    };
    let sync_resp = client
        .user_sync_artists(&token, &sync_req)
        .await
        .map_err(|e| e.to_string())?;

    // 4. Проверяем оставшиеся ожидающие удаления
    let remaining_deletions = {
        let core = lock(&core);
        core.storage
            .list_pending_artist_deletions(&user_id)
            .unwrap_or_default()
    };

    let core = lock(&core);
    for artist in sync_resp.artists {
        let prov_str = artist.provider.as_str();
        let is_pending_deletion = remaining_deletions.iter().any(|(p, id)| {
            (p == prov_str || p == &format!("{:?}", artist.provider).to_lowercase())
                && id == &artist.id
        });

        if !is_pending_deletion {
            let _ = core.storage.follow_artist(&artist);
        }
    }

    core.storage
        .list_followed_artists()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn is_artist_followed(
    core: CoreState<'_>,
    id: String,
    name: Option<String>,
) -> Result<bool, String> {
    let core = lock(&core);
    core.storage
        .find_followed_artist(&id, name.as_deref())
        .map(|opt| opt.is_some())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_playlist_is_album(
    core: CoreState<'_>,
    id: String,
    is_album: bool,
) -> Result<(), String> {
    let mut core = lock(&core);
    let playlist_id = uuid::Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    if let Some(pl) = core.app.playlists.iter_mut().find(|p| p.id == playlist_id) {
        pl.is_album = is_album;
        let pl_clone = pl.clone();
        core.storage
            .save_playlist(&pl_clone)
            .map_err(|e| e.to_string())?;
        core.app.playlists_dirty = true;
    }
    Ok(())
}
