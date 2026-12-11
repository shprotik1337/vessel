use vessel_core::{model::TrackRef, storage::HistoryEntry};

use super::common::{lock, repeat_from_str, CoreState};
use super::community::CommunityState;

fn ensure_not_room_guest(community: &CommunityState<'_>) -> Result<(), String> {
    if community.is_guest_in_room() {
        return Err("В комнате воспроизведением управляет создатель".to_string());
    }
    Ok(())
}

/// Проверяет безопасность URL трека перед воспроизведением:
/// - запрещает сетевые UNC `file://server/...` и небезопасные пути;
/// - запрещает не-Local трекам указывать произвольный `file://` вне офлайн-кэша треков.
fn validate_playable_track(track: &TrackRef) -> Result<(), String> {
    if track.web_url.scheme().eq_ignore_ascii_case("file") {
        let has_remote_host = track
            .web_url
            .host_str()
            .is_some_and(|h| !h.is_empty() && !h.eq_ignore_ascii_case("localhost"));
        if has_remote_host {
            return Err("Сетевые UNC-пути file:// запрещены".to_string());
        }
        let path = track
            .web_url
            .to_file_path()
            .map_err(|_| "Некорректный локальный путь трека".to_string())?;
        if !super::common::is_safe_local_path(&path) {
            return Err("Недопустимый локальный путь трека".to_string());
        }
        if track.provider != vessel_core::model::ProviderKind::Local {
            let allowed_cache = std::fs::canonicalize(
                vessel_core::provider::cache::track_cache_dir(),
            )
            .ok();
            let canon = std::fs::canonicalize(&path).ok();
            let in_cache = match (&allowed_cache, &canon) {
                (Some(root), Some(target)) => target.starts_with(root),
                _ => false,
            };
            if !in_cache {
                return Err("Недопустимый URL file:// для сетевого трека".to_string());
            }
        }
    }
    Ok(())
}

fn parse_telemetry_context(raw: Option<&str>) -> vessel_core::protocol::TelemetryContext {
    use vessel_core::protocol::TelemetryContext;
    match raw.map(str::trim).unwrap_or_default() {
        "wave" => TelemetryContext::Wave,
        "search" => TelemetryContext::Search,
        "playlist" => TelemetryContext::Playlist,
        "album" => TelemetryContext::Album,
        "artist" => TelemetryContext::Artist,
        "favorites" => TelemetryContext::Favorites,
        "recent" => TelemetryContext::Recent,
        "queue" => TelemetryContext::Queue,
        _ => TelemetryContext::Other,
    }
}

/// Проверяет, можно ли безопасно учитывать внешний URL плейлиста в публичных Чартах:
/// отсекает персональные списки, секретные токены и альбомы.
fn is_shareable_external_playlist_url(url: &url::Url) -> bool {
    if !matches!(url.scheme(), "https" | "http") {
        return false;
    }
    let host = url
        .host_str()
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let segments: Vec<&str> = url
        .path_segments()
        .map(|s| s.filter(|p| !p.is_empty()).collect())
        .unwrap_or_default();
    if segments.iter().any(|s| *s == "album") {
        return false;
    }
    if matches!(host.as_str(), "soundcloud.com" | "www.soundcloud.com" | "m.soundcloud.com") {
        return segments.len() == 3
            && segments[1] == "sets"
            && !segments[0].starts_with("s-")
            && !segments[2].starts_with("s-");
    }
    if matches!(host.as_str(), "music.youtube.com" | "www.youtube.com" | "youtube.com") {
        let list_id = if segments.first() == Some(&"playlist") {
            url.query_pairs()
                .find_map(|(k, v)| (k == "list").then(|| v.into_owned()))
        } else if segments.first() == Some(&"browse") && segments.len() == 2 {
            segments[1].strip_prefix("VL").map(str::to_string)
        } else {
            None
        };
        let Some(id) = list_id else {
            return false;
        };
        let upper = id.trim().to_ascii_uppercase();
        return !matches!(upper.as_str(), "LM" | "WL" | "LL" | "SE" | "SS")
            && !upper.starts_with("RD")
            && !upper.starts_with("FE")
            && !upper.starts_with("OLAK5UY_")
            && !upper.starts_with("MPRE");
    }
    if matches!(
        host.as_str(),
        "music.yandex.ru" | "music.yandex.com" | "music.yandex.by" | "music.yandex.kz"
    ) {
        if segments.len() == 4 && segments[0] == "users" && segments[2] == "playlists" {
            return segments[3] != "3";
        }
        return segments.len() == 2 && segments[0] == "playlists";
    }
    matches!(
        host.as_str(),
        "open.spotify.com" | "play.spotify.com" | "deezer.com" | "www.deezer.com"
    )
}

