use std::{
    collections::{BTreeMap, HashMap},
    io::Read,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use anyhow::{Context, Result, bail, ensure};
use reqwest::{
    StatusCode,
    blocking::{Client, Response},
    header::{CONTENT_LENGTH, HeaderMap, HeaderName, HeaderValue, RANGE},
    redirect::Policy,
};
use url::Url;

use super::manifest::{HlsAsset, validate_url_with_base};

const MANIFEST_LIMIT: usize = 1024 * 1024;
const SEGMENT_LIMIT: usize = 8 * 1024 * 1024;
const MAX_HLS_REDIRECTS: usize = 3;

/// Общий долгоживущий HTTP-клиент для прямых HLS-запросов (без пересоздания TLS/пула на каждый трек).
fn shared_hls_http_client() -> Result<Client> {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    if let Some(existing) = CLIENT.get() {
        return Ok(existing.clone());
    }
    let built = Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .pool_max_idle_per_host(8)
        .pool_idle_timeout(Duration::from_secs(90))
        .tcp_keepalive(Duration::from_secs(30))
        .redirect(Policy::none())
        .dns_resolver(Arc::new(crate::ssrf::PublicOnlyDnsResolver::strict()))
        .build()?;
    let _ = CLIENT.set(built.clone());
    Ok(CLIENT.get().cloned().unwrap_or(built))
}

/// Кэш проксированных HLS-клиентов по URL прокси (до 8 записей):
/// исключает создание нового `reqwest::blocking::Client` и его внутреннего Tokio-потока
/// на каждый VK HLS-запрос. Для локального прокси-туннеля (`127.0.0.1`/`localhost`)
/// разрешается loopback в DNS-резолвере прокси (URL целевых сегментов всё равно
/// проверяются строго через `validate_url_with_base`).
fn cached_proxied_hls_http_client(proxy_raw: &str) -> Result<Client> {
    static PROXIED_CLIENTS: OnceLock<Mutex<HashMap<String, Client>>> = OnceLock::new();
    let cache = PROXIED_CLIENTS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(existing) = cache
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(proxy_raw)
        .cloned()
    {
        return Ok(existing);
    }
    let proxy = reqwest::Proxy::all(proxy_raw).context("некорректный URL прокси для HLS")?;
    let allow_proxy_loopback = Url::parse(proxy_raw).ok().is_some_and(|u| {
        matches!(
            u.host_str(),
            Some("127.0.0.1" | "localhost" | "::1" | "[::1]")
        )
    });
    let built = Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .pool_max_idle_per_host(8)
        .pool_idle_timeout(Duration::from_secs(90))
        .tcp_keepalive(Duration::from_secs(30))
        .redirect(Policy::none())
        .dns_resolver(Arc::new(crate::ssrf::PublicOnlyDnsResolver::new(
            allow_proxy_loopback,
        )))
        .proxy(proxy)
        .build()?;
    let mut guard = cache.lock().unwrap_or_else(|p| p.into_inner());
    if guard.len() >= 8 {
        guard.clear();
    }
    guard.insert(proxy_raw.to_string(), built.clone());
    Ok(built)
}

#[derive(Clone)]
pub(super) struct HlsClient {
    client: Client,
    headers: HeaderMap,
    cancel: Arc<AtomicBool>,
    trusted_host: Option<String>,
}

impl HlsClient {
    pub(super) fn with_proxy_and_cancel(
        headers: &BTreeMap<String, String>,
        proxy_url: Option<&str>,
        cancel: Arc<AtomicBool>,
        trusted_host: Option<String>,
    ) -> Result<Self> {
        let headers = parse_headers(headers)?;
        let client = if let Some(proxy_raw) = proxy_url.map(str::trim).filter(|s| !s.is_empty()) {
            cached_proxied_hls_http_client(proxy_raw)?
        } else {
            shared_hls_http_client()?
        };
        Ok(Self {
            client,
            headers,
            cancel,
            trusted_host,
        })
    }

    pub(super) fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Acquire)
    }

    fn ensure_not_cancelled(&self) -> Result<()> {
        if self.is_cancelled() {
            bail!("загрузка HLS отменена");
        }
        Ok(())
    }

    pub(super) fn fetch_manifest(&self, url: &Url) -> Result<String> {
        self.ensure_not_cancelled()?;
        validate_url_with_base(url, self.trusted_host.as_deref())?;
        let response = self.send_with_retry(url, None)?;
        self.ensure_not_cancelled()?;
        let bytes = read_limited(response, MANIFEST_LIMIT, None, &self.cancel)?;
        String::from_utf8(bytes).context("HLS-плейлист пришёл не в UTF-8")
    }

    pub(super) fn fetch_asset(&self, asset: &HlsAsset) -> Result<Vec<u8>> {
        self.ensure_not_cancelled()?;
        validate_url_with_base(&asset.url, self.trusted_host.as_deref())?;
        if let Some(byte_range) = &asset.byte_range {
            ensure!(
                byte_range.length <= SEGMENT_LIMIT as u64,
                "HLS-сегмент подозрительно жирный"
            );
        }
        let response = self.send_with_retry(&asset.url, asset.byte_range.as_ref())?;
        self.ensure_not_cancelled()?;
        read_limited(
            response,
            SEGMENT_LIMIT,
            asset.byte_range.as_ref().map(|range| range.length),
            &self.cancel,
        )
    }

    fn send_with_retry(
        &self,
        url: &Url,
        byte_range: Option<&super::manifest::HlsByteRange>,
    ) -> Result<Response> {
        let mut last_error = None;
        for attempt in 0..3 {
            self.ensure_not_cancelled()?;
            match self.send(url, byte_range) {
                Ok(response) => return Ok(response),
                Err(error) => {
                    // Постоянные ошибки (401/403/404/410, запрещённый хост/редирект, отсутствие Range)
                    // не ретраим, чтобы сразу триггернуть пере-резолв или fail-fast.
                    if is_permanent_hls_error(&error) {
                        return Err(error);
                    }
                    let is_rate_limited = error
                        .downcast_ref::<crate::audio_error::AudioError>()
                        .is_some_and(|e| e.kind == crate::audio_error::AudioErrorKind::StreamRateLimited);
                    last_error = Some(error);
                    if attempt < 2 {
                        let wait_ms = if is_rate_limited {
                            400 * (attempt + 1)
                        } else {
                            150 * (attempt + 1)
                        };
                        for _ in 0..(wait_ms / 25).max(1) {
                            if self.is_cancelled() {
                                bail!("загрузка HLS отменена");
                            }
                            thread::sleep(Duration::from_millis(25));
                        }
                    }
                }
            }
        }
        Err(last_error.context("HLS-источник не ответил")?)
    }

    fn send(
        &self,
        url: &Url,
        byte_range: Option<&super::manifest::HlsByteRange>,
    ) -> Result<Response> {
        let mut current = url.clone();
        let initial_origin = (
            current.scheme().to_string(),
            current.host_str().unwrap_or_default().to_ascii_lowercase(),
            current.port_or_known_default(),
        );
        let mut same_origin = true;

        for _ in 0..=MAX_HLS_REDIRECTS {
            validate_url_with_base(&current, self.trusted_host.as_deref())?;
            let mut filtered = HeaderMap::new();
            for (name, val) in self.headers.iter() {
                if !same_origin && crate::http_util::is_sensitive_header_name(name.as_str()) {
                    continue;
                }
                filtered.append(name.clone(), val.clone());
            }
            let mut request = self.client.get(current.clone()).headers(filtered);
            if let Some(byte_range) = byte_range {
                let end = byte_range
                    .start
                    .checked_add(byte_range.length - 1)
                    .context("HLS byte range переполнился")?;
                request = request.header(RANGE, format!("bytes={}-{end}", byte_range.start));
            }
            let response = request.send().context("не удалось запросить HLS-ресурс")?;
            let status = response.status();
            if status.is_redirection() {
                let loc = response
                    .headers()
                    .get(reqwest::header::LOCATION)
                    .and_then(|v| v.to_str().ok())
                    .context("пустой Location в редиректе HLS")?;
                let next = current.join(loc).context("некорректный Location в редиректе HLS")?;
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
            if !status.is_success() {
                let msg = format!("HLS-ресурс вернул HTTP {status}");
                return match status {
                    StatusCode::UNAUTHORIZED
                    | StatusCode::FORBIDDEN
                    | StatusCode::NOT_FOUND
                    | StatusCode::GONE => Err(anyhow::Error::new(crate::audio_error::AudioError::new(
                        crate::audio_error::AudioErrorKind::StreamAuthExpired,
                        msg,
                    ))),
                    StatusCode::TOO_MANY_REQUESTS => {
                        Err(anyhow::Error::new(crate::audio_error::AudioError::new(
                            crate::audio_error::AudioErrorKind::StreamRateLimited,
                            msg,
                        )))
                    }
                    _ => bail!("{msg}"),
                };
            }
            if let Some(range) = byte_range {
                if status != StatusCode::PARTIAL_CONTENT {
                    return Err(anyhow::Error::new(crate::audio_error::AudioError::new(
                        crate::audio_error::AudioErrorKind::StreamRangeUnsupported,
                        "HLS-сервер проигнорировал byte range",
                    )));
                }
                if let Some(cr) = response
                    .headers()
                    .get(reqwest::header::CONTENT_RANGE)
                    .and_then(|v| v.to_str().ok())
                {
                    let valid_start = cr
                        .trim()
                        .strip_prefix("bytes ")
                        .or_else(|| cr.trim().strip_prefix("BYTES "))
                        .and_then(|rest| rest.trim().split_once('-'))
                        .and_then(|(s, _)| s.trim().parse::<u64>().ok())
                        .is_some_and(|s| s == range.start);
                    if !valid_start {
                        return Err(anyhow::Error::new(crate::audio_error::AudioError::new(
                            crate::audio_error::AudioErrorKind::StreamRangeUnsupported,
                            format!(
                                "HLS-сервер вернул несовпадающий Content-Range ({cr}, ожидалось смещение {})",
                                range.start
                            ),
                        )));
                    }
                } else if range.start > 0 {
                    return Err(anyhow::Error::new(crate::audio_error::AudioError::new(
                        crate::audio_error::AudioErrorKind::StreamRangeUnsupported,
                        "HLS 206-ответ без Content-Range для ненулевого смещения",
                    )));
                }
            }
            return Ok(response);
        }
        bail!("превышено число редиректов HLS-ресурса")
    }
}

