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

/// Расширение файла из mime-типа потока (строгий белый список аудиоформатов).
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
        Some("audio/opus") => "opus",
        Some("audio/webm") => "webm",
        _ => "",
    };
    if !from_mime.is_empty() {
        return from_mime.to_string();
    }
    let from_url = source
        .url
        .path_segments()
        .and_then(|mut segments| segments.next_back().map(str::to_string))
        .unwrap_or_default();
    let extension = from_url
        .rsplit('.')
        .next()
        .unwrap_or("mp3")
        .to_ascii_lowercase();
    if from_url.contains('.')
        && matches!(
            extension.as_str(),
            "mp3" | "flac" | "m4a" | "mp4" | "aac" | "wav" | "ogg" | "opus" | "webm"
        )
    {
        extension
    } else {
        "mp3".to_string()
    }
}

pub fn is_windows_reserved_device_name(stem: &str) -> bool {
    let base = stem
        .split('.')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_uppercase();
    matches!(
        base.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// Имя файла для трека: "Артист - Название.ext" (санитизировано для ФС и Windows reserved names).
pub fn track_file_name(track: &TrackRef, source: &PlaybackSource) -> String {
    let artist = track
        .artists
        .first()
        .cloned()
        .unwrap_or_else(|| "Unknown".to_string());
    let mut name = format!("{artist} - {}", track.title);
    for ch in ['\\', '/', ':', '*', '?', '"', '<', '>', '|', '\0'] {
        name = name.replace(ch, " ");
    }
    name = name.chars().filter(|c| !c.is_control()).collect();
    let mut cleaned = name.trim().trim_matches('.').trim().to_string();
    if cleaned.is_empty() || is_windows_reserved_device_name(&cleaned) {
        cleaned = format!("track_{}", cleaned);
    }
    if cleaned.chars().count() > 160 {
        cleaned = cleaned.chars().take(160).collect();
    }
    format!("{cleaned}.{}", track_file_extension(source))
}

/// Проверяет, что `file://` URL указывает строго на локальный путь без удалённого хоста/UNC-шары
/// (предотвращает SMB/NTLM-утечки при открытии/копировании `file://evil/share/...`).
pub fn validate_safe_local_file_url(url: &url::Url) -> Result<PathBuf> {
    if url.scheme() != "file" {
        bail!("ожидалась схема file://");
    }
    if let Some(host) = url.host_str() {
        if !host.is_empty() && !host.eq_ignore_ascii_case("localhost") {
            bail!("удалённые и сетевые file:// адреса (UNC/SMB) запрещены");
        }
    }
    let path = url
        .to_file_path()
        .map_err(|_| anyhow::anyhow!("повреждённый локальный путь"))?;
    let raw = path.to_string_lossy();
    if raw.starts_with(r"\\") || raw.starts_with("//") || raw.starts_with(r"\/") || raw.starts_with(r"/\") {
        bail!("UNC и сетевые пути запрещены");
    }
    for comp in path.components() {
        if let std::path::Component::Prefix(prefix) = comp {
            if matches!(
                prefix.kind(),
                std::path::Prefix::UNC(..)
                    | std::path::Prefix::VerbatimUNC(..)
                    | std::path::Prefix::DeviceNS(..)
            ) {
                bail!("UNC и device-пути запрещены");
            }
        }
    }
    Ok(path)
}

/// Глобальный HTTP-клиент для скачивания с отключёнными авто-редиректами
/// (редиректы валидируются вручную со снятием секретных заголовков при смене origin,
/// а `PublicOnlyDnsResolver` исключает DNS-rebinding TOCTOU).
pub fn shared_download_client() -> &'static reqwest::Client {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .dns_resolver(std::sync::Arc::new(
                crate::config::PublicOnlyDnsResolver::strict(),
            ))
            .connect_timeout(std::time::Duration::from_secs(15))
            .read_timeout(std::time::Duration::from_secs(20))
            .pool_idle_timeout(std::time::Duration::from_secs(90))
            .tcp_keepalive(std::time::Duration::from_secs(60))
            .build()
            .expect("failed to build shared_download_client")
    })
}

