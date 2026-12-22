pub fn is_sensitive_header_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower == "authorization"
        || lower == "cookie"
        || lower == "proxy-authorization"
        || lower.starts_with("x-vessel-")
}

/// Читает HTTP-тело не более `max_bytes` чанками с явной проверкой ошибок.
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