fn is_permanent_hls_error(error: &anyhow::Error) -> bool {
    for cause in error.chain() {
        if let Some(audio_err) = cause.downcast_ref::<crate::audio_error::AudioError>() {
            return matches!(
                audio_err.kind,
                crate::audio_error::AudioErrorKind::StreamAuthExpired
                    | crate::audio_error::AudioErrorKind::StreamRangeUnsupported
            );
        }
    }
    let msg = error.to_string();
    msg.contains("чужой или небезопасный адрес")
        || msg.contains("логин и пароль")
        || msg.contains("загрузка HLS отменена")
}

fn read_limited(
    mut response: Response,
    limit: usize,
    exact: Option<u64>,
    cancel: &AtomicBool,
) -> Result<Vec<u8>> {
    if let Some(length) = response
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok())
    {
        ensure!(
            length <= limit as u64,
            "HLS-ресурс больше разрешённого размера"
        );
    }
    let mut bytes = Vec::with_capacity(exact.unwrap_or(64 * 1024).min(limit as u64) as usize);
    let mut chunk = [0u8; 32 * 1024];
    loop {
        if cancel.load(Ordering::Acquire) {
            bail!("загрузка HLS отменена");
        }
        let n = response
            .read(&mut chunk)
            .context("не удалось прочитать HLS-ресурс")?;
        if n == 0 {
            break;
        }
        ensure!(
            bytes.len().saturating_add(n) <= limit,
            "HLS-ресурс больше разрешённого размера"
        );
        bytes.extend_from_slice(&chunk[..n]);
    }
    if let Some(exact) = exact {
        ensure!(bytes.len() as u64 == exact, "HLS-сервер обрезал byte range");
    }
    Ok(bytes)
}

fn parse_headers(headers: &BTreeMap<String, String>) -> Result<HeaderMap> {
    let mut parsed = HeaderMap::new();
    for (name, value) in headers {
        parsed.insert(
            HeaderName::from_bytes(name.as_bytes()).context("неверное имя HTTP-заголовка")?,
            HeaderValue::from_str(value).context("неверное значение HTTP-заголовка")?,
        );
    }
    Ok(parsed)
}