pub const MAX_IMAGE_BYTES: usize = 15 * 1024 * 1024;
pub const MAX_DOWNLOAD_TRACK_BYTES: usize = 300 * 1024 * 1024;

pub fn is_sensitive_header_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower == "authorization"
        || lower == "cookie"
        || lower == "proxy-authorization"
        || lower.starts_with("x-vessel-")
}

async fn send_download_get_safe_redirects(
    client: &reqwest::Client,
    initial_url: &url::Url,
    headers: &std::collections::BTreeMap<String, String>,
    range_header: Option<String>,
) -> Result<reqwest::Response> {
    let mut current = initial_url.clone();
    let initial_origin = (
        current.scheme().to_string(),
        current.host_str().unwrap_or_default().to_ascii_lowercase(),
        current.port_or_known_default(),
    );
    let mut same_origin = true;

    for _ in 0..=5 {
        let allow_debug_local = cfg!(any(test, debug_assertions))
            && current.scheme() == "http"
            && matches!(
                current.host_str(),
                Some("127.0.0.1" | "localhost" | "[::1]" | "::1")
            );
        crate::config::validate_public_url(current.as_str(), false, allow_debug_local)
            .await
            .context("недопустимый URL загрузки трека")?;

        let mut req = client.get(current.clone());
        for (key, value) in headers {
            if !same_origin && is_sensitive_header_name(key) {
                continue;
            }
            req = req.header(key, value);
        }
        if let Some(ref r) = range_header {
            req = req.header("Range", r.clone());
        }
        let resp = req.send().await.context("сбой сетевого запроса потока")?;
        if resp.status().is_redirection() {
            let loc = resp
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .context("пустой Location в редиректе загрузки")?;
            let next = current
                .join(loc)
                .context("некорректный Location в редиректе загрузки")?;
            let next_origin = (
                next.scheme().to_string(),
                next.host_str().unwrap_or_default().to_ascii_lowercase(),
                next.port_or_known_default(),
            );
            if next_origin != initial_origin {
                same_origin = false;
            }
            current = next;
            continue;
        }
        return Ok(resp);
    }
    bail!("превышено допустимое число редиректов при загрузке трека")
}

/// Безопасно вычитывает тело HTTP-ответа с жёстким ограничением размера (защита от OOM).
/// При любом сетевом обрыве или превышении лимита возвращает `None` (никогда не усекает молча).
pub async fn read_response_bytes_capped(
    mut resp: reqwest::Response,
    max_bytes: usize,
) -> Option<Vec<u8>> {
    if let Some(len) = resp.content_length() {
        if len > max_bytes as u64 {
            return None;
        }
    }
    let mut out = Vec::with_capacity(
        resp.content_length()
            .map(|n| usize::try_from(n).unwrap_or(max_bytes).min(max_bytes).min(256 * 1024))
            .unwrap_or(0),
    );
    loop {
        match resp.chunk().await {
            Ok(Some(chunk)) => {
                if out.len().saturating_add(chunk.len()) > max_bytes {
                    return None;
                }
                out.extend_from_slice(&chunk);
            }
            Ok(None) => break,
            Err(_) => return None,
        }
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
            .dns_resolver(std::sync::Arc::new(
                crate::config::PublicOnlyDnsResolver::new(cfg!(any(test, debug_assertions))),
            ))
            .build()
            .unwrap_or_else(|_| shared_download_client().clone())
    })
}

/// HTTP-клиент для прямого скачивания обложек без авто-редиректов и с zero-TOCTOU DNS-проверкой.
pub fn shared_image_direct_client() -> &'static reqwest::Client {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(5))
            .timeout(std::time::Duration::from_secs(8))
            .pool_idle_timeout(std::time::Duration::from_secs(90))
            .redirect(reqwest::redirect::Policy::none())
            .dns_resolver(std::sync::Arc::new(
                crate::config::PublicOnlyDnsResolver::strict(),
            ))
            .build()
            .unwrap_or_else(|_| shared_download_client().clone())
    })
}

/// Результат запроса картинки через серверный `/api/v1/image`:
/// различает явный запрет хоста (`Forbidden`: 400/403 — прямой фолбэк ЗАПРЕЩЁН!)
/// и временную недоступность прокси (`Unavailable`).
pub enum ProxyImageFetch {
    Ok(String, Vec<u8>),
    Forbidden,
    Unavailable,
}

