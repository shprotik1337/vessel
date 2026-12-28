use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

use crate::{commands, is_allowed_ipc_window, GuiCore};

/// Lock-free флаг разрешения сетевой загрузки серверных обложек (`account_state.is_authenticated() && !server_offline`).
/// Убирает любой захват `Mutex<GuiCore>` с URI-scheme потока WebView2.
static IMAGE_STREAMING_NETWORK_ALLOWED: AtomicBool = AtomicBool::new(false);

pub fn set_streaming_network_allowed(allowed: bool) {
    IMAGE_STREAMING_NETWORK_ALLOWED.store(allowed, Ordering::Release);
}

pub fn is_streaming_network_allowed() -> bool {
    IMAGE_STREAMING_NETWORK_ALLOWED.load(Ordering::Acquire)
}

const MAX_IMAGE_CACHE_BYTES: usize = 64 * 1024 * 1024;
const MAX_IMAGE_ENTRY_BYTES: usize = 9 * 1024 * 1024;

#[derive(Default)]
pub struct ImageCache {
    entries: std::collections::HashMap<String, (String, Arc<[u8]>, u64)>,
    order: std::collections::VecDeque<(String, u64)>,
    total_bytes: usize,
    seq: u64,
}

impl ImageCache {
    pub fn get(&mut self, key: &str) -> Option<(String, Arc<[u8]>)> {
        let entry = self.entries.get_mut(key)?;
        self.seq = self.seq.wrapping_add(1);
        entry.2 = self.seq;
        let out = (entry.0.clone(), Arc::clone(&entry.1));
        self.order.push_back((key.to_string(), self.seq));
        let compact_threshold = self.entries.len().saturating_mul(4).max(64);
        if self.order.len() > compact_threshold {
            let entries = &self.entries;
            self.order.retain(|(k, seq)| {
                entries
                    .get(k)
                    .is_some_and(|(_, _, cur_seq)| *cur_seq == *seq)
            });
        }
        Some(out)
    }

    pub fn insert(&mut self, key: String, mime: String, bytes: Arc<[u8]>) {
        if bytes.len() > MAX_IMAGE_ENTRY_BYTES || bytes.len() > MAX_IMAGE_CACHE_BYTES {
            return;
        }
        if let Some((_, old_bytes, _)) = self.entries.remove(&key) {
            self.total_bytes = self.total_bytes.saturating_sub(old_bytes.len());
        }
        while self.total_bytes.saturating_add(bytes.len()) > MAX_IMAGE_CACHE_BYTES {
            let Some((old_key, old_seq)) = self.order.pop_front() else {
                break;
            };
            if self
                .entries
                .get(&old_key)
                .is_some_and(|(_, _, seq)| *seq == old_seq)
            {
                if let Some((_, removed_bytes, _)) = self.entries.remove(&old_key) {
                    self.total_bytes = self.total_bytes.saturating_sub(removed_bytes.len());
                }
            }
        }
        self.seq = self.seq.wrapping_add(1);
        let new_seq = self.seq;
        self.total_bytes = self.total_bytes.saturating_add(bytes.len());
        self.entries.insert(key.clone(), (mime, bytes, new_seq));
        self.order.push_back((key, new_seq));
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
        self.total_bytes = 0;
    }

    #[cfg(test)]
    fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.entries.len()
    }
}

pub static IMAGE_CACHE: std::sync::OnceLock<std::sync::Mutex<ImageCache>> =
    std::sync::OnceLock::new();

pub fn get_image_cache() -> &'static std::sync::Mutex<ImageCache> {
    IMAGE_CACHE.get_or_init(|| std::sync::Mutex::new(ImageCache::default()))
}

pub fn clear_image_cache() {
    if let Ok(mut guard) = get_image_cache().lock() {
        guard.clear();
    }
}

const MAX_CONCURRENT_IMAGE_FETCHES: usize = 12;

fn image_fetch_semaphore() -> &'static tokio::sync::Semaphore {
    static SEM: std::sync::OnceLock<tokio::sync::Semaphore> = std::sync::OnceLock::new();
    SEM.get_or_init(|| tokio::sync::Semaphore::new(MAX_CONCURRENT_IMAGE_FETCHES))
}

type SingleflightEntry = Option<(String, Arc<[u8]>)>;
type SingleflightRx = tokio::sync::watch::Receiver<Option<SingleflightEntry>>;
type SingleflightMap = std::collections::HashMap<String, SingleflightRx>;

fn image_inflight_map() -> &'static std::sync::Mutex<SingleflightMap> {
    static MAP: std::sync::OnceLock<std::sync::Mutex<SingleflightMap>> = std::sync::OnceLock::new();
    MAP.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

