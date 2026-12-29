use tauri::Emitter;
use vessel_core::model::{Playlist, TrackRef};

use super::common::{lock, now_ms, provider_kind_from_str, CoreState};
use crate::GuiCore;

pub use vessel_core::ipc::TrackTime;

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

/// Собирает данные для фоновой синхронизации плейлиста с облаком БЕЗ блокирующих вызовов под Mutex<GuiCore>.
fn prepare_playlist_cloud_sync(
    core: &GuiCore,
    playlist_id: uuid::Uuid,
) -> Option<(u64, std::path::PathBuf, Playlist)> {
    if !core.account_state.is_authenticated() {
        return None;
    }
    let mut playlist = core
        .app
        .playlists
        .iter()
        .find(|p| p.id == playlist_id)
        .cloned()?;
    // Локальные файлы (`ProviderKind::Local` / `file://`) никогда не уходят в облако
    playlist
        .tracks
        .retain(|t| !super::common::is_local_or_file_track(t));
    Some((
        vessel_core::vault_sync::current_account_generation(),
        core.paths.secrets_file.clone(),
        playlist,
    ))
}

fn spawn_playlist_cloud_sync(sync_ctx: Option<(u64, std::path::PathBuf, Playlist)>) {
    let Some((start_gen, secrets_file, playlist)) = sync_ctx else {
        return;
    };
    tokio::spawn(async move {
        if vessel_core::vault_sync::current_account_generation() != start_gen {
            return;
        }
        let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
        let Some(token) = secrets
            .get_named_async("vessel-user-session")
            .await
            .ok()
            .flatten()
        else {
            return;
        };
        if vessel_core::vault_sync::current_account_generation() != start_gen {
            return;
        }
        if let Ok(client) = super::auth::official_client_with_secrets(secrets).await {
            let client = client.with_account_generation(start_gen);
            if let Err(err) = client.user_playlists_save_chunked(&token, &playlist).await {
                vessel_core::dlog!(
                    "[sync] user_playlists_save_chunked failed for playlist {}: {err}",
                    playlist.id
                );
            }
        }
    });
}

/// Чанкованно загружает не-локальные треки в облачное избранное (`/api/v1/user/library/import`)
/// и удаляет успешно подтверждённые ключи из локальной очереди `pending_library_imports`.
/// При обрыве сети недоотправленные треки остаются в `pending_library_imports` для доотправки при следующем старте.
async fn upload_library_chunks_to_cloud(
    storage: &vessel_core::storage::Storage,
    secrets_file: &std::path::Path,
    user_id: &str,
    start_gen: u64,
    tracks: &[TrackRef],
    base_liked_at_ms: i64,
) -> usize {
    let cloud_tracks: Vec<TrackRef> = tracks
        .iter()
        .filter(|t| !super::common::is_local_or_file_track(t))
        .cloned()
        .collect();
    if cloud_tracks.is_empty() {
        return 0;
    }
    if vessel_core::vault_sync::current_account_generation() != start_gen {
        return 0;
    }
    let secrets = vessel_core::secrets::SecretStore::new(secrets_file.to_path_buf());
    let Some(token) = secrets
        .get_named_async("vessel-user-session")
        .await
        .ok()
        .flatten()
    else {
        return 0;
    };
    if vessel_core::vault_sync::current_account_generation() != start_gen {
        return 0;
    }
    let client = match super::auth::official_client_with_secrets(secrets).await {
        Ok(c) => c.with_account_generation(start_gen),
        Err(err) => {
            vessel_core::dlog!("[sync] upload_library_chunks_to_cloud client init failed: {err}");
            return 0;
        }
    };

    let chunk_max = vessel_core::protocol::USER_LIBRARY_IMPORT_CHUNK_MAX;
    let mut synced = 0usize;
    for (chunk_idx, chunk) in cloud_tracks.chunks(chunk_max).enumerate() {
        if vessel_core::vault_sync::current_account_generation() != start_gen {
            break;
        }
        let chunk_offset = (chunk_idx * chunk_max) as i64;
        let req = vessel_core::protocol::ImportLibraryRequest {
            tracks: chunk.to_vec(),
            base_liked_at_ms: Some(base_liked_at_ms.saturating_sub(chunk_offset)),
        };

        let mut upload_ok = false;
        for attempt in 0..2 {
            match client.user_library_import(&token, &req).await {
                Ok(_) => {
                    upload_ok = true;
                    break;
                }
                Err(err) => {
                    vessel_core::dlog!(
                        "[sync] user_library_import chunk {} attempt {} failed: {err}",
                        chunk_idx + 1,
                        attempt + 1
                    );
                    if attempt == 0 {
                        tokio::time::sleep(std::time::Duration::from_millis(350)).await;
                    }
                }
            }
        }
        if !upload_ok {
            break;
        }

        let ack_keys: Vec<String> = chunk.iter().map(TrackRef::provider_key).collect();
        let storage_del = storage.clone();
        let uid_del = user_id.to_string();
        let _ = vessel_core::storage::run_persist_job_async(move || {
            storage_del.remove_pending_library_imports_if_gen(start_gen, &uid_del, &ack_keys)
        })
        .await;
        synced += chunk.len();
    }
    synced
}

#[tauri::command]
pub async fn toggle_favorite(core: CoreState<'_>, mut track: TrackRef) -> Result<bool, String> {
    track.origin = vessel_core::model::TrackOrigin::Original;
    let is_local = super::common::is_local_or_file_track(&track);
    let already_liked = {
        let core = lock(&core);
        core.app
            .library
            .iter()
            .any(|t| t.provider_key() == track.provider_key())
    };
    if !already_liked {
        super::common::validate_playable_track_async(&core, &track).await?;
    }
    let (liked, cloud_sync_opt) = {
        let mut core = lock(&core);
        let liked = core.app.gui_toggle_like_track(&track);
        let ctx = if core.account_state.is_authenticated() && !is_local {
            Some((
                vessel_core::vault_sync::current_account_generation(),
                core.paths.secrets_file.clone(),
            ))
        } else {
            None
        };
        (liked, ctx)
    };

    if let Some((start_gen, secrets_file)) = cloud_sync_opt {
        let track_clone = track.clone();
        tokio::spawn(async move {
            if vessel_core::vault_sync::current_account_generation() != start_gen {
                return;
            }
            let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
            let Some(token) = secrets
                .get_named_async("vessel-user-session")
                .await
                .ok()
                .flatten()
            else {
                return;
            };
            if vessel_core::vault_sync::current_account_generation() != start_gen {
                return;
            }
            if let Ok(client) = super::auth::official_client_with_secrets(secrets).await {
                let client = client.with_account_generation(start_gen);
                let req = vessel_core::protocol::ToggleLikeRequest { track: track_clone };
                let _ = client.user_library_toggle(&token, &req).await;
            }
        });
    }

    Ok(liked)
}

