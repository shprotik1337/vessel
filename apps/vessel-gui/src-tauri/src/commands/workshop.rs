use std::sync::Arc;

use base64::Engine as _;
use vessel_core::protocol::{
    WorkshopInstallResponse, WorkshopItem, WorkshopListResponse, WorkshopPublishRequest,
};

use super::common::{detect_safe_raster_mime, is_safe_local_path, lock, CoreState};
use crate::community::client_with_secrets_from_core;

fn validate_media_id(media_id: &str) -> Result<(&str, &str), String> {
    let (hash, ext) = media_id
        .split_once('.')
        .ok_or_else(|| "Некорректный идентификатор медиа".to_string())?;
    if hash.len() != 64
        || !hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        || !matches!(ext, "webp" | "jpg" | "png")
    {
        return Err("Некорректный идентификатор медиа".to_string());
    }
    Ok((hash, ext))
}

#[tauri::command]
pub async fn workshop_list(
    core: CoreState<'_>,
    kind: Option<String>,
    sort: Option<String>,
    q: Option<String>,
    installed: Option<bool>,
    limit: Option<usize>,
    offset: Option<usize>,
) -> Result<WorkshopListResponse, String> {
    let core_arc = Arc::clone(&*core);
    let (client, _) = client_with_secrets_from_core(&core_arc).await?;
    client
        .workshop_list(
            kind.as_deref(),
            sort.as_deref(),
            q.as_deref(),
            installed.unwrap_or(false),
            limit,
            offset,
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn workshop_publish(
    core: CoreState<'_>,
    req: WorkshopPublishRequest,
) -> Result<WorkshopItem, String> {
    let core_arc = Arc::clone(&*core);
    let (client, _) = client_with_secrets_from_core(&core_arc).await?;
    client
        .workshop_publish(&req)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn workshop_install(
    core: CoreState<'_>,
    item_id: String,
) -> Result<WorkshopInstallResponse, String> {
    let core_arc = Arc::clone(&*core);
    let (client, _) = client_with_secrets_from_core(&core_arc).await?;
    client
        .workshop_install(&item_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn workshop_uninstall(
    core: CoreState<'_>,
    item_id: String,
) -> Result<WorkshopInstallResponse, String> {
    let core_arc = Arc::clone(&*core);
    let (client, _) = client_with_secrets_from_core(&core_arc).await?;
    client
        .workshop_uninstall(&item_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn workshop_delete(
    core: CoreState<'_>,
    item_id: String,
) -> Result<(), String> {
    let core_arc = Arc::clone(&*core);
    let (client, _) = client_with_secrets_from_core(&core_arc).await?;
    client
        .workshop_delete(&item_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn workshop_report(
    core: CoreState<'_>,
    item_id: String,
    reason: String,
) -> Result<(), String> {
    let core_arc = Arc::clone(&*core);
    let (client, _) = client_with_secrets_from_core(&core_arc).await?;
    client
        .workshop_report(&item_id, &reason)
        .await
        .map_err(|e| e.to_string())
}

/// Скачивает обои Мастерской с официального сервера и сохраняет локально в `<data_dir>/wallpapers/`,
/// возвращая безопасный URL `http://vessel-img.localhost/?file=...` для офлайн-работы.
#[tauri::command]
pub async fn workshop_download_wallpaper(
    core: CoreState<'_>,
    media_id: String,
) -> Result<String, String> {
    let (hash, ext) = validate_media_id(&media_id)?;
    let wallpapers_dir = {
        let core_g = lock(&core);
        core_g.paths.data_dir.join("wallpapers")
    };
    tokio::fs::create_dir_all(&wallpapers_dir)
        .await
        .map_err(|e| format!("Не удалось создать папку обоев: {e}"))?;

    let file_name = format!("workshop_{hash}.{ext}");
    let target_path = wallpapers_dir.join(&file_name);
    if !target_path.exists() {
        let core_arc = Arc::clone(&*core);
        let (client, _) = client_with_secrets_from_core(&core_arc).await?;
        let bytes = client
            .workshop_download_media(&media_id)
            .await
            .map_err(|e| format!("Не удалось загрузить обои из Мастерской: {e}"))?;
        if detect_safe_raster_mime(&bytes).is_none() {
            return Err("Полученный файл не является корректным изображением".to_string());
        }
        let tmp_path = wallpapers_dir.join(format!(".part-{}", uuid::Uuid::new_v4()));
        tokio::fs::write(&tmp_path, &bytes)
            .await
            .map_err(|e| format!("Не удалось сохранить обои: {e}"))?;
        if let Err(err) = tokio::fs::rename(&tmp_path, &target_path).await {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            if !target_path.exists() {
                return Err(format!("Не удалось сохранить обои: {err}"));
            }
        }
    }

    let path_str = target_path.to_string_lossy().to_string();
    let encoded_path = url::form_urlencoded::byte_serialize(path_str.as_bytes()).collect::<String>();
    Ok(format!("http://vessel-img.localhost/?file={encoded_path}"))
}

#[tauri::command]
pub async fn workshop_remove_local_wallpaper(
    core: CoreState<'_>,
    media_id: String,
) -> Result<(), String> {
    let (hash, ext) = validate_media_id(&media_id)?;
    let (wallpapers_dir, referenced_names) = {
        let core_g = lock(&core);
        let dir = core_g.paths.data_dir.join("wallpapers");
        let refs = super::system::collect_referenced_wallpaper_names(
            core_g.config.customization.as_ref(),
            core_g.config.user_presets.as_ref(),
        );
        (dir, refs)
    };
    let file_name = format!("workshop_{hash}.{ext}");
    if referenced_names.contains(&file_name.to_ascii_lowercase()) {
        return Ok(());
    }
    let target_path = wallpapers_dir.join(&file_name);
    if let Ok(meta) = tokio::fs::symlink_metadata(&target_path).await {
        if !meta.file_type().is_symlink() && meta.is_file() {
            let _ = tokio::fs::remove_file(&target_path).await;
        }
    }
    Ok(())
}

/// Читает уже сохранённый локальный фон приложения из `<data_dir>/wallpapers/` как data URL
/// для публикации текущего оформления в Мастерскую.
#[tauri::command]
pub async fn workshop_read_wallpaper_data_url(
    core: CoreState<'_>,
    wallpaper_url: String,
) -> Result<Option<String>, String> {
    let trimmed = wallpaper_url.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.starts_with("data:image/") {
        let Some((header, b64_payload)) = trimmed.split_once(',') else {
            return Ok(None);
        };
        if !header.to_ascii_lowercase().contains(";base64")
            || b64_payload.len() > 20 * 1024 * 1024
        {
            return Ok(None);
        }
        let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64_payload.trim()) else {
            return Ok(None);
        };
        if bytes.len() > 15 * 1024 * 1024 {
            return Ok(None);
        }
        let Some(mime) = detect_safe_raster_mime(&bytes) else {
            return Ok(None);
        };
        let normalized_b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
        return Ok(Some(format!("data:{mime};base64,{normalized_b64}")));
    }
    let parsed = url::Url::parse(trimmed).ok();
    let local_path = parsed
        .as_ref()
        .filter(|u| {
            u.scheme() == "http"
                && u.host_str() == Some("vessel-img.localhost")
        })
        .and_then(|u| {
            u.query_pairs()
                .find(|(k, _)| k == "file")
                .map(|(_, v)| v.into_owned())
        });
    let Some(raw_path_str) = local_path else {
        return Ok(None);
    };
    let raw_path = std::path::Path::new(&raw_path_str);
    if !is_safe_local_path(raw_path) || !raw_path.is_absolute() {
        return Ok(None);
    }
    let wallpapers_dir = {
        let core_g = lock(&core);
        core_g.paths.data_dir.join("wallpapers")
    };
    let Ok(allowed_root) = tokio::fs::canonicalize(&wallpapers_dir).await else {
        return Ok(None);
    };
    let Ok(canon_path) = tokio::fs::canonicalize(raw_path).await else {
        return Ok(None);
    };
    let Ok(meta) = tokio::fs::symlink_metadata(&canon_path).await else {
        return Ok(None);
    };
    if !canon_path.starts_with(&allowed_root)
        || meta.file_type().is_symlink()
        || !meta.is_file()
        || meta.len() > 15 * 1024 * 1024
    {
        return Ok(None);
    }
    let bytes = tokio::fs::read(&canon_path)
        .await
        .map_err(|e| format!("Не удалось прочитать текущий фон: {e}"))?;
    let Some(mime) = detect_safe_raster_mime(&bytes) else {
        return Ok(None);
    };
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Ok(Some(format!("data:{mime};base64,{b64}")))
}

pub use vessel_core::ipc::SavedCustomFileInfo;

/// Безопасно скачивает растровое изображение/GIF по публичной HTTPS-ссылке (SSRF-защита,
/// ручные редиректы, magic-байты растра, лимит 15 МиБ) и сохраняет локально в `<data_dir>/wallpapers/`.
#[tauri::command]
pub async fn save_custom_wallpaper_from_url(
    core: CoreState<'_>,
    url: String,
) -> Result<SavedCustomFileInfo, String> {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 {
        return Err("Укажите корректную HTTPS-ссылку на изображение".to_string());
    }
    let mut current_url = vessel_core::config::validate_public_url(trimmed, true, false)
        .await
        .map_err(|_| "Разрешены только публичные HTTPS-ссылки".to_string())?;
    let client = vessel_core::media::download::shared_image_direct_client();

    let mut final_resp = None;
    for _ in 0..=3 {
        let resp = client
            .get(current_url.clone())
            .header(
                "User-Agent",
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:140.0) Gecko/20100101 Firefox/140.0",
            )
            .timeout(std::time::Duration::from_secs(12))
            .send()
            .await
            .map_err(|e| format!("Не удалось загрузить файл по ссылке: {e}"))?;
        if resp.status().is_redirection() {
            let loc = resp
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| "Пустой редирект".to_string())?;
            let next = current_url
                .join(loc)
                .map_err(|_| "Некорректный адрес редиректа".to_string())?;
            current_url = vessel_core::config::validate_public_url(next.as_str(), true, false)
                .await
                .map_err(|_| "Редирект ведёт на запрещённый адрес".to_string())?;
            continue;
        }
        if !resp.status().is_success() {
            return Err(format!("Сервер вернул ошибку {}", resp.status()));
        }
        final_resp = Some(resp);
        break;
    }

    let resp = final_resp.ok_or_else(|| "Слишком много редиректов".to_string())?;
    let bytes = vessel_core::media::download::read_response_bytes_capped(resp, 15 * 1024 * 1024)
        .await
        .ok_or_else(|| "Файл слишком большой (максимум 15 МБ) или поток оборвался".to_string())?;
    let mime = detect_safe_raster_mime(&bytes)
        .ok_or_else(|| "Ссылка не ведёт на корректное изображение (PNG/JPEG/WebP/GIF)".to_string())?;
    let (ext, kind) = match mime {
        "image/gif" => ("gif", "gif"),
        "image/webp" => ("webp", "image"),
        "image/jpeg" => ("jpg", "image"),
        "image/png" => ("png", "image"),
        "image/bmp" => ("bmp", "image"),
        "image/avif" => ("avif", "image"),
        "image/x-icon" => ("ico", "image"),
        _ => ("png", "image"),
    };

    let (wallpapers_dir, referenced_names) = {
        let core_g = lock(&core);
        let dir = core_g.paths.data_dir.join("wallpapers");
        let refs = super::system::collect_referenced_wallpaper_names(
            core_g.config.customization.as_ref(),
            core_g.config.user_presets.as_ref(),
        );
        (dir, refs)
    };
    tokio::fs::create_dir_all(&wallpapers_dir)
        .await
        .map_err(|e| format!("Не удалось создать папку обоев: {e}"))?;

    let unique = uuid::Uuid::new_v4().simple().to_string();
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let file_stem = format!("custom_{ts}_{}.{ext}", &unique[..8]);
    let target_path = wallpapers_dir.join(&file_stem);
    let tmp_path = wallpapers_dir.join(format!(".part-{}", uuid::Uuid::new_v4()));

    tokio::fs::write(&tmp_path, &bytes)
        .await
        .map_err(|e| format!("Не удалось сохранить файл: {e}"))?;
    if let Err(e) = tokio::fs::rename(&tmp_path, &target_path).await {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(format!("Не удалось сохранить файл: {e}"));
    }

    let dir_for_gc = wallpapers_dir.clone();
    let keep_stem = file_stem.clone();
    tauri::async_runtime::spawn_blocking(move || {
        super::system::prune_unused_wallpapers(&dir_for_gc, &keep_stem, &referenced_names);
    });

    let raw_name = current_url
        .path_segments()
        .and_then(|s| s.last())
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 64)
        .map(|s| s.to_string())
        .unwrap_or_else(|| file_stem.clone());

    let path_str = target_path.to_string_lossy().to_string();
    let encoded_path = url::form_urlencoded::byte_serialize(path_str.as_bytes()).collect::<String>();
    Ok(SavedCustomFileInfo {
        url: format!("http://vessel-img.localhost/?file={encoded_path}"),
        name: raw_name,
        kind: kind.to_string(),
    })
}
