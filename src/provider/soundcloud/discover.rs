use anyhow::{Context, Result, bail};
use reqwest::Client;
use url::Url;

use super::client::build_http;

/// Автопоиск публичного client_id SoundCloud: тянет главную страницу,
/// собирает ссылки на JS-ассеты веб-плеера и сканирует их код с конца.
/// Использует браузерный User-Agent для обхода Cloudflare.
pub async fn discover_client_id() -> Result<String> {
    let http = build_http(
        Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .redirect(reqwest::redirect::Policy::none()),
    )?;

    let resp = http
        .get("https://soundcloud.com/")
        .send()
        .await
        .context("SoundCloud homepage request failed")?
        .error_for_status()
        .context("SoundCloud homepage returned error status")?;
    let html_bytes =
        crate::provider::download::read_response_bytes_capped(resp, 8 * 1024 * 1024)
            .await
            .context("SoundCloud homepage body exceeds 8 MiB or truncated")?;
    let html = String::from_utf8_lossy(&html_bytes).into_owned();

    let mut scripts = Vec::new();
    for chunk in html.split("<script") {
        if let Some(src) = extract_attr(chunk, "src") {
            if let Some(validated_url) = validate_soundcloud_asset_url(src) {
                scripts.push(validated_url);
            }
        }
    }

    // Сканируем с конца (новые бандлы первыми)
    for src in scripts.iter().rev() {
        let resp = match http.get(src.clone()).send().await {
            Ok(r) if r.status().is_success() => r,
            _ => continue,
        };
        let Some(js_bytes) =
            crate::provider::download::read_response_bytes_capped(resp, 8 * 1024 * 1024).await
        else {
            continue;
        };
        let js = String::from_utf8_lossy(&js_bytes);
        for id in find_all_client_ids(&js) {
            if client_id_works(&http, &id).await {
                crate::dlog!("[SoundCloud] найден рабочий client_id: {id}");
                return Ok(id);
            }
        }
    }

    bail!("не удалось автоматически найти client_id SoundCloud — укажи его вручную в Настройках")
}

fn validate_soundcloud_asset_url(raw: &str) -> Option<Url> {
    let parsed = Url::parse(raw.trim()).ok()?;
    if parsed.scheme() != "https"
        || parsed.port().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return None;
    }
    let host = parsed.host_str()?.to_ascii_lowercase();
    if host != "sndcdn.com" && !host.ends_with(".sndcdn.com") {
        return None;
    }
    let path = parsed.path();
    if !path.starts_with("/assets/") || !path.ends_with(".js") || path.contains("..") {
        return None;
    }
    Some(parsed)
}

fn extract_attr<'a>(chunk: &'a str, attr: &str) -> Option<&'a str> {
    let key = format!("{attr}=\"");
    let start = chunk.find(&key)? + key.len();
    let rest = &chunk[start..];
    let end = rest.find('"')?;
    Some(&rest[..end])
}

fn find_all_client_ids(js: &str) -> Vec<String> {
    let mut results = Vec::new();
    for marker in ["client_id:\"", "\"client_id\":\"", "client_id=\""] {
        let mut rest = js;
        while let Some(pos) = rest.find(marker) {
            rest = &rest[pos + marker.len()..];
            let id: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .collect();
            if id.len() >= 16 && !results.contains(&id) {
                results.push(id);
            }
        }
    }
    results
}

/// Проверяем, что ключ живой: с неверным client_id api-v2 отвечает 401/403.
async fn client_id_works(http: &Client, id: &str) -> bool {
    let Ok(url) = Url::parse(&format!(
        "https://api-v2.soundcloud.com/search/tracks?q=test&limit=1&client_id={id}"
    )) else {
        return false;
    };
    matches!(http.get(url).send().await, Ok(resp) if resp.status().is_success())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Живой тест — ходит в сеть. Запуск:
    /// `cargo test discover_finds_working_client_id -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn discover_finds_working_client_id() {
        let id = discover_client_id().await.expect("client_id не найден");
        println!("client_id: {id}");
        assert_eq!(id.len(), 32);
    }
}