struct ImageInflightGuard {
    key: String,
    tx: Option<tokio::sync::watch::Sender<Option<SingleflightEntry>>>,
}

impl ImageInflightGuard {
    fn complete(mut self, result: SingleflightEntry) {
        if let Ok(mut map) = image_inflight_map().lock() {
            map.remove(&self.key);
        }
        if let Some(tx) = self.tx.take() {
            let _ = tx.send(Some(result));
        }
    }
}

impl Drop for ImageInflightGuard {
    fn drop(&mut self) {
        if let Some(tx) = self.tx.take() {
            if let Ok(mut map) = image_inflight_map().lock() {
                map.remove(&self.key);
            }
            let _ = tx.send(Some(None));
        }
    }
}

enum SingleflightRole {
    Leader(ImageInflightGuard),
    Follower(SingleflightRx),
}

fn acquire_image_singleflight(key: &str) -> SingleflightRole {
    let mut map = image_inflight_map()
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    if let Some(rx) = map.get(key) {
        return SingleflightRole::Follower(rx.clone());
    }
    let (tx, rx) = tokio::sync::watch::channel::<Option<SingleflightEntry>>(None);
    map.insert(key.to_string(), rx);
    SingleflightRole::Leader(ImageInflightGuard {
        key: key.to_string(),
        tx: Some(tx),
    })
}

async fn wait_image_singleflight(mut rx: SingleflightRx) -> SingleflightEntry {
    if let Some(val) = rx.borrow().clone() {
        return val;
    }
    let _ = rx.wait_for(|v| v.is_some()).await;
    rx.borrow().clone().flatten()
}

pub fn detect_image_provider_segment(url: &str) -> Option<&'static str> {
    vessel_core::protocol::detect_image_provider_segment(url)
}

fn resolve_official_image_proxy_url() -> String {
    let mut server_url = vessel_core::config::active_official_server_url().to_string();
    if server_url.is_empty() {
        if let Ok(paths) = vessel_core::config::AppPaths::discover() {
            if let Ok(cfg) = vessel_core::config::AppConfig::load(&paths) {
                if let Some(server) = cfg
                    .vessel_servers
                    .into_iter()
                    .find(|s| s.id == vessel_core::config::OFFICIAL_SERVER_ID)
                {
                    server_url =
                        vessel_core::config::normalize_server_url(&server.url).to_string();
                }
            }
        }
    }
    server_url
}

async fn fetch_image_via_official_proxy(
    target_url: &str,
) -> vessel_core::media::download::ProxyImageFetch {
    use vessel_core::media::download::ProxyImageFetch;
    let server_url = resolve_official_image_proxy_url();
    if server_url.is_empty() {
        return ProxyImageFetch::Unavailable;
    }
    let Ok(client) = vessel_core::remote::ServerClient::official(&server_url, "") else {
        return ProxyImageFetch::Unavailable;
    };
    let Ok((bearer, _)) = client.resolve_active_bearer(None).await else {
        return ProxyImageFetch::Unavailable;
    };
    vessel_core::media::download::fetch_image_via_official_proxy_status(
        target_url,
        &server_url,
        &bearer,
    )
    .await
}

enum DirectImageFetch {
    Ok(Vec<u8>),
    BlockedSsrf,
    NetworkFailed,
}

async fn fetch_image_direct(target_url: &str, official_server_url: &str) -> DirectImageFetch {
    if !vessel_core::protocol::is_allowed_image_url_with_official(target_url, official_server_url)
    {
        return DirectImageFetch::BlockedSsrf;
    }
    let client = vessel_core::media::download::shared_image_direct_client();
    let Ok(mut current_url) =
        vessel_core::config::validate_public_url(target_url, true, false).await
    else {
        return DirectImageFetch::BlockedSsrf;
    };
    for _ in 0..=3 {
        let Ok(resp) = client
            .get(current_url.clone())
            .header(
                "User-Agent",
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:140.0) Gecko/20100101 Firefox/140.0",
            )
            .timeout(std::time::Duration::from_secs(6))
            .send()
            .await
        else {
            return DirectImageFetch::NetworkFailed;
        };
        if resp.status().is_redirection() {
            let Some(loc) = resp.headers().get("location").and_then(|v| v.to_str().ok()) else {
                return DirectImageFetch::NetworkFailed;
            };
            let Ok(next) = current_url.join(loc) else {
                return DirectImageFetch::BlockedSsrf;
            };
            if !vessel_core::protocol::is_allowed_image_url_with_official(
                next.as_str(),
                official_server_url,
            ) {
                return DirectImageFetch::BlockedSsrf;
            }
            let Ok(valid_next) =
                vessel_core::config::validate_public_url(next.as_str(), true, false).await
            else {
                return DirectImageFetch::BlockedSsrf;
            };
            current_url = valid_next;
            continue;
        }
        if !resp.status().is_success() {
            return DirectImageFetch::NetworkFailed;
        }
        let Some(bytes) = vessel_core::media::download::read_response_bytes_capped(
            resp,
            vessel_core::media::download::MAX_IMAGE_BYTES,
        )
        .await
        else {
            return DirectImageFetch::NetworkFailed;
        };
        return DirectImageFetch::Ok(bytes);
    }
    DirectImageFetch::NetworkFailed
}