#[tauri::command]
pub async fn reorder_library(core: CoreState<'_>, from: usize, to: usize) -> Result<(), String> {
    let (start_gen, storage, order) = {
        let mut core = lock(&core);
        let len = core.app.library.len();
        if from >= len || to >= len {
            return Err("индекс вне библиотеки".to_string());
        }
        let track = core.app.library.remove(from);
        core.app.library.insert(to, track);
        let order: Vec<String> = core.app.library.iter().map(|t| t.provider_key()).collect();
        (
            vessel_core::vault_sync::current_account_generation(),
            core.storage.clone(),
            order,
        )
    };
    tauri::async_runtime::spawn_blocking(move || storage.reorder_library_if_gen(start_gen, &order))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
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

/// Определяет альбом по сегментам пути URL (согласовано с `ProviderRegistry::import_url`),
/// никогда не реагируя на query/fragment и заведомо приватные ссылки плейлистов.
fn is_album_source_url(url: &url::Url) -> bool {
    if vessel_core::model::is_private_external_playlist_url(url) {
        return false;
    }
    if url.scheme().eq_ignore_ascii_case("spotify")
        && url.path().to_ascii_lowercase().starts_with("album:")
    {
        return true;
    }
    if let Some(segs) = url.path_segments() {
        let mut prev_is_browse = false;
        for seg in segs {
            if seg.is_empty() {
                continue;
            }
            if seg.eq_ignore_ascii_case("album") {
                return true;
            }
            if prev_is_browse && seg.to_ascii_lowercase().starts_with("mpre") {
                return true;
            }
            prev_is_browse = seg.eq_ignore_ascii_case("browse");
        }
    }
    false
}

fn validate_playlist_cover_url(raw: &str) -> Result<url::Url, String> {
    let trimmed = raw.trim();
    if trimmed.len() > 512 * 1024 {
        return Err("Изображение обложки слишком большое (макс. 512 КБ)".to_string());
    }
    let parsed = url::Url::parse(trimmed).map_err(|e| e.to_string())?;
    match parsed.scheme() {
        "https" => {
            validate_http_url(&parsed, "cover_url")?;
            let official_url = vessel_core::config::active_official_server_url();
            if !vessel_core::protocol::is_allowed_image_url_with_official(trimmed, official_url) {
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
            let (header, b64_payload) = trimmed.split_once(";base64,").ok_or_else(|| {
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
    Ok(parsed)
}

#[tauri::command]
pub async fn save_imported_playlist(core: CoreState<'_>, playlist: Playlist) -> Result<(), String> {
    let mut playlist = playlist;
    for t in &mut playlist.tracks {
        t.origin = vessel_core::model::TrackOrigin::Original;
    }
    if let Some(ref src) = playlist.source_url {
        validate_http_url(src, "source_url")?;
    }
    if let Some(ref author_url) = playlist.author_url {
        validate_http_url(author_url, "author_url")?;
    }
    if let Some(ref cover) = playlist.cover_url {
        playlist.cover_url = Some(validate_playlist_cover_url(cover.as_str())?);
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
    if playlist
        .source_url
        .as_ref()
        .is_some_and(is_album_source_url)
    {
        playlist.is_album = true;
    }
    // Защита C-PRIV-01: запрещаем помечать приватный внешний плейлист как альбом (аналогично set_playlist_is_album).
    if playlist.is_album
        && playlist
            .source_url
            .as_ref()
            .is_some_and(vessel_core::model::is_private_external_playlist_url)
    {
        return Err("Нельзя пометить приватный плейлист как альбом".to_string());
    }
    if playlist.source_url.is_none() {
        // При сохранении чужого публичного плейлиста Vessel создаём собственную копию с новым UUID.
        playlist.id = uuid::Uuid::new_v4();
        playlist.is_public = !playlist.is_album;
    } else {
        playlist.is_public = !playlist.is_album
            && playlist.source_url.as_ref().is_some_and(|u| {
                !vessel_core::model::is_private_external_playlist_url(u)
                    && vessel_core::model::is_shareable_external_playlist_url(u)
            });
    }
    let kind_label = if playlist.is_album {
        "альбом"
    } else {
        "плейлист"
    };

    let (start_gen, storage, pl_rev, order, order_rev, sync_ctx) = {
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
        // Не допускаем перезаписи существующего плейлиста при коллизии UUID у внешнего source_url.
        if core.app.playlists.iter().any(|p| p.id == playlist.id) {
            playlist.id = uuid::Uuid::new_v4();
        }
        core.app.playlists.insert(0, playlist.clone());
        let order: Vec<String> = core.app.playlists.iter().map(|p| p.id.to_string()).collect();
        let sync_ctx = prepare_playlist_cloud_sync(&core, playlist.id);
        let start_gen = vessel_core::vault_sync::current_account_generation();
        let pl_rev = core.storage.next_playlist_rev(playlist.id);
        let order_rev = core.storage.next_playlists_order_rev_with(&order);
        (start_gen, core.storage.clone(), pl_rev, order, order_rev, sync_ctx)
    };
    let pl_save = playlist.clone();
    // Пишем строку плейлиста и порядок атомарно в одной задаче FIFO-очереди `vessel-persist`,
    // чтобы параллельный `reorder_playlists` не оставлял `position = NULL` и не воскрешал удалённые записи.
    vessel_core::storage::run_persist_job_async(move || {
        storage.save_playlist_and_order_if_gen_rev(start_gen, &pl_save, pl_rev, &order, order_rev)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;
    spawn_playlist_cloud_sync(sync_ctx);
    Ok(())
}

#[tauri::command]
pub async fn reorder_playlists(core: CoreState<'_>, order: Vec<String>) -> Result<(), String> {
    let (start_gen, storage, order_rev) = {
        let mut core = lock(&core);
        core.app.playlists.sort_by_key(|p| {
            order
                .iter()
                .position(|id| id == &p.id.to_string())
                .unwrap_or(usize::MAX)
        });
        let order_rev = core.storage.next_playlists_order_rev_with(&order);
        (
            vessel_core::vault_sync::current_account_generation(),
            core.storage.clone(),
            order_rev,
        )
    };
    vessel_core::storage::run_persist_job_async(move || {
        storage.save_playlists_order_if_gen_rev(start_gen, &order, order_rev)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn get_library_times(core: CoreState<'_>) -> Result<Vec<TrackTime>, String> {
    let storage = {
        let core = lock(&core);
        core.storage.clone()
    };
    tauri::async_runtime::spawn_blocking(move || {
        let times = storage
            .liked_tracks_with_time()
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|(track, ts)| TrackTime {
                key: frontend_track_key(&track),
                timestamp_ms: ts,
            })
            .collect();
        Ok(times)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_playlist_track_times(
    core: CoreState<'_>,
    id: String,
) -> Result<Vec<TrackTime>, String> {
    let id = uuid::Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let storage = {
        let core = lock(&core);
        core.storage.clone()
    };
    tauri::async_runtime::spawn_blocking(move || {
        let times = storage
            .playlist_track_times(id)
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|(track, ts)| TrackTime {
                key: frontend_track_key(&track),
                timestamp_ms: ts,
            })
            .collect();
        Ok(times)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn import_playlist_url(core: CoreState<'_>, url: String) -> Result<Playlist, String> {
    let start_gen = vessel_core::vault_sync::current_account_generation();
    let parsed = url::Url::parse(&url).map_err(|e| format!("Неверный URL: {e}"))?;
    let is_album = is_album_source_url(&parsed);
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
    if is_album {
        playlist.is_album = true;
        playlist.is_public = false;
    }
    // Внешние плейлисты по умолчанию приватны, если не прошли строгий белый список публичных URL
    if vessel_core::model::is_private_external_playlist_url(&parsed)
        || !vessel_core::model::is_shareable_external_playlist_url(&parsed)
    {
        playlist.is_public = false;
    }
    if let Some(ref returned_src) = playlist.source_url {
        if is_album_source_url(returned_src) {
            playlist.is_album = true;
            playlist.is_public = false;
        }
        if vessel_core::model::is_private_external_playlist_url(returned_src)
            || !vessel_core::model::is_shareable_external_playlist_url(returned_src)
        {
            playlist.is_public = false;
        }
    }
    let (storage, pl_rev, order, order_rev, sync_ctx) = {
        let mut core = lock(&core);
        if vessel_core::vault_sync::current_account_generation() != start_gen {
            return Err("Сессия аккаунта изменилась, импорт отменён".to_string());
        }
        if core.app.playlists.iter().any(|p| {
            p.source_url.as_ref() == Some(&parsed)
                || (playlist.source_url.is_some() && p.source_url == playlist.source_url)
        }) {
            return Err(format!("Этот {kind_label} уже добавлен в библиотеку"));
        }
        core.app.playlists.insert(0, playlist.clone());
        let order: Vec<String> = core.app.playlists.iter().map(|p| p.id.to_string()).collect();
        let sync_ctx = prepare_playlist_cloud_sync(&core, playlist.id);
        let pl_rev = core.storage.next_playlist_rev(playlist.id);
        let order_rev = core.storage.next_playlists_order_rev_with(&order);
        (core.storage.clone(), pl_rev, order, order_rev, sync_ctx)
    };
    let pl_save = playlist.clone();
    vessel_core::storage::run_persist_job_async(move || {
        storage.save_playlist_and_order_if_gen_rev(start_gen, &pl_save, pl_rev, &order, order_rev)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;
    if vessel_core::vault_sync::current_account_generation() == start_gen {
        spawn_playlist_cloud_sync(sync_ctx);
    }
    Ok(playlist)
}

#[tauri::command]
pub async fn create_playlist(
    core: CoreState<'_>,
    title: String,
    is_public: Option<bool>,
) -> Result<Playlist, String> {
    let trimmed = title.trim().to_string();
    if trimmed.is_empty() {
        return Err("Название плейлиста не может быть пустым".to_string());
    }
    let (start_gen, playlist, storage, pl_rev, order, order_rev, sync_ctx) = {
        let mut core = lock(&core);
        let id = core.app.gui_create_playlist(trimmed);
        // Без аргумента остаётся прежнее значение по умолчанию.
        if let Some(is_public) = is_public {
            if let Some(playlist) = core.app.playlists.iter_mut().find(|p| p.id == id) {
                playlist.is_public = is_public;
            }
        }
        let playlist = core
            .app
            .playlists
            .iter()
            .find(|p| p.id == id)
            .cloned()
            .ok_or_else(|| "плейлист не создался".to_string())?;
        let order: Vec<String> = core.app.playlists.iter().map(|p| p.id.to_string()).collect();
        let sync_ctx = prepare_playlist_cloud_sync(&core, playlist.id);
        let pl_rev = core.storage.next_playlist_rev(playlist.id);
        let order_rev = core.storage.next_playlists_order_rev_with(&order);
        (
            vessel_core::vault_sync::current_account_generation(),
            playlist,
            core.storage.clone(),
            pl_rev,
            order,
            order_rev,
            sync_ctx,
        )
    };
    let pl_save = playlist.clone();
    vessel_core::storage::run_persist_job_async(move || {
        storage.save_playlist_and_order_if_gen_rev(start_gen, &pl_save, pl_rev, &order, order_rev)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;
    spawn_playlist_cloud_sync(sync_ctx);
    Ok(playlist)
}

#[tauri::command]
pub async fn rename_playlist(core: CoreState<'_>, id: String, title: String) -> Result<(), String> {
    let trimmed = title.trim().to_string();
    if trimmed.is_empty() {
        return Err("Название плейлиста не может быть пустым".to_string());
    }
    let id = uuid::Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let (start_gen, storage, pl_opt, sync_ctx) = {
        let mut core = lock(&core);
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
        let pl = core
            .app
            .playlists
            .iter()
            .find(|p| p.id == id)
            .cloned()
            .map(|p| (p, core.storage.next_playlist_rev(id)));
        let sync_ctx = prepare_playlist_cloud_sync(&core, id);
        (
            vessel_core::vault_sync::current_account_generation(),
            core.storage.clone(),
            pl,
            sync_ctx,
        )
    };
    if let Some((pl, pl_rev)) = pl_opt {
        vessel_core::storage::run_persist_job_async(move || {
            storage.save_playlist_if_gen_rev(start_gen, &pl, pl_rev)
        })
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
    }
    spawn_playlist_cloud_sync(sync_ctx);
    Ok(())
}

#[tauri::command]
pub async fn set_playlist_description(
    core: CoreState<'_>,
    id: String,
    description: String,
) -> Result<(), String> {
    let trimmed = description.trim().chars().take(300).collect::<String>();
    let id = uuid::Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let (start_gen, storage, pl_opt, sync_ctx) = {
        let mut core = lock(&core);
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
        let pl = core
            .app
            .playlists
            .iter()
            .find(|p| p.id == id)
            .cloned()
            .map(|p| (p, core.storage.next_playlist_rev(id)));
        let sync_ctx = prepare_playlist_cloud_sync(&core, id);
        (
            vessel_core::vault_sync::current_account_generation(),
            core.storage.clone(),
            pl,
            sync_ctx,
        )
    };
    if let Some((pl, pl_rev)) = pl_opt {
        vessel_core::storage::run_persist_job_async(move || {
            storage.save_playlist_if_gen_rev(start_gen, &pl, pl_rev)
        })
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
    }
    spawn_playlist_cloud_sync(sync_ctx);
    Ok(())
}

#[tauri::command]
pub async fn delete_playlist(core: CoreState<'_>, id: String) -> Result<(), String> {
    let id = uuid::Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let (start_gen, storage, pl_rev, secrets_file_opt) = {
        let mut core = lock(&core);
        let start_gen = vessel_core::vault_sync::current_account_generation();
        core.app.gui_delete_playlist(id);
        let pl_rev = core.storage.next_playlist_rev(id);
        let cloud_sync = core
            .account_state
            .is_authenticated()
            .then(|| (start_gen, core.paths.secrets_file.clone()));
        (start_gen, core.storage.clone(), pl_rev, cloud_sync)
    };
    // Выполняем удаление строго в единой FIFO-очереди `vessel-persist` с монотонной ревизией,
    // чтобы более ранний `save_playlist` (включая вытесненную задачу) не мог воскресить плейлист.
    vessel_core::storage::run_persist_job_async(move || {
        storage.delete_playlist_if_gen_rev(start_gen, id, pl_rev)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;
    if let Some((start_gen, secrets_file)) = secrets_file_opt {
        tokio::spawn(async move {
            if vessel_core::vault_sync::current_account_generation() != start_gen {
                return;
            }
            let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
            if let Some(token) = secrets
                .get_named_async("vessel-user-session")
                .await
                .ok()
                .flatten()
            {
                if vessel_core::vault_sync::current_account_generation() != start_gen {
                    return;
                }
                if let Ok(client) = super::auth::official_client_with_secrets(secrets).await {
                    let client = client.with_account_generation(start_gen);
                    let req = vessel_core::protocol::DeletePlaylistRequest { id };
                    let _ = client.user_playlists_delete(&token, &req).await;
                }
            }
        });
    }
    Ok(())
}

#[tauri::command]
pub async fn add_to_playlist(
    core: CoreState<'_>,
    id: String,
    mut track: TrackRef,
) -> Result<bool, String> {
    track.origin = vessel_core::model::TrackOrigin::Original;
    super::common::validate_playable_track_async(&core, &track).await?;
    let uuid = uuid::Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let (res, telemetry_job, sync_ctx) = {
        let mut core = lock(&core);
        let res = core.app.gui_add_to_playlist(uuid, track.clone());
        if res {
            let _ = core.storage.next_playlist_rev(uuid);
        }
        let telemetry_job = if res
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
                outcome: vessel_core::protocol::TelemetryOutcome::AddToPlaylist,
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
                impression_id: None,
                local_hour: None,
                day_of_week: None,
                skip_at_ms: None,
            };
            let start_gen = vessel_core::vault_sync::current_account_generation();
            let storage = core.storage.clone();
            Some((storage, start_gen, ev))
        } else {
            None
        };
        let sync_ctx = prepare_playlist_cloud_sync(&core, uuid);
        (res, telemetry_job, sync_ctx)
    };
    if let Some((storage, start_gen, ev)) = telemetry_job {
        vessel_core::storage::enqueue_account_scoped_persist_job(move || {
            let _ = storage.enqueue_telemetry_if_gen(start_gen, &ev);
        });
    }
    spawn_playlist_cloud_sync(sync_ctx);
    Ok(res)
}

#[tauri::command]
pub async fn remove_from_playlist(
    core: CoreState<'_>,
    id: String,
    index: usize,
) -> Result<(), String> {
    let id = uuid::Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let sync_ctx = {
        let mut core = lock(&core);
        core.app.gui_remove_from_playlist(id, index);
        let _ = core.storage.next_playlist_rev(id);
        prepare_playlist_cloud_sync(&core, id)
    };
    spawn_playlist_cloud_sync(sync_ctx);
    Ok(())
}

#[tauri::command]
pub async fn reorder_playlist(
    core: CoreState<'_>,
    id: String,
    from: usize,
    to: usize,
) -> Result<(), String> {
    let id = uuid::Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let sync_ctx = {
        let mut core = lock(&core);
        core.app.gui_reorder_playlist(id, from, to);
        let _ = core.storage.next_playlist_rev(id);
        prepare_playlist_cloud_sync(&core, id)
    };
    spawn_playlist_cloud_sync(sync_ctx);
    Ok(())
}

#[tauri::command]
pub async fn set_playlist_public(
    core: CoreState<'_>,
    id: String,
    is_public: bool,
) -> Result<bool, String> {
    let id = uuid::Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let (expected_gen, storage, updated, pl_rev, sync_ctx) = {
        let mut core = lock(&core);
        let Some(playlist) = core.app.playlists.iter_mut().find(|p| p.id == id) else {
            return Err("Плейлист не найден".to_string());
        };
        if playlist.is_album {
            return Err("Альбом нельзя сделать публичным плейлистом".to_string());
        }
        if is_public {
            if let Some(ref src) = playlist.source_url {
                if vessel_core::model::is_private_external_playlist_url(src)
                    || !vessel_core::model::is_shareable_external_playlist_url(src)
                {
                    return Err("Приватный внешний плейлист нельзя сделать публичным".to_string());
                }
            }
        }
        playlist.is_public = is_public;
        playlist.updated_at_ms = now_ms();
        let updated = playlist.clone();
        core.app.mark_playlist_dirty(id);
        let pl_rev = core.storage.next_playlist_rev(id);
        let sync_ctx = prepare_playlist_cloud_sync(&core, id);
        (
            vessel_core::vault_sync::current_account_generation(),
            core.storage.clone(),
            updated,
            pl_rev,
            sync_ctx,
        )
    };
    vessel_core::storage::run_persist_job_async(move || {
        storage.save_playlist_if_gen_rev(expected_gen, &updated, pl_rev)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;
    spawn_playlist_cloud_sync(sync_ctx);
    Ok(is_public)
}

#[tauri::command]
pub async fn set_playlist_cover(
    core: CoreState<'_>,
    id: String,
    cover_url: Option<String>,
) -> Result<(), String> {
    let id = uuid::Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    {
        let core_g = lock(&core);
        if core_g
            .app
            .playlists
            .iter()
            .find(|p| p.id == id)
            .is_some_and(|p| p.is_album)
        {
            return Err("Обложку альбома нельзя изменить".to_string());
        }
    }
    let parsed_cover = match cover_url {
        Some(value) if !value.trim().is_empty() => Some(validate_playlist_cover_url(&value)?),
        _ => None,
    };
    let (start_gen, storage, pl_opt, sync_ctx) = {
        let mut core = lock(&core);
        // Повторно проверяем `is_album` под вторым локом (защита от TOCTOU).
        if core
            .app
            .playlists
            .iter()
            .find(|p| p.id == id)
            .is_some_and(|p| p.is_album)
        {
            return Err("Обложку альбома нельзя изменить".to_string());
        }
        core.app.gui_set_playlist_cover(id, parsed_cover);
        let pl = core
            .app
            .playlists
            .iter()
            .find(|p| p.id == id)
            .cloned()
            .map(|p| (p, core.storage.next_playlist_rev(id)));
        let sync_ctx = prepare_playlist_cloud_sync(&core, id);
        (
            vessel_core::vault_sync::current_account_generation(),
            core.storage.clone(),
            pl,
            sync_ctx,
        )
    };
    if let Some((pl, pl_rev)) = pl_opt {
        vessel_core::storage::run_persist_job_async(move || {
            storage.save_playlist_if_gen_rev(start_gen, &pl, pl_rev)
        })
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
    }
    spawn_playlist_cloud_sync(sync_ctx);
    Ok(())
}

#[tauri::command]
pub async fn import_likes(
    app: tauri::AppHandle,
    core: CoreState<'_>,
    provider: String,
    target: String,
    profile_url: Option<String>,
    playlist_title: Option<String>,
) -> Result<usize, String> {
    let kind = provider_kind_from_str(&provider)?;
    if target != "favorites" && target != "playlist" {
        return Err("неизвестная цель импорта".to_string());
    }
    let clean_url = profile_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let (start_gen, registry, storage, auth_ctx) = {
        let core = lock(&core);
        let auth = match &core.account_state {
            vessel_core::user::AccountState::Authenticated { user_id, .. } => {
                Some((user_id.clone(), core.paths.secrets_file.clone()))
            }
            _ => None,
        };
        (
            vessel_core::vault_sync::current_account_generation(),
            core.runtime.provider_registry(),
            core.storage.clone(),
            auth,
        )
    };
    let Some(provider_impl) = registry.get(kind) else {
        return Err(format!("{} не подключён", kind.label()));
    };

    const MAX_CURSOR_PAGES: usize = 60;
    const MAX_FAVORITES_IMPORT: usize = 10_000;
    const MAX_PLAYLIST_IMPORT: usize = 5_000;

    let emit_progress = |loaded: usize, synced: usize, done: bool| {
        let _ = app.emit_to(
            "main",
            "likes-import-progress",
            vessel_core::ipc::LikesImportProgressPayload {
                provider: kind.as_str().to_string(),
                target: target.clone(),
                loaded,
                synced,
                done,
            },
        );
    };

    match target.as_str() {
        "favorites" => {
            let base_now = now_ms();
            let mut cursor: Option<String> = None;
            let mut seen_cursors = std::collections::HashSet::<String>::new();
            let mut seen_keys = std::collections::HashSet::<String>::new();
            let mut total_loaded = 0usize;
            let mut total_synced = 0usize;

            for _ in 0..MAX_CURSOR_PAGES {
                if vessel_core::vault_sync::current_account_generation() != start_gen {
                    emit_progress(total_loaded, total_synced, true);
                    return Err("Сессия аккаунта изменилась, импорт отменён".to_string());
                }
                let page = match provider_impl
                    .liked_tracks_page(clean_url, cursor.as_deref())
                    .await
                {
                    Ok(page) => page,
                    Err(err) => {
                        if total_loaded > 0 {
                            vessel_core::dlog!(
                                "[import_likes] page error after {} tracks (keeping imported): {err:#}",
                                total_loaded
                            );
                            break;
                        }
                        emit_progress(0, 0, true);
                        return Err(format!("{err:#}"));
                    }
                };

                let mut page_tracks: Vec<TrackRef> = Vec::with_capacity(page.tracks.len());
                for track in page.tracks {
                    if total_loaded + page_tracks.len() >= MAX_FAVORITES_IMPORT {
                        break;
                    }
                    if seen_keys.insert(track.provider_key()) {
                        page_tracks.push(track);
                    }
                }

                if !page_tracks.is_empty() {
                    let page_base_ts = base_now.saturating_sub(total_loaded as i64);
                    let storage_save = storage.clone();
                    let tracks_for_db = page_tracks.clone();
                    let pending_uid = auth_ctx.as_ref().map(|(uid, _)| uid.clone());
                    let persisted = vessel_core::storage::run_persist_job_async(move || {
                        storage_save.like_tracks_batch_if_gen(
                            start_gen,
                            &tracks_for_db,
                            page_base_ts,
                            pending_uid.as_deref(),
                        )
                    })
                    .await
                    .map_err(|e| e.to_string())?
                    .map_err(|e| e.to_string())?;
                    if persisted.is_none() {
                        emit_progress(total_loaded, total_synced, true);
                        return Err("Сессия аккаунта изменилась, импорт отменён".to_string());
                    }

                    if let Some((ref uid, ref secrets_file)) = auth_ctx {
                        total_synced += upload_library_chunks_to_cloud(
                            &storage,
                            secrets_file,
                            uid,
                            start_gen,
                            &page_tracks,
                            page_base_ts,
                        )
                        .await;
                    }

                    total_loaded += page_tracks.len();
                    emit_progress(total_loaded, total_synced, false);
                }

                if total_loaded >= MAX_FAVORITES_IMPORT {
                    break;
                }
                match page.next_cursor {
                    Some(next) if !next.trim().is_empty() && seen_cursors.insert(next.clone()) => {
                        cursor = Some(next);
                    }
                    _ => break,
                }
            }

            emit_progress(total_loaded, total_synced, true);
            if total_loaded == 0 {
                return Err("лайков не найдено".to_string());
            }

            let storage_read = storage.clone();
            let library = tauri::async_runtime::spawn_blocking(move || {
                storage_read.library_tracks().map_err(|e| e.to_string())
            })
            .await
            .map_err(|e| e.to_string())??;

            let mut core = lock(&core);
            if vessel_core::vault_sync::current_account_generation() != start_gen {
                return Err("Сессия аккаунта изменилась, импорт отменён".to_string());
            }
            core.app.library = library;
            core.app.config_dirty = true;
            core.invalidate_state();
            Ok(total_loaded)
        }
        "playlist" => {
            let mut cursor: Option<String> = None;
            let mut seen_cursors = std::collections::HashSet::<String>::new();
            let mut all_tracks: Vec<TrackRef> = Vec::new();

            for _ in 0..MAX_CURSOR_PAGES {
                if vessel_core::vault_sync::current_account_generation() != start_gen {
                    emit_progress(all_tracks.len(), 0, true);
                    return Err("Сессия аккаунта изменилась, импорт отменён".to_string());
                }
                let page = match provider_impl
                    .liked_tracks_page(clean_url, cursor.as_deref())
                    .await
                {
                    Ok(page) => page,
                    Err(err) => {
                        if !all_tracks.is_empty() {
                            vessel_core::dlog!(
                                "[import_likes] playlist page error after {} tracks: {err:#}",
                                all_tracks.len()
                            );
                            break;
                        }
                        emit_progress(0, 0, true);
                        return Err(format!("{err:#}"));
                    }
                };
                if !page.tracks.is_empty() {
                    let remaining = MAX_PLAYLIST_IMPORT.saturating_sub(all_tracks.len());
                    all_tracks.extend(page.tracks.into_iter().take(remaining));
                    emit_progress(all_tracks.len(), 0, false);
                }
                if all_tracks.len() >= MAX_PLAYLIST_IMPORT {
                    break;
                }
                match page.next_cursor {
                    Some(next) if !next.trim().is_empty() && seen_cursors.insert(next.clone()) => {
                        cursor = Some(next);
                    }
                    _ => break,
                }
            }

            if all_tracks.is_empty() {
                emit_progress(0, 0, true);
                return Err("лайков не найдено".to_string());
            }

            let title = playlist_title
                .filter(|t| !t.trim().is_empty())
                .map(|t| t.trim().to_string())
                .unwrap_or_else(|| format!("Лайки {}", kind.label()));
            let mut playlist = vessel_core::model::Playlist::new(title, now_ms());
            playlist.is_public = false;
            playlist.extend_unique(all_tracks);
            let (pl_rev, order, order_rev, sync_ctx) = {
                let mut core = lock(&core);
                if vessel_core::vault_sync::current_account_generation() != start_gen {
                    emit_progress(playlist.tracks.len(), 0, true);
                    return Err("Сессия аккаунта изменилась, импорт отменён".to_string());
                }
                core.app.playlists.insert(0, playlist.clone());
                let order: Vec<String> =
                    core.app.playlists.iter().map(|p| p.id.to_string()).collect();
                let sync_ctx = prepare_playlist_cloud_sync(&core, playlist.id);
                let pl_rev = core.storage.next_playlist_rev(playlist.id);
                let order_rev = core.storage.next_playlists_order_rev_with(&order);
                core.invalidate_state();
                (pl_rev, order, order_rev, sync_ctx)
            };
            let pl_save = playlist.clone();
            vessel_core::storage::run_persist_job_async(move || {
                storage.save_playlist_and_order_if_gen_rev(
                    start_gen, &pl_save, pl_rev, &order, order_rev,
                )
            })
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
            if let Some((sync_gen, secrets_file, cloud_pl)) = sync_ctx
                && vessel_core::vault_sync::current_account_generation() == sync_gen
            {
                let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
                if let Some(token) = secrets
                    .get_named_async("vessel-user-session")
                    .await
                    .ok()
                    .flatten()
                    && let Ok(client) = super::auth::official_client_with_secrets(secrets).await
                {
                    let client = client.with_account_generation(sync_gen);
                    if let Err(err) = client.user_playlists_save_chunked(&token, &cloud_pl).await {
                        vessel_core::dlog!(
                            "[import_likes] playlist cloud sync failed for {}: {err}",
                            cloud_pl.id
                        );
                    }
                }
            }
            emit_progress(playlist.tracks.len(), playlist.tracks.len(), true);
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
    super::common::validate_playable_tracks_async(&core, &tracks).await?;
    let (start_gen, storage, existing_keys, auth_ctx) = {
        let core = lock(&core);
        let keys: std::collections::HashSet<String> =
            core.app.library.iter().map(TrackRef::provider_key).collect();
        let auth = match &core.account_state {
            vessel_core::user::AccountState::Authenticated { user_id, .. } => {
                Some((user_id.clone(), core.paths.secrets_file.clone()))
            }
            _ => None,
        };
        (
            vessel_core::vault_sync::current_account_generation(),
            core.storage.clone(),
            keys,
            auth,
        )
    };
    let now = now_ms();
    let to_add: Vec<TrackRef> = {
        let mut seen = existing_keys;
        tracks
            .into_iter()
            .filter(|t| seen.insert(t.provider_key()))
            .map(|mut t| {
                t.origin = vessel_core::model::TrackOrigin::Original;
                t
            })
            .collect()
    };
    if to_add.is_empty() {
        return Ok(0);
    }

    let storage_save = storage.clone();
    let tracks_for_db = to_add.clone();
    let pending_uid = auth_ctx.as_ref().map(|(uid, _)| uid.clone());
    let persisted = vessel_core::storage::run_persist_job_async(move || {
        storage_save.like_tracks_batch_if_gen(start_gen, &tracks_for_db, now, pending_uid.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;
    let Some(added) = persisted else {
        return Err("Сессия аккаунта изменилась, импорт отменён".to_string());
    };

    if let Some((ref uid, ref secrets_file)) = auth_ctx {
        let _ = upload_library_chunks_to_cloud(&storage, secrets_file, uid, start_gen, &to_add, now)
            .await;
    }

    let storage_read = storage.clone();
    let library = tauri::async_runtime::spawn_blocking(move || {
        storage_read.library_tracks().map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;
    {
        let mut core = lock(&core);
        if vessel_core::vault_sync::current_account_generation() != start_gen {
            return Err("Сессия аккаунта изменилась, импорт отменён".to_string());
        }
        core.app.library = library;
        core.app.config_dirty = true;
        core.invalidate_state();
    }
    Ok(added.max(to_add.len()))
}

#[tauri::command]
pub async fn get_followed_artists(
    core: CoreState<'_>,
) -> Result<Vec<vessel_core::model::FollowedArtist>, String> {
    let storage = {
        let core = lock(&core);
        core.storage.clone()
    };
    tauri::async_runtime::spawn_blocking(move || storage.list_followed_artists())
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn follow_artist(
    core: CoreState<'_>,
    artist: vessel_core::model::FollowedArtist,
) -> Result<(), String> {
    let (start_gen, storage, auth_user_and_secrets) = {
        let core = lock(&core);
        let auth = match &core.account_state {
            vessel_core::user::AccountState::Authenticated { user_id, .. } => {
                Some((user_id.clone(), core.paths.secrets_file.clone()))
            }
            _ => None,
        };
        (
            vessel_core::vault_sync::current_account_generation(),
            core.storage.clone(),
            auth,
        )
    };

    let artist_db = artist.clone();
    let uid_for_db = auth_user_and_secrets.as_ref().map(|(u, _)| u.clone());
    vessel_core::storage::run_persist_job_async(move || -> Result<(), String> {
        let saved = storage
            .follow_artist_and_clear_pending_if_gen(start_gen, &artist_db, uid_for_db.as_deref())
            .map_err(|e| e.to_string())?;
        if !saved {
            return Err("Сессия аккаунта изменилась".to_string());
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())??;

    if let Some((_, secrets_file)) = auth_user_and_secrets {
        let artist_clone = artist.clone();
        tokio::spawn(async move {
            if vessel_core::vault_sync::current_account_generation() != start_gen {
                return;
            }
            let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
            let Some(token) = secrets
                .get_named_async("vessel-user-session")
                .await
                .ok()
                .flatten()
            else {
                return;
            };
            if vessel_core::vault_sync::current_account_generation() != start_gen {
                return;
            }
            if let Ok(client) = super::auth::official_client_with_secrets(secrets).await {
                let client = client.with_account_generation(start_gen);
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
    let (start_gen, storage, auth_user_and_secrets) = {
        let core = lock(&core);
        let auth = match &core.account_state {
            vessel_core::user::AccountState::Authenticated { user_id, .. } => {
                Some((user_id.clone(), core.paths.secrets_file.clone()))
            }
            _ => None,
        };
        (
            vessel_core::vault_sync::current_account_generation(),
            core.storage.clone(),
            auth,
        )
    };

    let requested_provider = match provider.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => Some(
            vessel_core::model::ProviderKind::parse(raw)
                .ok_or_else(|| format!("неизвестный провайдер: {raw}"))?,
        ),
        None => None,
    };
    let storage_db = storage.clone();
    let uid_for_db = auth_user_and_secrets.as_ref().map(|(u, _)| u.clone());
    let (deleted_any, targets_to_sync) =
        vessel_core::storage::run_persist_job_async(move || {
            storage_db
                .unfollow_artist_and_record_pending_if_gen(
                    start_gen,
                    &id,
                    requested_provider,
                    name.as_deref(),
                    uid_for_db.as_deref(),
                )
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "Сессия аккаунта изменилась".to_string())
        })
        .await
        .map_err(|e| e.to_string())??;

    if let Some((uid, secrets_file)) = auth_user_and_secrets {
        tokio::spawn(async move {
            if vessel_core::vault_sync::current_account_generation() != start_gen {
                return;
            }
            let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
            let Some(token) = secrets
                .get_named_async("vessel-user-session")
                .await
                .ok()
                .flatten()
            else {
                return;
            };
            if vessel_core::vault_sync::current_account_generation() != start_gen {
                return;
            }
            if let Ok(client) = super::auth::official_client_with_secrets(secrets).await {
                let client = client.with_account_generation(start_gen);
                for (prov_kind, id_clone) in targets_to_sync {
                    if vessel_core::vault_sync::current_account_generation() != start_gen {
                        break;
                    }
                    let req = vessel_core::protocol::UnfollowArtistRequest {
                        provider: prov_kind,
                        id: id_clone.clone(),
                    };
                    match client.user_unfollow_artist(&token, &req).await {
                        Ok(_) => {
                            let st = storage.clone();
                            let u = uid.clone();
                            let prov_str = prov_kind.as_str().to_string();
                            let _ = vessel_core::storage::run_persist_job_async(move || {
                                if let Err(e) = st.remove_pending_artist_deletion_if_gen(
                                    start_gen, &u, &prov_str, &id_clone,
                                ) {
                                    vessel_core::dlog!(
                                        "[vessel] remove_pending_artist_deletion failed: {e}"
                                    );
                                }
                            })
                            .await;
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
    let (start_gen, secrets_file, storage, user_id) = {
        let core = lock(&core);
        if let vessel_core::user::AccountState::Authenticated { user_id, .. } = &core.account_state
        {
            (
                vessel_core::vault_sync::current_account_generation(),
                core.paths.secrets_file.clone(),
                core.storage.clone(),
                user_id.clone(),
            )
        } else {
            return Err("Пользователь не авторизован".to_string());
        }
    };
    let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
    let token = secrets
        .get_named_async("vessel-user-session")
        .await
        .ok()
        .flatten()
        .ok_or_else(|| "Нет активной сессии пользователя".to_string())?;
    if vessel_core::vault_sync::current_account_generation() != start_gen {
        return Err("Сессия аккаунта изменилась".to_string());
    }

    let client = super::auth::official_client_with_secrets(secrets)
        .await?
        .with_account_generation(start_gen);

    // 1. Сбрасываем накопленные локальные удаления (SQLite в spawn_blocking)
    let st_pend = storage.clone();
    let uid_pend = user_id.clone();
    let pending_deletions = tauri::async_runtime::spawn_blocking(move || {
        st_pend
            .list_pending_artist_deletions(&uid_pend)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;

    for (prov_str, art_id) in pending_deletions {
        let Some(prov_kind) = vessel_core::model::ProviderKind::parse(prov_str.as_str()) else {
            vessel_core::dlog!(
                "[vessel] auth_sync_followed_artists: skipping unknown provider '{prov_str}' for artist '{art_id}'"
            );
            continue;
        };
        let req = vessel_core::protocol::UnfollowArtistRequest {
            provider: prov_kind,
            id: art_id.clone(),
        };
        if client.user_unfollow_artist(&token, &req).await.is_ok() {
            let st_rm = storage.clone();
            let uid_rm = user_id.clone();
            let _ = vessel_core::storage::run_persist_job_async(move || {
                if let Err(e) = st_rm.remove_pending_artist_deletion_if_gen(
                    start_gen, &uid_rm, &prov_str, &art_id,
                ) {
                    vessel_core::dlog!(
                        "[vessel] auth_sync_followed_artists remove_pending failed: {e}"
                    );
                }
            })
            .await;
        }
    }

    // 2. Получаем актуальный локальный список подписок
    if vessel_core::vault_sync::current_account_generation() != start_gen {
        return Err("Сессия аккаунта изменилась".to_string());
    }
    let st_local = storage.clone();
    let local_artists = tauri::async_runtime::spawn_blocking(move || {
        if vessel_core::vault_sync::current_account_generation() != start_gen {
            return Err("Сессия аккаунта изменилась".to_string());
        }
        st_local.list_followed_artists().map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;

    // 3. Отправляем на сервер для двухстороннего слияния
    let sync_req = vessel_core::protocol::SyncArtistsRequest {
        artists: local_artists,
    };
    let sync_resp = client
        .user_sync_artists(&token, &sync_req)
        .await
        .map_err(|e| e.to_string())?;

    // 4. Атомарно применяем в SQLite через единую FIFO-очередь `vessel-persist`
    vessel_core::storage::run_persist_job_async(move || {
        storage
            .apply_synced_followed_artists_if_gen(start_gen, &user_id, &sync_resp.artists)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "Сессия аккаунта изменилась".to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn is_artist_followed(
    core: CoreState<'_>,
    id: String,
    name: Option<String>,
) -> Result<bool, String> {
    let storage = {
        let core = lock(&core);
        core.storage.clone()
    };
    tauri::async_runtime::spawn_blocking(move || {
        storage
            .find_followed_artist(&id, name.as_deref())
            .map(|opt| opt.is_some())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn set_playlist_is_album(
    core: CoreState<'_>,
    id: String,
    is_album: bool,
) -> Result<(), String> {
    let playlist_id = uuid::Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let (start_gen, storage, pl_opt, sync_ctx) = {
        let mut core = lock(&core);
        let pl = if let Some(pl) = core.app.playlists.iter_mut().find(|p| p.id == playlist_id) {
            // Защита C-PRIV-01: запрещаем помечать приватный внешний плейлист как альбом
            // (но разрешаем настоящие внешние `/album/` и локальные альбомы), и сбрасываем `is_public`.
            if is_album {
                if pl
                    .source_url
                    .as_ref()
                    .is_some_and(vessel_core::model::is_private_external_playlist_url)
                {
                    return Err("Нельзя пометить приватный плейлист как альбом".to_string());
                }
                pl.is_public = false;
            }
            pl.is_album = is_album;
            pl.updated_at_ms = now_ms();
            Some(pl.clone())
        } else {
            None
        };
        let (pl, sync_ctx) = if let Some(pl) = pl {
            core.app.mark_playlist_dirty(playlist_id);
            let rev = core.storage.next_playlist_rev(playlist_id);
            let sync_ctx = prepare_playlist_cloud_sync(&core, playlist_id);
            (Some((pl, rev)), sync_ctx)
        } else {
            (None, None)
        };
        (
            vessel_core::vault_sync::current_account_generation(),
            core.storage.clone(),
            pl,
            sync_ctx,
        )
    };
    if let Some((pl_clone, pl_rev)) = pl_opt {
        vessel_core::storage::run_persist_job_async(move || {
            storage.save_playlist_if_gen_rev(start_gen, &pl_clone, pl_rev)
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    }
    spawn_playlist_cloud_sync(sync_ctx);
    Ok(())
}