#[tauri::command]
pub async fn set_playback_context(
    core: CoreState<'_>,
    context: Option<String>,
    wave_session_id: Option<String>,
    collection: Option<vessel_core::protocol::PlaybackCollectionContext>,
) -> Result<(), String> {
    let mut core = lock(&core);
    core.runtime
        .set_playback_context(parse_telemetry_context(context.as_deref()), wave_session_id);
    core.runtime.set_playback_collection_context(collection);
    Ok(())
}

#[tauri::command]
pub async fn play(
    core: CoreState<'_>,
    community: CommunityState<'_>,
    track: TrackRef,
    context: Option<String>,
    wave_session_id: Option<String>,
    collection: Option<vessel_core::protocol::PlaybackCollectionContext>,
) -> Result<(), String> {
    ensure_not_room_guest(&community)?;
    validate_playable_track(&track)?;
    let mut core = lock(&core);
    if !track.capability.can_play() {
        return Err("Этот трек недоступен для воспроизведения".to_string());
    }
    let has_explicit_ctx = context.is_some() || wave_session_id.is_some() || collection.is_some();
    if context.is_some() || wave_session_id.is_some() {
        core.runtime
            .set_playback_context(parse_telemetry_context(context.as_deref()), wave_session_id);
    }
    if has_explicit_ctx {
        core.runtime.set_playback_collection_context(collection);
    }
    core.app.gui_play_tracks(vec![track], 0);
    Ok(())
}

#[tauri::command]
pub async fn play_tracks(
    core: CoreState<'_>,
    community: CommunityState<'_>,
    tracks: Vec<TrackRef>,
    start: usize,
    context: Option<String>,
    wave_session_id: Option<String>,
    collection: Option<vessel_core::protocol::PlaybackCollectionContext>,
) -> Result<(), String> {
    ensure_not_room_guest(&community)?;
    for track in &tracks {
        validate_playable_track(track)?;
    }
    let mut core = lock(&core);
    if tracks.is_empty() {
        return Err("нет треков".to_string());
    }
    let start = start.min(tracks.len() - 1);
    if !tracks[start].capability.can_play() {
        return Err("Выбранный трек недоступен для воспроизведения".to_string());
    }
    let has_explicit_ctx = context.is_some() || wave_session_id.is_some() || collection.is_some();
    if context.is_some() || wave_session_id.is_some() {
        core.runtime
            .set_playback_context(parse_telemetry_context(context.as_deref()), wave_session_id);
    }
    if has_explicit_ctx {
        core.runtime.set_playback_collection_context(collection);
    }
    core.app.gui_play_tracks(tracks, start);
    Ok(())
}

#[tauri::command]
pub async fn play_queue_index(
    core: CoreState<'_>,
    community: CommunityState<'_>,
    index: usize,
    context: Option<String>,
    wave_session_id: Option<String>,
) -> Result<(), String> {
    ensure_not_room_guest(&community)?;
    let mut core = lock(&core);
    if context.is_some() || wave_session_id.is_some() {
        core.runtime
            .set_playback_context(parse_telemetry_context(context.as_deref()), wave_session_id);
    }
    if !core.app.gui_play_queue_index(index) {
        return Err("Не удалось переключить трек в очереди".to_string());
    }
    Ok(())
}

#[tauri::command]
pub async fn toggle_playback(
    core: CoreState<'_>,
    community: CommunityState<'_>,
) -> Result<(), String> {
    ensure_not_room_guest(&community)?;
    let mut core = lock(&core);
    core.app.control_toggle()
}

#[tauri::command]
pub async fn next(core: CoreState<'_>, community: CommunityState<'_>) -> Result<(), String> {
    ensure_not_room_guest(&community)?;
    let mut core = lock(&core);
    if core.app.queue.is_empty() {
        return Err("очередь пуста".to_string());
    }
    core.app.control_next();
    Ok(())
}

#[tauri::command]
pub async fn previous(core: CoreState<'_>, community: CommunityState<'_>) -> Result<(), String> {
    ensure_not_room_guest(&community)?;
    let mut core = lock(&core);
    if core.app.queue.is_empty() {
        return Err("очередь пуста".to_string());
    }
    core.app.control_previous();
    Ok(())
}