pub async fn fetch_image_bytes(
    target_url: &str,
    is_server_routed: bool,
    allow_streaming_network: bool,
) -> Option<(String, Arc<[u8]>)> {
    let cache = get_image_cache();
    if let Ok(mut guard) = cache.lock() {
        if let Some(entry) = guard.get(target_url) {
            return Some(entry);
        }
    }

    if is_server_routed && !allow_streaming_network {
        return None;
    }

    let official_server_url = resolve_official_image_proxy_url();
    if !vessel_core::protocol::is_allowed_image_url_with_official(target_url, &official_server_url)
    {
        vessel_core::dlog!("[image] blocked untrusted image host: {}", target_url);
        return None;
    }

    // Первичная проверка схемы (строго https://) и публичности URL до обращения к серверному прокси
    if vessel_core::config::validate_public_url(target_url, true, false)
        .await
        .is_err()
    {
        vessel_core::dlog!("[image] blocked unsafe/non-https image URL: {}", target_url);
        return None;
    }

    // Singleflight: дедупликация параллельных запросов на один и тот же URL.
    let guard = match acquire_image_singleflight(target_url) {
        SingleflightRole::Follower(rx) => return wait_image_singleflight(rx).await,
        SingleflightRole::Leader(g) => g,
    };

    // Повторная проверка кэша после входа в leader (на случай гонки с только что завершённым запросом).
    if let Ok(mut c) = cache.lock() {
        if let Some(entry) = c.get(target_url) {
            guard.complete(Some(entry.clone()));
            return Some(entry);
        }
    }

    let _permit = match image_fetch_semaphore().acquire().await {
        Ok(p) => p,
        Err(_) => {
            guard.complete(None);
            return None;
        }
    };

    let start_acct_gen = vessel_core::vault_sync::current_account_generation();
    let raw_bytes_opt: Option<Vec<u8>> = if !is_server_routed {
        vessel_core::dlog!("[image] local direct fetch for {}", target_url);
        match fetch_image_direct(target_url, &official_server_url).await {
            DirectImageFetch::Ok(bytes) => Some(bytes),
            DirectImageFetch::BlockedSsrf => None,
            DirectImageFetch::NetworkFailed => {
                vessel_core::dlog!(
                    "[image] direct fetch failed, trying server proxy fallback for {}",
                    target_url
                );
                match fetch_image_via_official_proxy(target_url).await {
                    vessel_core::media::download::ProxyImageFetch::Ok(_, b) => Some(b),
                    _ => None,
                }
            }
        }
    } else {
        vessel_core::dlog!("[image] server routed proxy fetch for {}", target_url);
        match fetch_image_via_official_proxy(target_url).await {
            vessel_core::media::download::ProxyImageFetch::Ok(_, b) => Some(b),
            vessel_core::media::download::ProxyImageFetch::Forbidden => {
                vessel_core::dlog!(
                    "[image] server proxy rejected untrusted host (403), blocking direct fallback for {}",
                    target_url
                );
                None
            }
            vessel_core::media::download::ProxyImageFetch::Unavailable => {
                if detect_image_provider_segment(target_url).is_some() {
                    vessel_core::dlog!(
                        "[image] server proxy unavailable, blocking direct CDN fallback for {}",
                        target_url
                    );
                    None
                } else {
                    vessel_core::dlog!(
                        "[image] server proxy unavailable, fallback to direct fetch for {}",
                        target_url
                    );
                    match fetch_image_direct(target_url, &official_server_url).await {
                        DirectImageFetch::Ok(bytes) => Some(bytes),
                        _ => None,
                    }
                }
            }
        }
    };

    if let Some(bytes_vec) = raw_bytes_opt {
        let Some(safe_mime) = commands::common::detect_safe_raster_mime(&bytes_vec) else {
            vessel_core::dlog!(
                "[image] rejected non-raster payload ({} bytes) from {}",
                bytes_vec.len(),
                target_url
            );
            guard.complete(None);
            return None;
        };
        let content_type = safe_mime.to_string();
        let shared: Arc<[u8]> = Arc::from(bytes_vec);
        if vessel_core::vault_sync::current_account_generation() == start_acct_gen {
            if let Ok(mut c) = cache.lock() {
                c.insert(
                    target_url.to_string(),
                    content_type.clone(),
                    Arc::clone(&shared),
                );
            }
        }
        let result = (content_type, shared);
        guard.complete(Some(result.clone()));
        return Some(result);
    }

    guard.complete(None);
    None
}

