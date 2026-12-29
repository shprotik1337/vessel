use vessel_core::{
    audio::equalizer::{EARS_BAND_COUNT, EarsBandParams},
    model::TrackRef,
    storage::HistoryEntry,
};

use super::common::{lock, repeat_from_str, CoreState};
use super::community::CommunityState;

fn ensure_not_room_guest(community: &CommunityState<'_>) -> Result<(), String> {
    if community.is_guest_in_room() {
        return Err("В комнате воспроизведением управляет создатель".to_string());
    }
    Ok(())
}

fn sanitize_playback_collection(
    collection: Option<vessel_core::protocol::PlaybackCollectionContext>,
) -> Option<vessel_core::protocol::PlaybackCollectionContext> {
    let mut col = collection?;
    if let Some(ref raw_url) = col.playlist_url {
        let trimmed = raw_url.trim();
        let Ok(parsed) = url::Url::parse(trimmed) else {
            return None;
        };
        if vessel_core::model::is_private_external_playlist_url(&parsed) {
            return None;
        }
        if !col.is_album && !vessel_core::model::is_shareable_external_playlist_url(&parsed) {
            return None;
        }
        col.playlist_url = Some(trimmed.to_string());
    }
    Some(col)
}

/// Проверяет безопасность URL трека перед воспроизведением:
/// - запрещает сетевые UNC `file://server/...` и небезопасные пути;
#[tauri::command]
pub async fn set_playback_context(
    core: CoreState<'_>,
    context: Option<String>,
    wave_session_id: Option<String>,
    collection: Option<vessel_core::protocol::PlaybackCollectionContext>,
) -> Result<(), String> {
    let safe_collection = sanitize_playback_collection(collection);
    let mut core = lock(&core);
    core.runtime
        .set_playback_context(parse_telemetry_context(context.as_deref()), wave_session_id);
    core.runtime.set_playback_collection_context(safe_collection);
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

#[tauri::command]
pub async fn play(
    core: CoreState<'_>,
    community: CommunityState<'_>,
    mut track: TrackRef,
    context: Option<String>,
    wave_session_id: Option<String>,
    collection: Option<vessel_core::protocol::PlaybackCollectionContext>,
) -> Result<(), String> {
    track.origin = vessel_core::model::TrackOrigin::Original;
    ensure_not_room_guest(&community)?;
    super::common::validate_playable_track_async(&core, &track).await?;
    let mut core = lock(&core);
    if !track.capability.can_play() {
        return Err("Этот трек недоступен для воспроизведения".to_string());
    }
    let has_explicit_ctx = context.is_some() || wave_session_id.is_some() || collection.is_some();
    let safe_collection = sanitize_playback_collection(collection);
    if context.is_some() || wave_session_id.is_some() {
        core.runtime
            .set_playback_context(parse_telemetry_context(context.as_deref()), wave_session_id);
    }
    if has_explicit_ctx {
        core.runtime.set_playback_collection_context(safe_collection);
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
    keep_order: Option<bool>,
) -> Result<(), String> {
    ensure_not_room_guest(&community)?;
    super::common::validate_playable_tracks_async(&core, &tracks).await?;
    let mut core = lock(&core);
    if tracks.is_empty() {
        return Err("нет треков".to_string());
    }
    let start = start.min(tracks.len() - 1);
    if !tracks[start].capability.can_play() {
        return Err("Выбранный трек недоступен для воспроизведения".to_string());
    }
    let has_explicit_ctx = context.is_some() || wave_session_id.is_some() || collection.is_some();
    let safe_collection = sanitize_playback_collection(collection);
    if context.is_some() || wave_session_id.is_some() {
        core.runtime
            .set_playback_context(parse_telemetry_context(context.as_deref()), wave_session_id);
    }
    if has_explicit_ctx {
        core.runtime.set_playback_collection_context(safe_collection);
    }
    if keep_order.unwrap_or(false) {
        core.app.gui_play_tracks_in_order(tracks, start);
    } else {
        core.app.gui_play_tracks(tracks, start);
    }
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
    mut track: TrackRef,
) -> Result<(), String> {
    track.origin = vessel_core::model::TrackOrigin::Original;
    ensure_not_room_guest(&community)?;
    super::common::validate_playable_track_async(&core, &track).await?;
    let mut core = lock(&core);
    core.app.gui_add_to_queue(track);
    Ok(())
}

#[tauri::command]
pub async fn add_to_queue_batch(
    core: CoreState<'_>,
    community: CommunityState<'_>,
    tracks: Vec<TrackRef>,
) -> Result<(), String> {
    ensure_not_room_guest(&community)?;
    if tracks.is_empty() {
        return Ok(());
    }
    super::common::validate_playable_tracks_async(&core, &tracks).await?;
    let mut core = lock(&core);
    for track in tracks {
        core.app.gui_add_to_queue(track);
    }
    Ok(())
}

#[tauri::command]
pub async fn play_next(
    core: CoreState<'_>,
    community: CommunityState<'_>,
    mut track: TrackRef,
) -> Result<(), String> {
    track.origin = vessel_core::model::TrackOrigin::Original;
    ensure_not_room_guest(&community)?;
    super::common::validate_playable_track_async(&core, &track).await?;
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
    super::common::validate_playable_tracks_async(&core, &tracks).await?;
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
    let id = uuid::Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let playlist_tracks = {
        let core = lock(&core);
        core.app
            .playlists
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.tracks.clone())
    };
    if let Some(ref tracks) = playlist_tracks {
        super::common::validate_playable_tracks_async(&core, tracks).await?;
    }
    let mut core = lock(&core);
    let pl_meta = core.app.playlists.iter().find(|p| p.id == id).map(|p| {
        let ctx = if p.is_album {
            vessel_core::protocol::TelemetryContext::Album
        } else {
            vessel_core::protocol::TelemetryContext::Playlist
        };
        // Личные публичные плейлисты из библиотеки пользователя (включая импортированные с других платформ)
        // отправляют собственный `playlist_id` (kind = 'vessel'), чтобы в Чартах подтягивались живые правки
        // и ник владельца Vessel. Альбомы идут как `is_album = true` с `source_url`.
        // Fail-closed C-PRIV-01: если у плейлиста есть приватный или не-shareable `source_url`, возвращаем `None`.
        let source_url_allowed = p.source_url.as_ref().is_none_or(|u| {
            !vessel_core::model::is_private_external_playlist_url(u)
                && vessel_core::model::is_shareable_external_playlist_url(u)
        });
        let coll = if p.is_album {
            Some(vessel_core::protocol::PlaybackCollectionContext {
                playlist_id: None,
                playlist_url: p.source_url.as_ref().map(|u| u.to_string()),
                title: Some(p.title.clone()),
                author: p.artist_name.clone(),
                cover_url: p
                    .cover_url
                    .as_ref()
                    .filter(|u| matches!(u.scheme(), "https" | "http"))
                    .map(|u| u.to_string()),
                is_album: true,
            })
        } else if p.is_public && source_url_allowed {
            Some(vessel_core::protocol::PlaybackCollectionContext {
                playlist_id: Some(p.id.to_string()),
                playlist_url: None,
                title: Some(p.title.clone()),
                author: p.artist_name.clone(),
                cover_url: p
                    .cover_url
                    .as_ref()
                    .filter(|u| matches!(u.scheme(), "https" | "http"))
                    .map(|u| u.to_string()),
                is_album: false,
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
    let storage = {
        let core = lock(&core);
        core.storage.clone()
    };
    tokio::task::spawn_blocking(move || storage.recent_history(100))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn clear_history(core: CoreState<'_>) -> Result<(), String> {
    let storage = {
        let core = lock(&core);
        core.storage.clone()
    };
    vessel_core::storage::run_persist_job_async(move || storage.clear_history())
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    let mut core = lock(&core);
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

pub use vessel_core::ipc::EqualizerBandDto;

#[tauri::command]
pub async fn set_equalizer(
    core: CoreState<'_>,
    enabled: bool,
    bands: Vec<EqualizerBandDto>,
) -> Result<Option<u32>, String> {
    for band in &bands {
        if !band.frequency.is_finite() || !band.gain_db.is_finite() || !band.q.is_finite() {
            return Err("Некорректные числовые параметры эквалайзера".to_string());
        }
    }
    let bands: [EarsBandParams; EARS_BAND_COUNT] = bands
        .iter()
        .map(|band| EarsBandParams {
            frequency: band.frequency,
            gain_db: band.gain_db,
            q: band.q,
        })
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| format!("Эквалайзер ожидает {EARS_BAND_COUNT} полос"))?;
    let core = lock(&core);
    Ok(core.runtime.set_audio_equalizer(enabled, &bands))
}

#[tauri::command]
pub async fn set_audio_preamp(core: CoreState<'_>, db: f32) -> Result<(), String> {
    if !db.is_finite() {
        return Err("Некорректное значение preamp".to_string());
    }
    let core = lock(&core);
    core.runtime.set_audio_preamp(db);
    Ok(())
}

#[tauri::command]
pub async fn set_playback_speed(
    core: CoreState<'_>,
    community: CommunityState<'_>,
    rate: f32,
) -> Result<(), String> {
    ensure_not_room_guest(&community)?;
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
