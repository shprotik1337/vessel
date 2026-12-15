use std::sync::{Arc, Mutex};

use crate::{commands, is_allowed_ipc_window, GuiCore};

const MAX_IMAGE_CACHE_BYTES: usize = 64 * 1024 * 1024;
const MAX_IMAGE_ENTRY_BYTES: usize = 5 * 1024 * 1024;

#[derive(Default)]
pub struct ImageCache {
    entries: std::collections::HashMap<String, (String, Vec<u8>, u64)>,
    order: std::collections::VecDeque<(String, u64)>,
    total_bytes: usize,
    seq: u64,
}

impl ImageCache {
    pub fn get(&mut self, key: &str) -> Option<(String, Vec<u8>)> {
        let entry = self.entries.get_mut(key)?;
        self.seq = self.seq.wrapping_add(1);
        entry.2 = self.seq;
        let out = (entry.0.clone(), entry.1.clone());
        self.order.push_back((key.to_string(), self.seq));
        Some(out)
    }

    pub fn insert(&mut self, key: String, mime: String, bytes: Vec<u8>) {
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
) -> vessel_core::provider::download::ProxyImageFetch {
    use vessel_core::provider::download::ProxyImageFetch;
    let server_url = resolve_official_image_proxy_url();
    if server_url.is_empty() {
        return ProxyImageFetch::Unavailable;
    }
    let Ok(client) = vessel_core::provider::remote::ServerClient::official(&server_url, "") else {
        return ProxyImageFetch::Unavailable;
    };
    let Ok((bearer, _)) = client.resolve_active_bearer(None).await else {
        return ProxyImageFetch::Unavailable;
    };
    vessel_core::provider::download::fetch_image_via_official_proxy_status(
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
    let client = vessel_core::provider::download::shared_image_direct_client();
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
        let Some(bytes) = vessel_core::provider::download::read_response_bytes_capped(
            resp,
            vessel_core::provider::download::MAX_IMAGE_BYTES,
        )
        .await
        else {
            return DirectImageFetch::NetworkFailed;
        };
        return DirectImageFetch::Ok(bytes);
    }
    DirectImageFetch::NetworkFailed
}

fn is_image_server_routed(_core: &GuiCore, url: &str) -> bool {
    detect_image_provider_segment(url).is_some()
}

pub async fn fetch_image_bytes(
    target_url: &str,
    is_server_routed: bool,
    allow_streaming_network: bool,
) -> Option<(String, Vec<u8>)> {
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
                    vessel_core::provider::download::ProxyImageFetch::Ok(_, b) => Some(b),
                    _ => None,
                }
            }
        }
    } else {
        vessel_core::dlog!("[image] server routed proxy fetch for {}", target_url);
        match fetch_image_via_official_proxy(target_url).await {
            vessel_core::provider::download::ProxyImageFetch::Ok(_, b) => Some(b),
            vessel_core::provider::download::ProxyImageFetch::Forbidden => {
                vessel_core::dlog!(
                    "[image] server proxy rejected untrusted host (403), blocking direct fallback for {}",
                    target_url
                );
                None
            }
            vessel_core::provider::download::ProxyImageFetch::Unavailable => {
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
            return None;
        };
        let content_type = safe_mime.to_string();
        if let Ok(mut guard) = cache.lock() {
            guard.insert(
                target_url.to_string(),
                content_type.clone(),
                bytes_vec.clone(),
            );
        }
        return Some((content_type, bytes_vec));
    }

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
    let query = uri.query().unwrap_or_default().to_string();

    let file_param = url::form_urlencoded::parse(query.as_bytes())
        .find(|(k, _)| k == "file")
        .map(|(_, v)| v.into_owned());

    let workshop_media_param = url::form_urlencoded::parse(query.as_bytes())
        .find(|(k, _)| k == "workshop_media")
        .map(|(_, v)| v.into_owned());

    let mut target_url = url::form_urlencoded::parse(query.as_bytes())
        .find(|(k, _)| k == "url")
        .map(|(_, v)| v.into_owned());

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
                let response = tauri::http::Response::builder()
                    .status(200)
                    .header("Content-Type", mime)
                    .header("Content-Length", bytes.len().to_string())
                    .header("X-Content-Type-Options", "nosniff")
                    .header("Content-Security-Policy", "default-src 'none'; sandbox")
                    .header("Cache-Control", "public, max-age=86400")
                    .body(bytes)
                    .unwrap();
                responder.respond(attach_vessel_img_cors(response, cors_origin));
                return;
            }
            let Ok((client, _)) = crate::community::client_with_secrets_from_core(&core_clone).await else {
                responder.respond(empty_vessel_img_response(503, cors_origin));
                return;
            };
            let Ok(bytes) = client.workshop_download_media(&media_id).await else {
                responder.respond(empty_vessel_img_response(404, cors_origin));
                return;
            };
            let Some(verified_mime) = commands::common::detect_safe_raster_mime(&bytes) else {
                responder.respond(empty_vessel_img_response(415, cors_origin));
                return;
            };
            cache
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .insert(cache_key, verified_mime.to_string(), bytes.clone());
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
            let raw_path = std::path::Path::new(&local_path);
            let safe_precheck = commands::common::is_safe_local_path(raw_path)
                && raw_path.is_absolute()
                && std::fs::symlink_metadata(raw_path)
                    .map(|m| {
                        !m.file_type().is_symlink()
                            && m.is_file()
                            && m.len() <= vessel_core::provider::download::MAX_IMAGE_BYTES as u64
                    })
                    .unwrap_or(false);
            if !safe_precheck {
                responder.respond(empty_vessel_img_response(403, cors_origin));
                return;
            }
            let allowed_root = vessel_core::config::AppPaths::discover()
                .ok()
                .and_then(|p| std::fs::canonicalize(p.data_dir.join("wallpapers")).ok());
            let canon_path = std::fs::canonicalize(raw_path).ok();
            let is_confined = match (&allowed_root, &canon_path) {
                (Some(root), Some(target)) => target.starts_with(root) && target.is_file(),
                _ => false,
            };
            if !is_confined {
                responder.respond(empty_vessel_img_response(403, cors_origin));
                return;
            }
            let safe_path = canon_path.unwrap();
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
            if meta.len() > vessel_core::provider::download::MAX_IMAGE_BYTES as u64 {
                responder.respond(empty_vessel_img_response(413, cors_origin));
                return;
            }
            match tokio::fs::read(&safe_path).await {
                Ok(bytes) => {
                    if bytes.len() > vessel_core::provider::download::MAX_IMAGE_BYTES {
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
        let path = uri.path();
        if path.starts_with("/https://") {
            target_url = Some(path[1..].to_string());
        } else if path.len() > 1 {
            let raw_path = &path[1..];
            let decoded: String =
                url::form_urlencoded::parse(format!("url={raw_path}").as_bytes())
                    .find(|(k, _)| k == "url")
                    .map(|(_, v)| v.into_owned())
                    .unwrap_or_default();
            if decoded.starts_with("https://") {
                target_url = Some(decoded);
            }
        }
    }

    let Some(target_url) = target_url else {
        responder.respond(empty_vessel_img_response(400, cors_origin));
        return;
    };

    if let Ok(mut guard) = cache.lock() {
        if let Some((mime, bytes)) = guard.get(&target_url) {
            let response = tauri::http::Response::builder()
                .status(200)
                .header("Content-Type", mime)
                .header("Content-Length", bytes.len().to_string())
                .header("X-Content-Type-Options", "nosniff")
                .header("Content-Security-Policy", "default-src 'none'; sandbox")
                .header("Content-Disposition", "inline")
                .header("Cache-Control", "public, max-age=2592000, immutable")
                .body(bytes)
                .unwrap();
            responder.respond(attach_vessel_img_cors(response, cors_origin));
            return;
        }
    }

    let (is_server_routed, allow_streaming_network) = core_for_img
        .lock()
        .map(|core_guard| {
            (
                is_image_server_routed(&core_guard, &target_url),
                core_guard.account_state.is_authenticated() && !core_guard.server_offline,
            )
        })
        .unwrap_or((false, false));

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
            if let Ok(response) = tauri::http::Response::builder()
                .status(200)
                .header("Content-Type", safe_ct)
                .header("Content-Length", bytes_vec.len().to_string())
                .header("X-Content-Type-Options", "nosniff")
                .header("Content-Security-Policy", "default-src 'none'; sandbox")
                .header("Content-Disposition", "inline")
                .header("Cache-Control", "public, max-age=2592000, immutable")
                .body(bytes_vec)
            {
                responder.respond(attach_vessel_img_cors(response, cors_origin));
                return;
            }
        }

        responder.respond(empty_vessel_img_response(404, cors_origin));
    });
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
        let chunk = vec![0u8; 4 * 1024 * 1024]; // 4 MiB (< 5 MiB per entry)
        for i in 0..20 {
            if i > 0 {
                let _ = cache.get("https://cdn.example/0.png");
            }
            cache.insert(
                format!("https://cdn.example/{i}.png"),
                "image/png".to_string(),
                chunk.clone(),
            );
        }
        assert!(cache.total_bytes() <= MAX_IMAGE_CACHE_BYTES);
        assert_eq!(cache.len(), 16); // 16 * 4 MiB = 64 MiB
        assert!(cache.get("https://cdn.example/0.png").is_some());
        assert!(cache.get("https://cdn.example/1.png").is_none());
    }
}