fn allowed_vessel_img_origin(req: &tauri::http::Request<Vec<u8>>) -> Option<&'static str> {
    let origin = req.headers().get("origin")?.to_str().ok()?.trim();
    match origin {
        "http://tauri.localhost" => Some("http://tauri.localhost"),
        "https://tauri.localhost" => Some("https://tauri.localhost"),
        "tauri://localhost" => Some("tauri://localhost"),
        #[cfg(debug_assertions)]
        "http://localhost:1420" => Some("http://localhost:1420"),
        #[cfg(debug_assertions)]
        "http://127.0.0.1:1420" => Some("http://127.0.0.1:1420"),
        _ => None,
    }
}

fn attach_vessel_img_cors(
    mut response: tauri::http::Response<Vec<u8>>,
    origin: Option<&'static str>,
) -> tauri::http::Response<Vec<u8>> {
    if let Some(allowed) = origin {
        response.headers_mut().insert(
            tauri::http::header::ACCESS_CONTROL_ALLOW_ORIGIN,
            tauri::http::HeaderValue::from_static(allowed),
        );
        response.headers_mut().insert(
            tauri::http::header::VARY,
            tauri::http::HeaderValue::from_static("Origin"),
        );
    }
    response
}

fn empty_vessel_img_response(
    status: u16,
    cors_origin: Option<&'static str>,
) -> tauri::http::Response<Vec<u8>> {
    let res = tauri::http::Response::builder()
        .status(status)
        .header("Content-Security-Policy", "default-src 'none'; sandbox")
        .header("X-Content-Type-Options", "nosniff")
        .body(Vec::new())
        .unwrap();
    attach_vessel_img_cors(res, cors_origin)
}

