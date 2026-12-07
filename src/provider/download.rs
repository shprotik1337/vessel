use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::model::{PlaybackSource, TrackRef};

/// Папка загрузок: {Музыка}/Vessel, с фолбэком во временную папку.
pub fn downloads_dir() -> Result<PathBuf> {
    let base = directories::UserDirs::new()
        .and_then(|dirs| dirs.audio_dir().map(|dir| dir.to_path_buf()))
        .unwrap_or_else(|| std::env::temp_dir().join("vessel-downloads"));
    Ok(base.join("Vessel"))
}

/// Расширение файла из mime-типа потока.
pub fn track_file_extension(source: &PlaybackSource) -> String {
    if crate::audio::is_hls(source) {
        return "m4a".to_string();
    }
    let from_mime = match source.mime_type.as_deref() {
        Some("audio/mpeg") => "mp3",
        Some("audio/flac") => "flac",
        Some("audio/mp4") => "m4a",
        Some("audio/aac") => "aac",
        Some("audio/wav") | Some("audio/x-wav") => "wav",
        Some("audio/ogg") => "ogg",
        _ => "",
    };
    if !from_mime.is_empty() {
        return from_mime.to_string();
    }
    // кэш Deezer отдаёт file:// — расширение уже в пути
    let from_url = source
        .url
        .path_segments()
        .and_then(|mut segments| segments.next_back().map(str::to_string))
        .unwrap_or_default();
    let extension = from_url.rsplit('.').next().unwrap_or("mp3");
    if from_url.contains('.') && extension.len() <= 5 {
        extension.to_string()
    } else {
        "mp3".to_string()
    }
}

/// Имя файла для трека: "Артист - Название.ext" (санитизировано для ФС).
pub fn track_file_name(track: &TrackRef, source: &PlaybackSource) -> String {
    let artist = track
        .artists
        .first()
        .cloned()
        .unwrap_or_else(|| "Unknown".to_string());
    let mut name = format!("{artist} - {}", track.title);
    for ch in ['\\', '/', ':', '*', '?', '"', '<', '>', '|'] {
        name = name.replace(ch, " ");
    }
    let name = name.trim();
    format!("{name}.{}", track_file_extension(source))
}

/// Глобальный HTTP-клиент для скачивания с пулом соединений и keep-alive.
pub fn shared_download_client() -> &'static reqwest::Client {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(15))
            .read_timeout(std::time::Duration::from_secs(20))
            .pool_idle_timeout(std::time::Duration::from_secs(90))
            .tcp_keepalive(std::time::Duration::from_secs(60))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

pub const MAX_IMAGE_BYTES: usize = 15 * 1024 * 1024;

/// Безопасно вычитывает тело HTTP-ответа с жёстким ограничением размера (защита от OOM).
pub async fn read_response_bytes_capped(
    mut resp: reqwest::Response,
    max_bytes: usize,
) -> Option<Vec<u8>> {
    if let Some(len) = resp.content_length() {
        if len as usize > max_bytes {
            return None;
        }
    }
    let mut out = Vec::with_capacity(
        resp.content_length()
            .map(|n| (n as usize).min(max_bytes).min(256 * 1024))
            .unwrap_or(0),
    );
    while let Ok(Some(chunk)) = resp.chunk().await {
        if out.len().saturating_add(chunk.len()) > max_bytes {
            return None;
        }
        out.extend_from_slice(&chunk);
    }
    Some(out)
}

/// HTTP-клиент для проксирования обложек через Vessel Server (ускоренный connect timeout при наличии EU-резерва).
/// Редиректы отключены (`Policy::none()`), чтобы заголовок `Authorization: Bearer` не мог уйти на сторонний хост.
fn shared_image_proxy_client() -> &'static reqwest::Client {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENT.get_or_init(|| {
        let connect_timeout = if crate::config::has_official_server_fallback() {
            std::time::Duration::from_secs(4)
        } else {
            std::time::Duration::from_secs(8)
        };
        reqwest::Client::builder()
            .connect_timeout(connect_timeout)
            .timeout(std::time::Duration::from_secs(8))
            .pool_idle_timeout(std::time::Duration::from_secs(90))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap_or_else(|_| shared_download_client().clone())
    })
}

/// HTTP-клиент для прямого скачивания обложек без авто-редиректов (каждый 3xx-хоп валидируется против SSRF).
pub fn shared_image_direct_client() -> &'static reqwest::Client {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(5))
            .timeout(std::time::Duration::from_secs(8))
            .pool_idle_timeout(std::time::Duration::from_secs(90))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap_or_else(|_| shared_download_client().clone())
    })
}

