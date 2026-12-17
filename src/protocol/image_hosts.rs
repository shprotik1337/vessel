//! Единый строгий allowlist CDN-хостов изображений для клиента и сервера Vessel.

fn host_matches_domain(host: &str, domain: &str) -> bool {
    host == domain || host.ends_with(&format!(".{domain}"))
}

/// Проверяет, принадлежит ли хост доверенному CDN изображений (Spotify, SoundCloud,
/// Deezer, YouTube Music / Google, Яндекс Музыка, Genius).
pub fn is_allowed_image_host(host: &str) -> bool {
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    // Spotify CDN
    host_matches_domain(&host, "scdn.co")
        || host_matches_domain(&host, "spotifycdn.com")
        // SoundCloud CDN
        || host_matches_domain(&host, "sndcdn.com")
        // Deezer CDN
        || host_matches_domain(&host, "dzcdn.net")
        || host_matches_domain(&host, "deezer.com")
        // YouTube Music / Google image CDNs (строго узкие хосты)
        || host == "lh3.googleusercontent.com"
        || host == "yt3.googleusercontent.com"
        || host_matches_domain(&host, "ggpht.com")
        || host_matches_domain(&host, "ytimg.com")
        // Yandex Music avatars CDN
        || host == "avatars.yandex.net"
        || host == "avatars.mds.yandex.net"
        || host == "avatars.mds.yandex.ru"
        || host == "music-avatars.music.yandex.net"
        // VK Music image CDNs
        || host_matches_domain(&host, "userapi.com")
        || host_matches_domain(&host, "vkuserphoto.net")
        // Genius image CDNs
        || host == "images.genius.com"
        || host == "assets.genius.com"
        || host == "images.rapgenius.com"
        || host == "t2.genius.com"
}

/// Определяет сегмент провайдера для маршрутизации картинки через официальный серверный прокси.
pub fn detect_image_provider_segment(url: &str) -> Option<&'static str> {
    let parsed = url::Url::parse(url.trim()).ok()?;
    if parsed.scheme() != "https"
        || parsed.port().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return None;
    }
    let host = parsed.host_str()?.trim_end_matches('.').to_ascii_lowercase();
    if host_matches_domain(&host, "scdn.co") || host_matches_domain(&host, "spotifycdn.com") {
        Some("spotify")
    } else if host_matches_domain(&host, "dzcdn.net") || host_matches_domain(&host, "deezer.com") {
        Some("deezer")
    } else if host == "lh3.googleusercontent.com"
        || host == "yt3.googleusercontent.com"
        || host_matches_domain(&host, "ggpht.com")
        || host_matches_domain(&host, "ytimg.com")
    {
        Some("youtube_music")
    } else if host_matches_domain(&host, "sndcdn.com") {
        Some("soundcloud")
    } else if host == "avatars.yandex.net"
        || host == "avatars.mds.yandex.net"
        || host == "avatars.mds.yandex.ru"
        || host == "music-avatars.music.yandex.net"
    {
        Some("yandex_music")
    } else if host_matches_domain(&host, "userapi.com")
        || host_matches_domain(&host, "vkuserphoto.net")
    {
        Some("vk_music")
    } else {
        None
    }
}

/// Проверяет, что URL картинки является чистым http(s) URL с разрешённого медиа-CDN.
pub fn sanitize_allowed_image_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 512 || trimmed.chars().any(char::is_control) {
        return None;
    }
    let parsed = url::Url::parse(trimmed).ok()?;
    if !matches!(parsed.scheme(), "https" | "http") {
        return None;
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return None;
    }
    let host = parsed.host_str()?;
    if !is_allowed_image_host(host) {
        return None;
    }
    Some(parsed.to_string())
}

/// Проверяет, разрешён ли внешний URL картинки для загрузки клиентом (`vessel-img://` и обложки):
/// только `https://` без userinfo и порта с доверенного CDN, либо точный origin официального сервера.
pub fn is_allowed_image_url_with_official(url: &str, official_server_url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.len() > 1024 || trimmed.chars().any(char::is_control) {
        return false;
    }
    let Ok(parsed) = url::Url::parse(trimmed) else {
        return false;
    };
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return false;
    }
    let Some(host) = parsed.host_str().map(|h| h.trim_end_matches('.').to_ascii_lowercase()) else {
        return false;
    };

    if !official_server_url.trim().is_empty() {
        if let Ok(official) = url::Url::parse(official_server_url.trim()) {
            if let Some(off_host) = official
                .host_str()
                .map(|h| h.trim_end_matches('.').to_ascii_lowercase())
            {
                if parsed.scheme() == official.scheme()
                    && host == off_host
                    && parsed.port_or_known_default() == official.port_or_known_default()
                {
                    return true;
                }
            }
        }
    }

    parsed.scheme() == "https" && parsed.port().is_none() && is_allowed_image_host(&host)
}