pub(crate) fn handle_vessel_img_protocol<R: tauri::Runtime>(
    core_for_img: &Arc<Mutex<GuiCore>>,
    ctx: tauri::UriSchemeContext<'_, R>,
    request: tauri::http::Request<Vec<u8>>,
    responder: tauri::UriSchemeResponder,
) {
    // Протокол vessel-img разрешён СТРОГО главному окну приложения (блокирует доступ из окон логина).
    if !is_allowed_ipc_window(ctx.webview_label()) {
        let forbidden = tauri::http::Response::builder()
            .status(403)
            .header("Content-Security-Policy", "default-src 'none'; sandbox")
            .header("X-Content-Type-Options", "nosniff")
            .body(Vec::new())
            .unwrap();
        responder.respond(forbidden);
        return;
    }

    let cache = get_image_cache();
    let cors_origin = allowed_vessel_img_origin(&request);

    if request.method() == "OPTIONS" {
        let response = tauri::http::Response::builder()
            .status(204)
            .header("Access-Control-Allow-Methods", "GET, HEAD, OPTIONS")
            .header("Access-Control-Max-Age", "86400")
            .body(Vec::new())
            .unwrap();
        responder.respond(attach_vessel_img_cors(response, cors_origin));
        return;
    }

    let uri = request.uri();
    let query = uri.query().unwrap_or_default();
    let (file_param, workshop_media_param, profile_media_param, mut target_url) =
        parse_vessel_img_query(query);

    if let Some(media_id) = profile_media_param {
        let core_clone = Arc::clone(core_for_img);
        tauri::async_runtime::spawn(async move {
            let valid = media_id
                .split_once('.')
                .is_some_and(|(h, ext)| {
                    h.len() == 64
                        && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
                        && matches!(ext, "webp" | "jpg" | "png" | "gif")
                });
            if !valid {
                responder.respond(empty_vessel_img_response(400, cors_origin));
                return;
            }
            let cache_key = format!("profile:{media_id}");
            if let Some((mime, bytes)) = cache.lock().unwrap_or_else(|p| p.into_inner()).get(&cache_key) {
                let body = bytes.to_vec();
                let response = tauri::http::Response::builder()
                    .status(200)
                    .header("Content-Type", mime)
                    .header("Content-Length", body.len().to_string())
                    .header("X-Content-Type-Options", "nosniff")
                    .header("Content-Security-Policy", "default-src 'none'; sandbox")
                    .header("Cache-Control", "public, max-age=2592000, immutable")
                    .body(body)
                    .unwrap();
                responder.respond(attach_vessel_img_cors(response, cors_origin));
                return;
            }
            let sf_guard = match acquire_image_singleflight(&cache_key) {
                SingleflightRole::Follower(rx) => {
                    if let Some((mime, bytes)) = wait_image_singleflight(rx).await {
                        let body = bytes.to_vec();
                        let response = tauri::http::Response::builder()
                            .status(200)
                            .header("Content-Type", mime)
                            .header("Content-Length", body.len().to_string())
                            .header("X-Content-Type-Options", "nosniff")
                            .header("Content-Security-Policy", "default-src 'none'; sandbox")
                            .header("Cache-Control", "public, max-age=2592000, immutable")
                            .body(body)
                            .unwrap();
                        responder.respond(attach_vessel_img_cors(response, cors_origin));
                    } else {
                        responder.respond(empty_vessel_img_response(404, cors_origin));
                    }
                    return;
                }
                SingleflightRole::Leader(g) => g,
            };
            let start_acct_gen = vessel_core::vault_sync::current_account_generation();
            let Ok(_permit) = image_fetch_semaphore().acquire().await else {
                sf_guard.complete(None);
                responder.respond(empty_vessel_img_response(503, cors_origin));
                return;
            };
            let Ok((client, _)) = crate::community::client_with_secrets_from_core(&core_clone).await else {
                sf_guard.complete(None);
                responder.respond(empty_vessel_img_response(503, cors_origin));
                return;
            };
            let Ok(bytes) = client.profile_download_media(&media_id).await else {
                sf_guard.complete(None);
                responder.respond(empty_vessel_img_response(404, cors_origin));
                return;
            };
            let Some(verified_mime) = commands::common::detect_safe_raster_mime(&bytes) else {
                sf_guard.complete(None);
                responder.respond(empty_vessel_img_response(415, cors_origin));
                return;
            };
            let shared: Arc<[u8]> = Arc::from(bytes.as_slice());
            if vessel_core::vault_sync::current_account_generation() == start_acct_gen {
                cache
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .insert(cache_key, verified_mime.to_string(), Arc::clone(&shared));
            }
            sf_guard.complete(Some((verified_mime.to_string(), shared)));
            let response = tauri::http::Response::builder()
                .status(200)
                .header("Content-Type", verified_mime)
                .header("Content-Length", bytes.len().to_string())
                .header("X-Content-Type-Options", "nosniff")
                .header("Content-Security-Policy", "default-src 'none'; sandbox")
                .header("Cache-Control", "public, max-age=2592000, immutable")
                .body(bytes)
                .unwrap();
            responder.respond(attach_vessel_img_cors(response, cors_origin));
        });
        return;
    }

    if let Some(media_id) = workshop_media_param {
        let core_clone = Arc::clone(core_for_img);
        tauri::async_runtime::spawn(async move {
            let valid = media_id
                .split_once('.')
                .is_some_and(|(h, ext)| {
                    h.len() == 64
                        && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
                        && matches!(ext, "webp" | "jpg" | "png")
                });
            if !valid {
                responder.respond(empty_vessel_img_response(400, cors_origin));
                return;
            }
            let cache_key = format!("workshop:{media_id}");
            if let Some((mime, bytes)) = cache.lock().unwrap_or_else(|p| p.into_inner()).get(&cache_key) {
                let body = bytes.to_vec();
                let response = tauri::http::Response::builder()
                    .status(200)
                    .header("Content-Type", mime)
                    .header("Content-Length", body.len().to_string())
                    .header("X-Content-Type-Options", "nosniff")
                    .header("Content-Security-Policy", "default-src 'none'; sandbox")
                    .header("Cache-Control", "public, max-age=86400")
                    .body(body)
                    .unwrap();
                responder.respond(attach_vessel_img_cors(response, cors_origin));
                return;
            }
            let sf_guard = match acquire_image_singleflight(&cache_key) {
                SingleflightRole::Follower(rx) => {
                    if let Some((mime, bytes)) = wait_image_singleflight(rx).await {
                        let body = bytes.to_vec();
                        let response = tauri::http::Response::builder()
                            .status(200)
                            .header("Content-Type", mime)
                            .header("Content-Length", body.len().to_string())
                            .header("X-Content-Type-Options", "nosniff")
                            .header("Content-Security-Policy", "default-src 'none'; sandbox")
                            .header("Cache-Control", "public, max-age=86400")
                            .body(body)
                            .unwrap();
                        responder.respond(attach_vessel_img_cors(response, cors_origin));
                    } else {
                        responder.respond(empty_vessel_img_response(404, cors_origin));
                    }
                    return;
                }
                SingleflightRole::Leader(g) => g,
            };
            let start_acct_gen = vessel_core::vault_sync::current_account_generation();
            let Ok(_permit) = image_fetch_semaphore().acquire().await else {
                sf_guard.complete(None);
                responder.respond(empty_vessel_img_response(503, cors_origin));
                return;
            };
            let Ok((client, _)) = crate::community::client_with_secrets_from_core(&core_clone).await else {
                sf_guard.complete(None);
                responder.respond(empty_vessel_img_response(503, cors_origin));
                return;
            };
            let Ok(bytes) = client.workshop_download_media(&media_id).await else {
                sf_guard.complete(None);
                responder.respond(empty_vessel_img_response(404, cors_origin));
                return;
            };
            let Some(verified_mime) = commands::common::detect_safe_raster_mime(&bytes) else {
                sf_guard.complete(None);
                responder.respond(empty_vessel_img_response(415, cors_origin));
                return;
            };
            // Сохраняем Arc<[u8]> в кэш только если поколение аккаунта не сменилось за время загрузки.
            let shared: Arc<[u8]> = Arc::from(bytes.as_slice());
            if vessel_core::vault_sync::current_account_generation() == start_acct_gen {
                cache
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .insert(cache_key, verified_mime.to_string(), Arc::clone(&shared));
            }
            sf_guard.complete(Some((verified_mime.to_string(), shared)));
            let response = tauri::http::Response::builder()
                .status(200)
                .header("Content-Type", verified_mime)
                .header("Content-Length", bytes.len().to_string())
                .header("X-Content-Type-Options", "nosniff")
                .header("Content-Security-Policy", "default-src 'none'; sandbox")
                .header("Cache-Control", "public, max-age=86400")
                .body(bytes)
                .unwrap();
            responder.respond(attach_vessel_img_cors(response, cors_origin));
        });
        return;
    }

    if let Some(local_path) = file_param.or_else(|| {
        target_url
            .as_ref()
            .and_then(|u| u.strip_prefix("file://"))
            .map(|s| s.to_string())
    }) {
        tauri::async_runtime::spawn(async move {
            // Все синхронные операции ФС (`symlink_metadata`, `AppPaths::discover`, `canonicalize`)
            // вынесены в `spawn_blocking`, чтобы не блокировать Tokio worker.
            let checked = tokio::task::spawn_blocking(move || {
                let raw_path = std::path::Path::new(&local_path);
                let safe_precheck = commands::common::is_safe_local_path(raw_path)
                    && raw_path.is_absolute()
                    && std::fs::symlink_metadata(raw_path)
                        .map(|m| {
                            !m.file_type().is_symlink()
                                && m.is_file()
                                && m.len() <= vessel_core::media::download::MAX_IMAGE_BYTES as u64
                        })
                        .unwrap_or(false);
                if !safe_precheck {
                    return None;
                }
                let allowed_root = vessel_core::config::AppPaths::discover()
                    .ok()
                    .and_then(|p| std::fs::canonicalize(p.data_dir.join("wallpapers")).ok());
                let canon_path = std::fs::canonicalize(raw_path).ok();
                match (&allowed_root, canon_path) {
                    (Some(root), Some(target)) if target.starts_with(root) && target.is_file() => {
                        Some(target)
                    }
                    _ => None,
                }
            })
            .await
            .ok()
            .flatten();
            let Some(safe_path) = checked else {
                responder.respond(empty_vessel_img_response(403, cors_origin));
                return;
            };
            let ext_mime = safe_path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase());
            let is_allowed_ext = matches!(
                ext_mime.as_deref(),
                Some("png" | "jpg" | "jpeg" | "jfif" | "webp" | "gif" | "avif" | "bmp" | "ico")
            );
            if !is_allowed_ext {
                responder.respond(empty_vessel_img_response(403, cors_origin));
                return;
            }
            let Ok(meta) = tokio::fs::symlink_metadata(&safe_path).await else {
                responder.respond(empty_vessel_img_response(404, cors_origin));
                return;
            };
            if meta.file_type().is_symlink() || !meta.is_file() {
                responder.respond(empty_vessel_img_response(403, cors_origin));
                return;
            }
            if meta.len() > vessel_core::media::download::MAX_IMAGE_BYTES as u64 {
                responder.respond(empty_vessel_img_response(413, cors_origin));
                return;
            }
            match tokio::fs::read(&safe_path).await {
                Ok(bytes) => {
                    if bytes.len() > vessel_core::media::download::MAX_IMAGE_BYTES {
                        responder.respond(empty_vessel_img_response(413, cors_origin));
                        return;
                    }
                    let Some(verified_mime) = commands::common::detect_safe_raster_mime(&bytes) else {
                        responder.respond(empty_vessel_img_response(415, cors_origin));
                        return;
                    };
                    let response = tauri::http::Response::builder()
                        .status(200)
                        .header("Content-Type", verified_mime)
                        .header("Content-Length", bytes.len().to_string())
                        .header("X-Content-Type-Options", "nosniff")
                        .header("Content-Security-Policy", "default-src 'none'; sandbox")
                        .header("Content-Disposition", "inline")
                        .header("Cache-Control", "public, max-age=86400")
                        .body(bytes)
                        .unwrap();
                    responder.respond(attach_vessel_img_cors(response, cors_origin));
                }
                Err(err) => {
                    vessel_core::dlog!(
                        "[vessel-img] cannot read local file {}: {err}",
                        safe_path.display()
                    );
                    responder.respond(empty_vessel_img_response(404, cors_origin));
                }
            }
        });
        return;
    }

    if target_url.is_none() {
        target_url = decode_vessel_img_fallback_path(uri.path());
    }

    let Some(target_url) = target_url else {
        responder.respond(empty_vessel_img_response(400, cors_origin));
        return;
    };

    if let Ok(mut guard) = cache.lock() {
        if let Some((mime, bytes)) = guard.get(&target_url) {
            let body = bytes.to_vec();
            let response = tauri::http::Response::builder()
                .status(200)
                .header("Content-Type", mime)
                .header("Content-Length", body.len().to_string())
                .header("X-Content-Type-Options", "nosniff")
                .header("Content-Security-Policy", "default-src 'none'; sandbox")
                .header("Content-Disposition", "inline")
                .header("Cache-Control", "public, max-age=2592000, immutable")
                .body(body)
                .unwrap();
            responder.respond(attach_vessel_img_cors(response, cors_origin));
            return;
        }
    }

    // Lock-free чтение состояния сети без захвата `Mutex<GuiCore>` на URI-scheme потоке WebView2.
    let _ = core_for_img;
    let is_server_routed = detect_image_provider_segment(&target_url).is_some();
    let allow_streaming_network = is_streaming_network_allowed();

    if is_server_routed && !allow_streaming_network {
        responder.respond(empty_vessel_img_response(404, cors_origin));
        return;
    }

    tauri::async_runtime::spawn(async move {
        if let Some((content_type, bytes_vec)) =
            fetch_image_bytes(&target_url, is_server_routed, allow_streaming_network).await
        {
            let safe_ct = tauri::http::HeaderValue::from_str(content_type.trim())
                .ok()
                .unwrap_or_else(|| tauri::http::HeaderValue::from_static("image/jpeg"));
            let body = bytes_vec.to_vec();
            if let Ok(response) = tauri::http::Response::builder()
                .status(200)
                .header("Content-Type", safe_ct)
                .header("Content-Length", body.len().to_string())
                .header("X-Content-Type-Options", "nosniff")
                .header("Content-Security-Policy", "default-src 'none'; sandbox")
                .header("Content-Disposition", "inline")
                .header("Cache-Control", "public, max-age=2592000, immutable")
                .body(body)
            {
                responder.respond(attach_vessel_img_cors(response, cors_origin));
                return;
            }
        }

        responder.respond(empty_vessel_img_response(404, cors_origin));
    });
}