/// Загружает изображение через `/api/v1/image` официального сервера с автоматическим
/// runtime-failover на резервный PL/EU сервер при сетевом сбое.
pub async fn fetch_image_via_official_proxy(
    target_url: &str,
    server_url: &str,
    server_token: &str,
) -> Option<(String, Vec<u8>)> {
    let primary_base = crate::config::normalize_server_url(server_url);
    if primary_base.is_empty() {
        return None;
    }
    let is_secure_proxy = |b: &str| {
        url::Url::parse(b).is_ok_and(|u| {
            u.scheme() == "https"
                || (u.scheme() == "http"
                    && matches!(
                        u.host_str(),
                        Some("127.0.0.1" | "localhost" | "[::1]" | "::1")
                    ))
        })
    };
    if !is_secure_proxy(primary_base) {
        return None;
    }
    let encoded_target: String =
        url::form_urlencoded::byte_serialize(target_url.as_bytes()).collect();
    let client = shared_image_proxy_client();
    let primary_url = format!("{primary_base}/api/v1/image?url={encoded_target}");

    let resp = match client
        .get(&primary_url)
        .header("Authorization", format!("Bearer {server_token}"))
        .send()
        .await
    {
        Ok(resp) => {
            if !resp.status().is_server_error() {
                crate::config::mark_official_server_healthy(primary_base);
            }
            resp
        }
        Err(err) => {
            if !crate::config::is_official_server_url(primary_base) {
                return None;
            }
            let fallback_base = crate::config::failover_official_server_url(primary_base).await?;
            if fallback_base.eq_ignore_ascii_case(primary_base) || !is_secure_proxy(fallback_base) {
                return None;
            }
            crate::dlog!(
                "[image] proxy failover {} -> {} ({})",
                primary_base,
                fallback_base,
                err
            );
            let fallback_url = format!("{fallback_base}/api/v1/image?url={encoded_target}");
            let resp = client
                .get(&fallback_url)
                .header("Authorization", format!("Bearer {server_token}"))
                .send()
                .await
                .ok()?;
            if !resp.status().is_server_error() {
                crate::config::mark_official_server_healthy(fallback_base);
            }
            resp
        }
    };

    if !resp.status().is_success() {
        return None;
    }
    let content_type = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("image/jpeg")
        .to_string();
    let bytes = read_response_bytes_capped(resp, MAX_IMAGE_BYTES).await?;
    Some((content_type, bytes))
}

