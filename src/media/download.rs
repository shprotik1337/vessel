use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::model::{PlaybackSource, TrackRef};

/// Папка загрузок: {Музыка}/Vessel, с фолбэком во временную папку.
#[cfg(feature = "desktop-client")]
pub fn downloads_dir() -> Result<PathBuf> {
    let base = directories::UserDirs::new()
        .and_then(|dirs| dirs.audio_dir().map(|dir| dir.to_path_buf()))
        .unwrap_or_else(|| std::env::temp_dir().join("vessel-downloads"));
    Ok(base.join("Vessel"))
}

/// Расширение файла из mime-типа потока (строгий белый список аудиоформатов).
pub fn track_file_extension(source: &PlaybackSource) -> String {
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
    if crate::audio::is_hls(source) {
        let lower_path = source.url.path().to_ascii_lowercase();
        if lower_path.contains("mp3") {
            return "mp3".to_string();
        }
        if lower_path.contains("aac") {
            return "aac".to_string();
        }
        return "m4a".to_string();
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

pub use crate::fs_util::{is_windows_reserved_device_name, validate_safe_local_file_url};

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

pub use crate::http_util::{is_sensitive_header_name, read_response_bytes_capped};

async fn send_download_get_safe_redirects(
    client: &reqwest::Client,
    initial_url: &url::Url,
    headers: &std::collections::BTreeMap<String, String>,
    range_header: Option<String>,
) -> Result<reqwest::Response> {
    let mut current = initial_url.clone();
    let require_https = current.scheme() == "https";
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
        crate::config::validate_public_url(current.as_str(), require_https, allow_debug_local)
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
                || (cfg!(any(test, debug_assertions))
                    && u.scheme() == "http"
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
    let token_trimmed = server_token.trim();
    let build_proxy_req = |url: &str| {
        let req = client.get(url);
        if token_trimmed.is_empty() {
            req
        } else {
            req.header("Authorization", format!("Bearer {token_trimmed}"))
        }
    };
    let primary_url = format!("{primary_base}/api/v1/image?url={encoded_target}");

    let resp = match build_proxy_req(&primary_url).send().await {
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
            let Ok(resp) = build_proxy_req(&fallback_url).send().await else {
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
        tokio::fs::create_dir_all(parent)
            .await
            .with_context(|| format!("не удалось создать {}", parent.display()))?;
    }
    match source.url.scheme() {
        // Кэш Deezer — уже готовый расшифрованный файл на диске (строго внутри track_cache_dir, без symlink)
        "file" => {
            let cached = validate_safe_local_file_url(&source.url)?;
            if cached == dest {
                return Ok(());
            }
            let dest_owned = dest.to_path_buf();
            tokio::task::spawn_blocking(move || -> Result<()> {
                let meta = std::fs::symlink_metadata(&cached)
                    .with_context(|| format!("не удалось проверить {}", cached.display()))?;
                if meta.file_type().is_symlink() || !meta.file_type().is_file() {
                    bail!("локальный источник не является обычным файлом");
                }
                let canon_src = std::fs::canonicalize(&cached)
                    .with_context(|| format!("не удалось разрешить путь {}", cached.display()))?;
                let canon_cache = std::fs::canonicalize(crate::media::cache::track_cache_dir())
                    .context("каталог локального кэша недоступен")?;
                if !canon_src.starts_with(&canon_cache) {
                    bail!("локальный file:// источник вне разрешённого каталога кэша");
                }
                std::fs::copy(&canon_src, &dest_owned)
                    .with_context(|| format!("не удалось сохранить в {}", dest_owned.display()))?;
                Ok(())
            })
            .await
            .context("ошибка фоновой задачи копирования файла")??;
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
                let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                struct HlsCancelGuard {
                    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
                }
                impl Drop for HlsCancelGuard {
                    fn drop(&mut self) {
                        self.cancel.store(true, std::sync::atomic::Ordering::Release);
                    }
                }
                let _cancel_guard = HlsCancelGuard {
                    cancel: cancel.clone(),
                };
                let hls_res = tokio::task::spawn_blocking(move || -> Result<()> {
                    use std::io::{Read, Write};
                    struct BlockingTempGuard(Option<PathBuf>);
                    impl Drop for BlockingTempGuard {
                        fn drop(&mut self) {
                            if let Some(p) = self.0.take() {
                                let _ = std::fs::remove_file(p);
                            }
                        }
                    }
                    let mut temp_guard = BlockingTempGuard(Some(temporary_clone.clone()));
                    let mut hls = crate::audio::HlsSource::open_with_options(
                        &url,
                        &headers,
                        0,
                        None,
                        cancel.clone(),
                    )?;
                    let mut file = std::fs::File::create(&temporary_clone).with_context(|| {
                        format!("не удалось создать {}", temporary_clone.display())
                    })?;
                    let mut buffer = [0u8; 64 * 1024];
                    let mut total_bytes = 0usize;
                    loop {
                        if cancel.load(std::sync::atomic::Ordering::Acquire) {
                            anyhow::bail!("скачивание HLS отменено");
                        }
                        let read = hls.read(&mut buffer)?;
                        if read == 0 {
                            if cancel.load(std::sync::atomic::Ordering::Acquire) {
                                anyhow::bail!("скачивание HLS отменено");
                            }
                            break;
                        }
                        total_bytes = total_bytes.saturating_add(read);
                        if total_bytes > MAX_DOWNLOAD_TRACK_BYTES {
                            anyhow::bail!("превышен максимальный размер HLS-аудиофайла");
                        }
                        file.write_all(&buffer[..read])?;
                    }
                    file.flush()?;
                    drop(file);
                    if total_bytes == 0 {
                        anyhow::bail!("HLS-источник отдал пустой файл");
                    }
                    temp_guard.0 = None;
                    Ok(())
                })
                .await
                .context("сбой фоновой задачи скачивания HLS")?;

                if let Err(err) = hls_res {
                    let _ = tokio::fs::remove_file(&temporary).await;
                    return Err(err);
                }

                let tmp_move = temporary.clone();
                let dst_move = dest.to_path_buf();
                let rename_res = tokio::task::spawn_blocking(move || {
                    crate::fs_util::replace_file_atomic(&tmp_move, &dst_move)
                })
                .await
                .context("сбой задачи завершения скачивания HLS")?;
                if let Err(err) = rename_res {
                    let _ = tokio::fs::remove_file(&temporary).await;
                    return Err(err).context("не удалось завершить скачивание HLS");
                }
                return Ok(());
            }

            let client = shared_download_client();

            struct HttpTempGuard(Option<PathBuf>);
            impl Drop for HttpTempGuard {
                fn drop(&mut self) {
                    if let Some(p) = self.0.take() {
                        if std::fs::remove_file(&p).is_err() && p.exists() {
                            // На Windows `tokio::fs::File` может освобождать дескриптор асинхронно
                            // после `abort()`; делаем короткие повторы в фоновом потоке.
                            let _ = std::thread::Builder::new()
                                .name("vessel-tmp-cleanup".into())
                                .spawn(move || {
                                    for _ in 0..5 {
                                        std::thread::sleep(std::time::Duration::from_millis(60));
                                        if std::fs::remove_file(&p).is_ok() || !p.exists() {
                                            break;
                                        }
                                    }
                                });
                        }
                    }
                }
            }
            let mut http_temp_guard = HttpTempGuard(Some(temporary.clone()));

            let write_result: Result<()> = async {
                use tokio::io::{AsyncSeekExt, AsyncWriteExt};
                let mut file = tokio::fs::File::create(&temporary)
                    .await
                    .with_context(|| format!("не удалось создать {}", temporary.display()))?;

                if source.supports_range {
                    const MAX_RANGE_REQUESTS: usize = 512;
                    const MAX_DOWNLOAD_DURATION: std::time::Duration =
                        std::time::Duration::from_secs(300);
                    let download_started = std::time::Instant::now();
                    let mut start = 0u64;
                    let mut total_expected: Option<u64> = source.content_length;
                    let mut downloaded = 0usize;
                    let mut retries = 0;
                    let mut range_requests = 0usize;

                    loop {
                        range_requests += 1;
                        if range_requests > MAX_RANGE_REQUESTS {
                            bail!("превышен лимит числа Range-запросов при скачивании трека");
                        }
                        if download_started.elapsed() > MAX_DOWNLOAD_DURATION {
                            bail!("превышен общий таймаут скачивания трека");
                        }
                        let resp = send_download_get_safe_redirects(
                            client,
                            &source.url,
                            &source.headers,
                            Some(format!("bytes={start}-")),
                        )
                        .await?;
                        let status = resp.status();

                        if status == reqwest::StatusCode::PARTIAL_CONTENT {
                            let cr_header = resp
                                .headers()
                                .get("content-range")
                                .and_then(|v| v.to_str().ok())
                                .map(str::to_string);
                            if let Some(cr) = cr_header.as_deref() {
                                if let Some((cr_start, cr_end, cr_total)) =
                                    parse_download_content_range(cr)
                                {
                                    if cr_start != start {
                                        bail!(
                                            "сервер вернул несовпадающий Content-Range ({cr_start}-{cr_end}, ожидалось начало {start})"
                                        );
                                    }
                                    if let Some(tot) = cr_total {
                                        if tot > MAX_DOWNLOAD_TRACK_BYTES as u64 {
                                            bail!("размер трека превышает допустимый лимит");
                                        }
                                        total_expected = Some(tot);
                                    }
                                } else {
                                    bail!("некорректный заголовок Content-Range: {cr}");
                                }
                            } else if start > 0 {
                                bail!("ответ 206 Partial Content без заголовка Content-Range");
                            }

                            let mut stream = resp;
                            let mut read_in_stream = 0usize;
                            let mut chunk_read_err: Option<reqwest::Error> = None;
                            let mut saw_empty_chunk = false;
                            loop {
                                match stream.chunk().await {
                                    Ok(Some(chunk)) => {
                                        if chunk.is_empty() {
                                            saw_empty_chunk = true;
                                            break;
                                        }
                                        downloaded = downloaded.saturating_add(chunk.len());
                                        if downloaded > MAX_DOWNLOAD_TRACK_BYTES {
                                            bail!(
                                                "размер трека превысил допустимый лимит (300 МиБ)"
                                            );
                                        }
                                        file.write_all(&chunk)
                                            .await
                                            .context("сбой записи чанка")?;
                                        start += chunk.len() as u64;
                                        read_in_stream += chunk.len();
                                    }
                                    Ok(None) => break,
                                    Err(err) => {
                                        chunk_read_err = Some(err);
                                        break;
                                    }
                                }
                            }

                            if let Some(tot) = total_expected {
                                if start >= tot {
                                    break;
                                }
                            } else if chunk_read_err.is_none()
                                && !saw_empty_chunk
                                && downloaded > 0
                                && read_in_stream > 0
                            {
                                break;
                            }

                            if let Some(err) = chunk_read_err {
                                retries += 1;
                                if retries > 3 {
                                    return Err(err).context("сбой чтения потока после повторов");
                                }
                                tokio::time::sleep(std::time::Duration::from_millis(
                                    500 * (retries as u64),
                                ))
                                .await;
                            } else if read_in_stream == 0 {
                                retries += 1;
                                if retries > 3 {
                                    bail!("сервер закрыл соединение без передачи данных");
                                }
                                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                            } else {
                                retries = 0;
                            }
                        } else if status == reqwest::StatusCode::OK {
                            if start > 0 || downloaded > 0 {
                                // Сервер вернул полный файл (200 OK) после частичного 206:
                                // обнуляем временный файл, чтобы не склеить [0..start][0..total].
                                file.set_len(0)
                                    .await
                                    .context("не удалось очистить временный файл перед 200 OK")?;
                                file.seek(std::io::SeekFrom::Start(0))
                                    .await
                                    .context("не удалось сбросить позицию временного файла")?;
                                downloaded = 0;
                            }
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
                    const MAX_DOWNLOAD_DURATION: std::time::Duration =
                        std::time::Duration::from_secs(300);
                    let download_started = std::time::Instant::now();
                    let mut response = send_download_get_safe_redirects(
                        client,
                        &source.url,
                        &source.headers,
                        None,
                    )
                    .await?
                    .error_for_status()
                    .context("сервер отказал в скачивании трека")?;
                    let expected_len = response.content_length().or(source.content_length);
                    if expected_len.is_some_and(|exp| exp > MAX_DOWNLOAD_TRACK_BYTES as u64) {
                        bail!("размер трека превышает допустимый лимит (300 МиБ)");
                    }
                    let mut total_bytes = 0usize;
                    while let Some(chunk) = response
                        .chunk()
                        .await
                        .context("сбой при загрузке аудиоданных")?
                    {
                        if download_started.elapsed() > MAX_DOWNLOAD_DURATION {
                            bail!("превышен общий таймаут скачивания трека");
                        }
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
                    if let Some(exp) = expected_len
                        && (total_bytes as u64) < exp
                    {
                        bail!(
                            "поток оборвался до завершения файла ({total_bytes}/{exp} байт)"
                        );
                    }
                    Ok(())
                }
            }
            .await;

            if let Err(err) = write_result {
                let _ = tokio::fs::remove_file(&temporary).await;
                return Err(err);
            }

            let tmp_move = temporary.clone();
            let dst_move = dest.to_path_buf();
            let rename_res = tokio::task::spawn_blocking(move || {
                crate::fs_util::replace_file_atomic(&tmp_move, &dst_move)
            })
            .await
            .context("сбой задачи завершения скачивания")?;
            if let Err(err) = rename_res {
                let _ = tokio::fs::remove_file(&temporary).await;
                return Err(err).context("не удалось завершить скачивание");
            }
            http_temp_guard.0 = None;
            Ok(())
        }
        other => bail!("схема {other} не поддерживается для скачивания"),
    }
}

/// Разбирает HTTP-заголовок `Content-Range: bytes START-END/TOTAL` (или `bytes START-END/*`).
/// Отклоняет диапазоны с `start > end` или `end >= total`.
pub(crate) fn parse_download_content_range(header: &str) -> Option<(u64, u64, Option<u64>)> {
    let rest = header.trim().strip_prefix("bytes")?.trim();
    let (range_part, total_part) = rest.split_once('/')?;
    let (start_str, end_str) = range_part.trim().split_once('-')?;
    let start = start_str.trim().parse::<u64>().ok()?;
    let end = end_str.trim().parse::<u64>().ok()?;
    if start > end {
        return None;
    }
    let total_trimmed = total_part.trim();
    let total = if total_trimmed == "*" {
        None
    } else {
        let tot = total_trimmed.parse::<u64>().ok()?;
        if end >= tot {
            return None;
        }
        Some(tot)
    };
    Some((start, end, total))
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

    #[test]
    fn d2_parse_download_content_range_validates_bounds() {
        assert_eq!(
            parse_download_content_range("bytes 0-511/1024"),
            Some((0, 511, Some(1024)))
        );
        assert_eq!(
            parse_download_content_range("bytes 512-1023/*"),
            Some((512, 1023, None))
        );
        for bad in [
            "bytes 512-100/1024",
            "bytes 0-1024/1024",
            "bytes 0-0/0",
            "items 0-511/1024",
            "bytes */1024",
        ] {
            assert_eq!(
                parse_download_content_range(bad),
                None,
                "must reject invalid Content-Range: {bad}"
            );
        }
    }

    #[tokio::test]
    async fn d2_download_rejects_mismatched_content_range_start() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            // 1-й запрос: отдаём bytes 0-9/20 (10 байт)
            if let Ok((mut s1, _)) = listener.accept().await {
                let mut req = [0u8; 512];
                let _ = s1.read(&mut req).await;
                let _ = s1
                    .write_all(
                        b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-9/20\r\nContent-Length: 10\r\nConnection: close\r\n\r\n0123456789",
                    )
                    .await;
            }
            // 2-й запрос (Range: bytes=10-): сервер врёт и шлёт Content-Range с start=0!
            if let Ok((mut s2, _)) = listener.accept().await {
                let mut req = [0u8; 512];
                let _ = s2.read(&mut req).await;
                let _ = s2
                    .write_all(
                        b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-19/20\r\nContent-Length: 20\r\nConnection: close\r\n\r\n01234567890123456789",
                    )
                    .await;
            }
        });

        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("track.mp3");
        let source = crate::model::PlaybackSource {
            url: url::Url::parse(&format!("http://{addr}/track.mp3")).unwrap(),
            headers: std::collections::BTreeMap::new(),
            mime_type: Some("audio/mpeg".to_string()),
            supports_range: true,
            expires_at_ms: None,
            capability: crate::model::PlaybackCapability::Full,
            duration_ms: Some(1000),
            content_length: Some(20),
        };
        let err = download_playback_source(&source, &dest)
            .await
            .expect_err("mismatched Content-Range start must fail instead of splicing");
        assert!(
            err.to_string().contains("Content-Range"),
            "unexpected error: {err:#}"
        );
        assert!(!dest.exists(), "corrupted file must never be committed");
        server.await.unwrap();
    }
}