fn parse_vessel_img_query(
    query: &str,
) -> (Option<String>, Option<String>, Option<String>, Option<String>) {
    // Сохраняем литеральный '+' в URL CDN (form_urlencoded иначе превращает '+' в пробел).
    let safe_query = query.replace('+', "%2B");
    let mut file_param = None;
    let mut workshop_media_param = None;
    let mut profile_media_param = None;
    let mut target_url = None;
    for (k, v) in url::form_urlencoded::parse(safe_query.as_bytes()) {
        match k.as_ref() {
            "file" if file_param.is_none() => file_param = Some(v.into_owned()),
            "workshop_media" if workshop_media_param.is_none() => {
                workshop_media_param = Some(v.into_owned());
            }
            "profile_media" if profile_media_param.is_none() => {
                profile_media_param = Some(v.into_owned());
            }
            "url" if target_url.is_none() => target_url = Some(v.into_owned()),
            _ => {}
        }
    }
    (file_param, workshop_media_param, profile_media_param, target_url)
}

fn decode_vessel_img_fallback_path(path: &str) -> Option<String> {
    if path.starts_with("/https://") {
        return Some(path[1..].to_string());
    }
    if path.len() <= 1 {
        return None;
    }
    let raw_path = path[1..].replace('+', "%2B");
    let decoded = url::form_urlencoded::parse(format!("url={raw_path}").as_bytes())
        .find(|(k, _)| k == "url")
        .map(|(_, v)| v.into_owned())
        .unwrap_or_default();
    if decoded.starts_with("https://") {
        Some(decoded)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_image_provider_segment_rejects_http() {
        assert_eq!(
            detect_image_provider_segment("https://i.scdn.co/image/abc"),
            Some("spotify")
        );
        assert_eq!(
            detect_image_provider_segment("http://i.scdn.co/image/abc"),
            None
        );
    }

    #[test]
    fn untrusted_image_host_is_rejected_fail_closed() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let res = rt.block_on(fetch_image_bytes(
            "https://attacker.example/hit.png",
            false,
            true,
        ));
        assert!(res.is_none());
    }

    #[test]
    fn image_cache_enforces_64mib_lru_cap() {
        let mut cache = ImageCache::default();
        let chunk: Arc<[u8]> = Arc::from(vec![0u8; 4 * 1024 * 1024]); // 4 MiB (< 5 MiB per entry)
        for i in 0..20 {
            if i > 0 {
                let _ = cache.get("https://cdn.example/0.png");
            }
            cache.insert(
                format!("https://cdn.example/{i}.png"),
                "image/png".to_string(),
                Arc::clone(&chunk),
            );
        }
        assert!(cache.total_bytes() <= MAX_IMAGE_CACHE_BYTES);
        assert_eq!(cache.len(), 16); // 16 * 4 MiB = 64 MiB
        let hit = cache.get("https://cdn.example/0.png").expect("entry 0 cached");
        assert!(Arc::ptr_eq(&hit.1, &chunk), "ImageCache must return shared Arc<[u8]> without copying");
        assert!(cache.get("https://cdn.example/1.png").is_none());
    }

    #[test]
    fn vessel_img_query_preserves_literal_plus_in_urls() {
        let (_, _, _, url) = parse_vessel_img_query("url=https://cdn.example/a+b/c%2Bd.jpg");
        assert_eq!(url.as_deref(), Some("https://cdn.example/a+b/c+d.jpg"));
        let decoded = decode_vessel_img_fallback_path("/https%3A%2F%2Fcdn.example%2Fa+b.png");
        assert_eq!(decoded.as_deref(), Some("https://cdn.example/a+b.png"));
    }

    #[test]
    fn c4_clear_image_cache_empties_entries_and_bytes() {
        let mut cache = ImageCache::default();
        let chunk: Arc<[u8]> = Arc::from(vec![7u8; 1024]);
        cache.insert(
            "https://cdn.example/cover.png".to_string(),
            "image/png".to_string(),
            Arc::clone(&chunk),
        );
        assert_eq!(cache.len(), 1);
        assert_eq!(cache.total_bytes(), 1024);
        cache.clear();
        assert_eq!(cache.len(), 0);
        assert_eq!(cache.total_bytes(), 0);
        assert!(cache.get("https://cdn.example/cover.png").is_none());

        // Проверяем глобальный helper `clear_image_cache()`.
        get_image_cache().lock().unwrap().insert(
            "workshop:test-clear".to_string(),
            "image/png".to_string(),
            chunk,
        );
        clear_image_cache();
        assert!(get_image_cache()
            .lock()
            .unwrap()
            .get("workshop:test-clear")
            .is_none());
    }

    #[test]
    fn d4_streaming_network_flag_is_lock_free_and_wallpaper_pruner_keeps_referenced() {
        set_streaming_network_allowed(true);
        assert!(is_streaming_network_allowed());
        set_streaming_network_allowed(false);
        assert!(!is_streaming_network_allowed());

        let tmp = std::env::temp_dir().join(format!(
            "vessel_d4_wp_gc_{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        let ref_name = "wallpaper_ref_keep.png";
        let current_name = "wallpaper_cur_keep.png";
        std::fs::write(tmp.join(ref_name), b"ref").unwrap();
        std::fs::write(tmp.join(current_name), b"cur").unwrap();
        for i in 0..10 {
            let p = tmp.join(format!("wallpaper_old_{i:02}.png"));
            std::fs::write(&p, b"old").unwrap();
        }
        // Путь в URL записан по правилам текущей ОС.
        let dir = if cfg!(windows) { "C%3A%5Cwallpapers%5C" } else { "%2Fdata%2Fwallpapers%2F" };
        let base = commands::common::VESSEL_IMG_BASE;
        let custom_json = serde_json::json!({
            "theme": {
                "wallpaperData": format!("{base}?file={dir}{ref_name}")
            }
        });
        let refs = commands::system::collect_referenced_wallpaper_names(Some(&custom_json), None);
        assert!(refs.contains(ref_name));
        commands::system::prune_unused_wallpapers(&tmp, current_name, &refs);

        assert!(tmp.join(ref_name).exists(), "referenced wallpaper must be preserved");
        assert!(tmp.join(current_name).exists(), "newly saved wallpaper must be preserved");
        let remaining_old = std::fs::read_dir(&tmp)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("wallpaper_old_"))
            .count();
        assert_eq!(remaining_old, 6, "stale unreferenced wallpapers beyond cap=6 must be pruned");
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