/// Скачивает источник воспроизведения в файл: локальный кэш копируется,
/// HTTP-поток (SoundCloud progressive / Yandex mp3) забирается целиком.
pub async fn download_playback_source(source: &PlaybackSource, dest: &Path) -> Result<()> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("не удалось создать {}", parent.display()))?;
    }
    match source.url.scheme() {
        // Кэш Deezer — уже готовый расшифрованный файл на диске
        "file" => {
            let cached = source
                .url
                .to_file_path()
                .map_err(|_| anyhow::anyhow!("повреждённый путь кэша"))?;
            if cached == dest {
                return Ok(());
            }
            std::fs::copy(&cached, dest)
                .with_context(|| format!("не удалось сохранить в {}", dest.display()))?;
            Ok(())
        }
        "http" | "https" => {
            let temporary = {
                let mut name = dest.file_name().unwrap_or_default().to_os_string();
                name.push(".download");
                dest.with_file_name(name)
            };

            if crate::audio::is_hls(source) {
                let url = source.url.clone();
                let headers = source.headers.clone();
                let temporary_clone = temporary.clone();
                tokio::task::spawn_blocking(move || -> Result<()> {
                    use std::io::{Read, Write};
                    let mut hls = crate::audio::HlsSource::open(&url, &headers, 0)?;
                    let mut file = std::fs::File::create(&temporary_clone).with_context(|| {
                        format!("не удалось создать {}", temporary_clone.display())
                    })?;
                    let mut buffer = [0u8; 64 * 1024];
                    let mut total_bytes = 0usize;
                    loop {
                        let read = hls.read(&mut buffer)?;
                        if read == 0 {
                            break;
                        }
                        file.write_all(&buffer[..read])?;
                        total_bytes += read;
                    }
                    file.flush()?;
                    if total_bytes == 0 {
                        anyhow::bail!("HLS-источник отдал пустой файл");
                    }
                    Ok(())
                })
                .await
                .context("сбой фоновой задачи скачивания HLS")??;

                tokio::fs::rename(&temporary, dest)
                    .await
                    .with_context(|| format!("не удалось завершить скачивание HLS"))?;
                return Ok(());
            }

            let client = shared_download_client();

            let write_result: Result<()> = async {
                use tokio::io::AsyncWriteExt;
                let mut file = tokio::fs::File::create(&temporary)
                    .await
                    .with_context(|| format!("не удалось создать {}", temporary.display()))?;

                if source.supports_range {
                    let mut start = 0u64;
                    let mut total_expected: Option<u64> = None;
                    let mut downloaded = 0usize;
                    let mut retries = 0;

                    loop {
                        let mut req = client.get(source.url.clone());
                        for (key, value) in &source.headers {
                            req = req.header(key, value);
                        }
                        // Открытый диапазон bytes={start}- позволяет серверу (и VPS-relay)
                        // отдавать файл на полной скорости потоком без дробления на искусственные чанки
                        req = req.header("Range", format!("bytes={start}-"));

                        let resp = req.send().await.context("сбой сетевого запроса потока")?;
                        let status = resp.status();

                        if status == reqwest::StatusCode::PARTIAL_CONTENT {
                            if total_expected.is_none() {
                                if let Some(cr) = resp
                                    .headers()
                                    .get("content-range")
                                    .and_then(|v| v.to_str().ok())
                                {
                                    if let Some(pos) = cr.rfind('/') {
                                        if let Ok(tot) = cr[pos + 1..].trim().parse::<u64>() {
                                            total_expected = Some(tot);
                                        }
                                    }
                                }
                            }
                            let mut stream = resp;
                            let mut read_in_stream = 0usize;
                            while let Some(chunk) =
                                stream.chunk().await.context("сбой чтения потока")?
                            {
                                if chunk.is_empty() {
                                    break;
                                }
                                file.write_all(&chunk).await.context("сбой записи чанка")?;
                                downloaded += chunk.len();
                                start += chunk.len() as u64;
                                read_in_stream += chunk.len();
                            }

                            if let Some(tot) = total_expected {
                                if start >= tot {
                                    break;
                                }
                            } else if downloaded > 0 {
                                break;
                            }

                            if read_in_stream == 0 {
                                retries += 1;
                                if retries > 3 {
                                    bail!("сервер закрыл соединение без передачи данных");
                                }
                                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                            } else {
                                retries = 0;
                            }
                        } else if status == reqwest::StatusCode::OK {
                            let mut stream = resp;
                            while let Some(chunk) = stream
                                .chunk()
                                .await
                                .context("сбой при загрузке аудиоданных")?
                            {
                                downloaded += chunk.len();
                                file.write_all(&chunk).await.context("ошибка записи")?;
                            }
                            break;
                        } else if status == reqwest::StatusCode::RANGE_NOT_SATISFIABLE {
                            break;
                        } else {
                            bail!("сервер вернул статус {status}");
                        }
                    }
                    file.flush()
                        .await
                        .context("не удалось сбросить буфер записи")?;
                    if downloaded == 0 {
                        bail!("сервер отдал пустой файл");
                    }
                    Ok(())
                } else {
                    let mut request = client.get(source.url.clone());
                    for (key, value) in &source.headers {
                        request = request.header(key, value);
                    }
                    let mut response = request
                        .send()
                        .await
                        .context("сервер не ответил на запрос скачивания")?
                        .error_for_status()
                        .context("сервер отказал в скачивании трека")?;
                    let mut total_bytes = 0usize;
                    while let Some(chunk) = response
                        .chunk()
                        .await
                        .context("сбой при загрузке аудиоданных")?
                    {
                        total_bytes += chunk.len();
                        file.write_all(&chunk)
                            .await
                            .with_context(|| format!("ошибка записи в {}", temporary.display()))?;
                    }
                    file.flush()
                        .await
                        .context("не удалось сбросить буфер записи")?;
                    if total_bytes == 0 {
                        bail!("сервер отдал пустой файл");
                    }
                    Ok(())
                }
            }
            .await;

            if let Err(err) = write_result {
                let _ = tokio::fs::remove_file(&temporary).await;
                return Err(err);
            }

            tokio::fs::rename(&temporary, dest)
                .await
                .with_context(|| format!("не удалось завершить скачивание"))?;
            Ok(())
        }
        other => bail!("схема {other} не поддерживается для скачивания"),
    }
}