#[tauri::command]
pub async fn seek(
    core: CoreState<'_>,
    community: CommunityState<'_>,
    position_ms: u64,
) -> Result<(), String> {
    ensure_not_room_guest(&community)?;
    vessel_core::dlog!("[seek] invoke position_ms={}", position_ms);
    let mut core = lock(&core);
    core.app.gui_seek_to(position_ms);
    vessel_core::dlog!("[seek] effect queued");
    Ok(())
}

#[tauri::command]
pub async fn set_volume(core: CoreState<'_>, volume_percent: u8) -> Result<(), String> {
    let mut core = lock(&core);
    let volume = volume_percent.min(100);
    core.app.player.volume_percent = volume;
    core.app
        .gui_dispatch(vessel_core::effect::AppEffect::SetVolume(volume));
    core.app.config_dirty = true;
    Ok(())
}

#[tauri::command]
pub async fn stop(core: CoreState<'_>, community: CommunityState<'_>) -> Result<(), String> {
    ensure_not_room_guest(&community)?;
    let mut core = lock(&core);
    core.app.control_stop();
    Ok(())
}

#[tauri::command]
pub async fn set_shuffle(
    core: CoreState<'_>,
    community: CommunityState<'_>,
    on: bool,
) -> Result<(), String> {
    ensure_not_room_guest(&community)?;
    let mut core = lock(&core);
    core.app.gui_set_shuffle(on);
    Ok(())
}

#[tauri::command]
pub async fn set_repeat(
    core: CoreState<'_>,
    community: CommunityState<'_>,
    mode: String,
) -> Result<(), String> {
    ensure_not_room_guest(&community)?;
    let mut core = lock(&core);
    core.app.gui_set_repeat(repeat_from_str(&mode)?);
    Ok(())
}

#[tauri::command]
pub async fn add_to_queue(
    core: CoreState<'_>,
    community: CommunityState<'_>,
    track: TrackRef,
) -> Result<(), String> {
    ensure_not_room_guest(&community)?;
    validate_playable_track(&track)?;
    let mut core = lock(&core);
    core.app.gui_add_to_queue(track);
    Ok(())
}

#[tauri::command]
pub async fn play_next(
    core: CoreState<'_>,
    community: CommunityState<'_>,
    track: TrackRef,
) -> Result<(), String> {
    ensure_not_room_guest(&community)?;
    validate_playable_track(&track)?;
    let mut core = lock(&core);
    core.app.gui_play_next(track);
    Ok(())
}

#[tauri::command]
pub async fn remove_from_queue(
    core: CoreState<'_>,
    community: CommunityState<'_>,
    index: usize,
) -> Result<(), String> {
    ensure_not_room_guest(&community)?;
    let mut core = lock(&core);
    if index >= core.app.queue.len() {
        return Err("индекс вне очереди".to_string());
    }
    core.app.gui_remove_from_queue(index);
    Ok(())
}

#[tauri::command]
pub async fn move_queue_item(
    core: CoreState<'_>,
    community: CommunityState<'_>,
    from: usize,
    to: usize,
) -> Result<(), String> {
    ensure_not_room_guest(&community)?;
    let mut core = lock(&core);
    if from >= core.app.queue.len() || to >= core.app.queue.len() {
        return Err("индекс вне очереди".to_string());
    }
    core.app.gui_move_queue_item(from, to);
    Ok(())
}

#[tauri::command]
pub async fn reorder_queue(
    core: CoreState<'_>,
    community: CommunityState<'_>,
    tracks: Vec<TrackRef>,
) -> Result<(), String> {
    ensure_not_room_guest(&community)?;
    for track in &tracks {
        validate_playable_track(track)?;
    }
    let mut core = lock(&core);
    if tracks.is_empty() && !core.app.queue.is_empty() {
        return Err("пустой порядок очереди".to_string());
    }
    let now_key = core.app.now_playing.as_ref().map(|t| t.provider_key());
    if let Some(now_key) = now_key {
        if let Some(pos) = tracks.iter().position(|t| t.provider_key() == now_key) {
            core.app.queue_index = Some(pos);
        } else if tracks.is_empty() {
            core.app.queue_index = None;
        } else {
            core.app.queue_index = core.app.queue_index.map(|i| i.min(tracks.len() - 1));
        }
    } else if tracks.is_empty() {
        core.app.queue_index = None;
    }
    if core.app.unshuffled_queue.is_some() {
        core.app.unshuffled_queue = Some(tracks.clone());
    }
    core.app.queue = tracks;
    core.app.queue_dirty = true;
    Ok(())
}