/// Загружает изображение через `/api/v1/image` официального сервера с автоматическим
/// runtime-failover на резервный PL/EU сервер при сетевом сбое.
pub async fn fetch_image_via_official_proxy(
    target_url: &str,
    server_url: &str,
    server_token: &str,
) -> Option<(String, Vec<u8>)> {
    match fetch_image_via_official_proxy_status(target_url, server_url, server_token).await {
        ProxyImageFetch::Ok(mime, bytes) => Some((mime, bytes)),
        ProxyImageFetch::Forbidden | ProxyImageFetch::Unavailable => None,
    }
}

pub async fn fetch_image_via_official_proxy_status(
    target_url: &str,
    server_url: &str,
    server_token: &str,
) -> ProxyImageFetch {
    let primary_base = crate::config::normalize_server_url(server_url);
    if primary_base.is_empty() {
        return ProxyImageFetch::Unavailable;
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
        return ProxyImageFetch::Unavailable;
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
                return ProxyImageFetch::Unavailable;
            }
            let Some(fallback_base) = crate::config::failover_official_server_url(primary_base).await
            else {
                return ProxyImageFetch::Unavailable;
            };
            if fallback_base.eq_ignore_ascii_case(primary_base) || !is_secure_proxy(fallback_base) {
                return ProxyImageFetch::Unavailable;
            }
            crate::dlog!(
                "[image] proxy failover {} -> {} ({})",
                primary_base,
                fallback_base,
                err
            );
            let fallback_url = format!("{fallback_base}/api/v1/image?url={encoded_target}");
            let Ok(resp) = client
                .get(&fallback_url)
                .header("Authorization", format!("Bearer {server_token}"))
                .send()
                .await
            else {
                return ProxyImageFetch::Unavailable;
            };
            if !resp.status().is_server_error() {
                crate::config::mark_official_server_healthy(fallback_base);
            }
            resp
        }
    };

    let status = resp.status().as_u16();
    if status == 400 || status == 403 {
        return ProxyImageFetch::Forbidden;
    }
    if !resp.status().is_success() {
        return ProxyImageFetch::Unavailable;
    }
    let content_type = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("image/jpeg")
        .to_string();
    let Some(bytes) = read_response_bytes_capped(resp, MAX_IMAGE_BYTES).await else {
        return ProxyImageFetch::Unavailable;
    };
    ProxyImageFetch::Ok(content_type, bytes)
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
            let cached = validate_safe_local_file_url(&source.url)?;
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
                name.push(format!(".download-{}", uuid::Uuid::new_v4().simple()));
                dest.with_file_name(name)
            };

            if crate::audio::is_hls(source) {
                let url = source.url.clone();
                let headers = source.headers.clone();
                let temporary_clone = temporary.clone();
                let hls_res = tokio::task::spawn_blocking(move || -> Result<()> {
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
                        total_bytes = total_bytes.saturating_add(read);
                        if total_bytes > MAX_DOWNLOAD_TRACK_BYTES {
                            anyhow::bail!("превышен максимальный размер HLS-аудиофайла");
                        }
                        file.write_all(&buffer[..read])?;
                    }
                    file.flush()?;
                    if total_bytes == 0 {
                        anyhow::bail!("HLS-источник отдал пустой файл");
                    }
                    Ok(())
                })
                .await
                .context("сбой фоновой задачи скачивания HLS")?;

                if let Err(err) = hls_res {
                    let _ = tokio::fs::remove_file(&temporary).await;
                    return Err(err);
                }

                tokio::fs::rename(&temporary, dest)
                    .await
                    .with_context(|| "не удалось завершить скачивание HLS")?;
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
                    let mut total_expected: Option<u64> = source.content_length;
                    let mut downloaded = 0usize;
                    let mut retries = 0;

                    loop {
                        let resp = send_download_get_safe_redirects(
                            client,
                            &source.url,
                            &source.headers,
                            Some(format!("bytes={start}-")),
                        )
                        .await?;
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
                                            if tot as usize > MAX_DOWNLOAD_TRACK_BYTES {
                                                bail!("размер трека превышает допустимый лимит");
                                            }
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
                                downloaded = downloaded.saturating_add(chunk.len());
                                if downloaded > MAX_DOWNLOAD_TRACK_BYTES {
                                    bail!("размер трека превысил допустимый лимит (300 МиБ)");
                                }
                                file.write_all(&chunk).await.context("сбой записи чанка")?;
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
                            let expected_ok_len = resp
                                .content_length()
                                .or(total_expected);
                            let mut stream = resp;
                            while let Some(chunk) = stream
                                .chunk()
                                .await
                                .context("сбой при загрузке аудиоданных")?
                            {
                                downloaded = downloaded.saturating_add(chunk.len());
                                if downloaded > MAX_DOWNLOAD_TRACK_BYTES {
                                    bail!("размер трека превысил допустимый лимит (300 МиБ)");
                                }
                                file.write_all(&chunk).await.context("ошибка записи")?;
                            }
                            if let Some(exp) = expected_ok_len
                                && (downloaded as u64) < exp
                            {
                                bail!(
                                    "поток оборвался до завершения файла ({downloaded}/{exp} байт)"
                                );
                            }
                            break;
                        } else if status == reqwest::StatusCode::RANGE_NOT_SATISFIABLE {
                            if total_expected.is_some_and(|tot| start >= tot) {
                                break;
                            }
                            bail!(
                                "сервер вернул HTTP 416 до завершения загрузки (получено {start}, ожидалось {:?})",
                                total_expected
                            );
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
                    let mut response = send_download_get_safe_redirects(
                        client,
                        &source.url,
                        &source.headers,
                        None,
                    )
                    .await?
                    .error_for_status()
                    .context("сервер отказал в скачивании трека")?;
                    let mut total_bytes = 0usize;
                    while let Some(chunk) = response
                        .chunk()
                        .await
                        .context("сбой при загрузке аудиоданных")?
                    {
                        total_bytes = total_bytes.saturating_add(chunk.len());
                        if total_bytes > MAX_DOWNLOAD_TRACK_BYTES {
                            bail!("размер трека превысил допустимый лимит (300 МиБ)");
                        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn h9_read_response_bytes_capped_returns_none_on_truncated_stream_or_oversize() {
        // 1. Mid-stream abrupt disconnect (Content-Length: 100, sends only 5 bytes) -> MUST return None!
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut req = [0u8; 512];
                let _ = sock.read(&mut req).await;
                let _ = sock
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\nConnection: close\r\n\r\nhello")
                    .await;
                let _ = sock.shutdown().await;
            }
        });

        let client = reqwest::Client::new();
        let resp = client.get(format!("http://{addr}/trunc")).send().await.unwrap();
        let res = read_response_bytes_capped(resp, 1024).await;
        assert!(
            res.is_none(),
            "abruptly truncated stream must return None, never partial bytes"
        );
        server.await.unwrap();

        // 2. Normal response within cap succeeds, response above cap returns None
        let listener2 = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr2 = listener2.local_addr().unwrap();
        let server2 = tokio::spawn(async move {
            for _ in 0..2 {
                if let Ok((mut sock, _)) = listener2.accept().await {
                    let mut req = [0u8; 512];
                    let _ = sock.read(&mut req).await;
                    let _ = sock
                        .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\nConnection: close\r\n\r\n0123456789")
                        .await;
                    let _ = sock.shutdown().await;
                }
            }
        });

        let ok_resp = client.get(format!("http://{addr2}/ok")).send().await.unwrap();
        assert_eq!(
            read_response_bytes_capped(ok_resp, 10).await.as_deref(),
            Some(b"0123456789".as_slice())
        );
        let big_resp = client.get(format!("http://{addr2}/big")).send().await.unwrap();
        assert!(read_response_bytes_capped(big_resp, 5).await.is_none());
        server2.await.unwrap();
    }

    #[test]
    fn h9_validate_safe_local_file_url_rejects_remote_unc() {
        let remote_unc = url::Url::parse("file://evil.example/share/track.mp3").unwrap();
        assert!(validate_safe_local_file_url(&remote_unc).is_err());
    }
}