#[tauri::command]
pub async fn clear_queue(
    core: CoreState<'_>,
    community: CommunityState<'_>,
) -> Result<(), String> {
    ensure_not_room_guest(&community)?;
    let mut core = lock(&core);
    core.app.control_queue_clear();
    Ok(())
}

#[tauri::command]
pub async fn play_playlist(
    core: CoreState<'_>,
    community: CommunityState<'_>,
    id: String,
) -> Result<(), String> {
    ensure_not_room_guest(&community)?;
    let mut core = lock(&core);
    let id = uuid::Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let pl_meta = core.app.playlists.iter().find(|p| p.id == id).map(|p| {
        let ctx = if p.is_album {
            vessel_core::protocol::TelemetryContext::Album
        } else {
            vessel_core::protocol::TelemetryContext::Playlist
        };
        // Приватные кастомные плейлисты Vessel (source_url == None && !is_public) никогда не передают метаданные;
        // импортированные публичные плейлисты передают только свой source_url без внутреннего id.
        let can_share_external = !p.is_album
            && p.source_url
                .as_ref()
                .is_some_and(is_shareable_external_playlist_url);
        let coll = if p.is_album || p.is_public || can_share_external {
            Some(vessel_core::protocol::PlaybackCollectionContext {
                playlist_id: if !p.is_album && p.source_url.is_none() {
                    Some(p.id.to_string())
                } else {
                    None
                },
                playlist_url: p.source_url.as_ref().map(|u| u.to_string()),
                title: Some(p.title.clone()),
                author: p.artist_name.clone(),
                cover_url: p
                    .cover_url
                    .as_ref()
                    .filter(|u| matches!(u.scheme(), "https" | "http"))
                    .map(|u| u.to_string()),
                is_album: p.is_album,
            })
        } else {
            None
        };
        (ctx, coll)
    });
    if !core.app.gui_play_playlist(id) {
        return Err("плейлист не найден или пуст".to_string());
    }
    if let Some((ctx, coll)) = pl_meta {
        core.runtime.set_playback_context(ctx, None);
        core.runtime.set_playback_collection_context(coll);
    }
    Ok(())
}

#[tauri::command]
pub async fn get_history(core: CoreState<'_>) -> Result<Vec<HistoryEntry>, String> {
    let core = lock(&core);
    core.storage.recent_history(100).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn clear_history(core: CoreState<'_>) -> Result<(), String> {
    let mut core = lock(&core);
    core.storage.clear_history().map_err(|e| e.to_string())?;
    core.app.gui_clear_history();
    Ok(())
}

#[tauri::command]
pub async fn set_crossfade(core: CoreState<'_>, duration_ms: u32) -> Result<(), String> {
    let core = lock(&core);
    core.runtime.set_audio_crossfade(duration_ms);
    Ok(())
}

#[tauri::command]
pub async fn set_audio_agc(core: CoreState<'_>, enabled: bool) -> Result<(), String> {
    let core = lock(&core);
    core.runtime.set_audio_agc(enabled);
    Ok(())
}

#[tauri::command]
pub async fn set_equalizer(
    core: CoreState<'_>,
    enabled: bool,
    gains: Vec<f32>,
) -> Result<(), String> {
    let core = lock(&core);
    core.runtime.set_audio_equalizer(enabled, &gains);
    Ok(())
}

#[tauri::command]
pub async fn set_audio_preamp(core: CoreState<'_>, db: f32) -> Result<(), String> {
    let core = lock(&core);
    core.runtime.set_audio_preamp(db);
    Ok(())
}

#[tauri::command]
pub async fn set_playback_speed(core: CoreState<'_>, rate: f32) -> Result<(), String> {
    let core = lock(&core);
    core.runtime.set_playback_speed(rate);
    Ok(())
}

#[tauri::command]
pub async fn fetch_server_lyrics(
    core: CoreState<'_>,
    track_name: Option<String>,
    artist_name: Option<String>,
    album_name: Option<String>,
    duration: Option<f64>,
    q: Option<String>,
    search: Option<bool>,
) -> Result<serde_json::Value, String> {
    let secrets_file = {
        let c = lock(&core);
        c.paths.secrets_file.clone()
    };
    let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
    let client = super::auth::official_client_with_secrets(secrets).await?;
    client
        .lyrics(
            track_name.as_deref(),
            artist_name.as_deref(),
            album_name.as_deref(),
            duration,
            q.as_deref(),
            search,
        )
        .await
        .map_err(|e| format!("{e:#}"))
}
