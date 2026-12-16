/// Проверяет, относится ли IP-адрес к запрещённым приватным/служебным сетям (защита от SSRF).
pub fn is_forbidden_ip(ip: std::net::IpAddr, allow_loopback: bool) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => {
            if v4.is_loopback() {
                return !allow_loopback;
            }
            let octets = v4.octets();
            let is_cgnat = octets[0] == 100 && (octets[1] & 0b1100_0000) == 64;
            let is_benchmark = octets[0] == 198 && (octets[1] == 18 || octets[1] == 19);
            let is_ietf_protocol = octets[0] == 192 && octets[1] == 0 && octets[2] == 0;
            let is_reserved_class_e = octets[0] >= 240;
            v4.is_private()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_multicast()
                || v4.is_unspecified()
                || v4.is_documentation()
                || octets[0] == 0
                || is_cgnat
                || is_benchmark
                || is_ietf_protocol
                || is_reserved_class_e
        }
        std::net::IpAddr::V6(v6) => {
            if let Some(mapped_v4) = v6.to_ipv4_mapped() {
                return is_forbidden_ip(std::net::IpAddr::V4(mapped_v4), allow_loopback);
            }
            if v6.is_loopback() {
                return !allow_loopback;
            }
            let segs = v6.segments();
            let seg0 = segs[0];
            // Deprecated IPv4-compatible IPv6 (::w.x.y.z)
            if segs[0..6] == [0, 0, 0, 0, 0, 0] && (segs[6] != 0 || segs[7] > 1) {
                let v4 = std::net::Ipv4Addr::new(
                    (segs[6] >> 8) as u8,
                    segs[6] as u8,
                    (segs[7] >> 8) as u8,
                    segs[7] as u8,
                );
                return is_forbidden_ip(std::net::IpAddr::V4(v4), allow_loopback);
            }
            // IPv4-translated SIIT (::ffff:0:0:0/96)
            if segs[0..4] == [0, 0, 0, 0] && segs[4] == 0xffff && segs[5] == 0 {
                return true;
            }
            // NAT64 Local-Use Prefix (64:ff9b:1::/48, RFC 8215) — всегда приватный
            if seg0 == 0x0064 && segs[1] == 0xff9b && segs[2] == 0x0001 {
                return true;
            }
            // NAT64 Well-Known Prefix (64:ff9b::/96)
            if seg0 == 0x0064 && segs[1] == 0xff9b && segs[2..6] == [0, 0, 0, 0] {
                let v4 = std::net::Ipv4Addr::new(
                    (segs[6] >> 8) as u8,
                    segs[6] as u8,
                    (segs[7] >> 8) as u8,
                    segs[7] as u8,
                );
                return is_forbidden_ip(std::net::IpAddr::V4(v4), allow_loopback);
            }
            // 6to4 (2002::/16) — встраивает IPv4 в segs[1..=2]
            if seg0 == 0x2002 {
                let v4 = std::net::Ipv4Addr::new(
                    (segs[1] >> 8) as u8,
                    segs[1] as u8,
                    (segs[2] >> 8) as u8,
                    segs[2] as u8,
                );
                return is_forbidden_ip(std::net::IpAddr::V4(v4), allow_loopback);
            }
            // Discard-Only (100::/64)
            let is_discard = segs[0..4] == [0x0100, 0, 0, 0];
            // IETF Protocol Assignments (2001::/23, включая Teredo 2001:0::/32 и Benchmarking 2001:2::/48)
            let is_ietf_protocol = seg0 == 0x2001 && (segs[1] & 0xfe00) == 0;
            let is_benchmark = seg0 == 0x2001 && segs[1] == 0x0002 && segs[2] == 0;
            let is_doc = seg0 == 0x2001 && segs[1] == 0x0db8;
            let is_unique_local = (seg0 & 0xfe00) == 0xfc00;
            let is_link_local = (seg0 & 0xffc0) == 0xfe80;
            // Deprecated Site-Local (fec0::/10)
            let is_site_local = (seg0 & 0xffc0) == 0xfec0;
            v6.is_unspecified()
                || v6.is_multicast()
                || is_unique_local
                || is_link_local
                || is_site_local
                || is_discard
                || is_ietf_protocol
                || is_benchmark
                || is_doc
        }
    }
}

static STRICT_SERVER_SSRF_MODE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Включает строгий серверный режим SSRF-проверки (`vessel-server`):
/// запрещает даже DNS-резолв доменов в диапазон `198.18.0.0/15` (который на десктопных ПК
/// используется VPN TUN-адаптерами в режиме FakeIP).
pub fn enable_strict_server_ssrf_mode() {
    STRICT_SERVER_SSRF_MODE.store(true, std::sync::atomic::Ordering::Release);
}

/// Проверяет, относится ли IPv4-адрес к диапазону VPN TUN FakeIP (`198.18.0.0/15`).
pub fn is_vpn_fake_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => {
            let octets = v4.octets();
            octets[0] == 198 && (octets[1] == 18 || octets[1] == 19)
        }
        std::net::IpAddr::V6(_) => false,
    }
}

pub(super) fn is_forbidden_dns_result_ip(
    ip: std::net::IpAddr,
    allow_loopback: bool,
    allow_vpn_fake_ip: bool,
) -> bool {
    if allow_vpn_fake_ip
        && !STRICT_SERVER_SSRF_MODE.load(std::sync::atomic::Ordering::Acquire)
        && is_vpn_fake_ip(ip)
    {
        return false;
    }
    is_forbidden_ip(ip, allow_loopback)
}

/// DNS-резолвер для `reqwest`, исключающий DNS-rebinding TOCTOU:
/// проверяет КАЖДЫЙ IP-адрес непосредственно в момент установления TCP-соединения
/// и отклоняет весь запрос, если хотя бы один адрес принадлежит запрещённой сети.
#[derive(Clone, Copy, Debug)]
pub struct PublicOnlyDnsResolver {
    allow_loopback: bool,
    allow_vpn_fake_ip: bool,
}

impl PublicOnlyDnsResolver {
    pub const fn strict() -> Self {
        Self {
            allow_loopback: false,
            allow_vpn_fake_ip: true,
        }
    }

    pub const fn server_strict() -> Self {
        Self {
            allow_loopback: false,
            allow_vpn_fake_ip: false,
        }
    }

    pub const fn new(allow_loopback: bool) -> Self {
        Self {
            allow_loopback,
            allow_vpn_fake_ip: true,
        }
    }

    pub async fn resolve_host(&self, host: &str) -> std::io::Result<Vec<std::net::SocketAddr>> {
        let lower = host.trim().trim_end_matches('.').to_ascii_lowercase();
        if lower.is_empty() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "пустой DNS-хост",
            ));
        }
        if (lower == "localhost" || lower.ends_with(".localhost")) && !self.allow_loopback {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "подключение к localhost запрещено",
            ));
        }
        if lower.ends_with(".local") || lower.ends_with(".internal") || lower.ends_with(".arpa") {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "подключение к внутренним доменам запрещено",
            ));
        }

        let clean_ip = lower.trim_start_matches('[').trim_end_matches(']');
        if let Ok(ip) = clean_ip.parse::<std::net::IpAddr>() {
            if is_forbidden_ip(ip, self.allow_loopback) {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    format!("подключение к запрещённому IP {ip} заблокировано"),
                ));
            }
            return Ok(vec![std::net::SocketAddr::new(ip, 0)]);
        }

        let resolved = tokio::net::lookup_host((lower.as_str(), 0u16)).await?;
        let mut safe = Vec::new();
        for sock in resolved {
            if is_forbidden_dns_result_ip(sock.ip(), self.allow_loopback, self.allow_vpn_fake_ip) {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    format!("хост {lower} разрешается в запрещённый IP {}", sock.ip()),
                ));
            }
            safe.push(sock);
        }
        if safe.is_empty() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::AddrNotAvailable,
                format!("DNS не вернул адресов для {lower}"),
            ));
        }
        Ok(safe)
    }
}

impl reqwest::dns::Resolve for PublicOnlyDnsResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let resolver = *self;
        let host = name.as_str().to_string();
        Box::pin(async move {
            let safe = resolver
                .resolve_host(&host)
                .await
                .map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send + Sync>)?;
            let addrs: reqwest::dns::Addrs = Box::new(safe.into_iter());
            Ok(addrs)
        })
    }
}

/// Проверяет URL на безопасность против SSRF и возвращает разрешённые публичные `SocketAddr`
/// для последующего IP-pinning (`reqwest::ClientBuilder::resolve_to_addrs`), исключая DNS-rebinding TOCTOU.
pub async fn validate_public_url_resolved(
    raw_url: &str,
    require_https: bool,
    allow_loopback: bool,
) -> anyhow::Result<(url::Url, Vec<std::net::SocketAddr>)> {
    let parsed = url::Url::parse(raw_url.trim())
        .map_err(|_| anyhow::anyhow!("некорректный URL"))?;
    let scheme = parsed.scheme();
    if require_https {
        let is_local_http = allow_loopback
            && scheme == "http"
            && matches!(
                parsed.host_str(),
                Some("127.0.0.1" | "localhost" | "[::1]" | "::1")
            );
        if scheme != "https" && !is_local_http {
            anyhow::bail!("требуется защищённое подключение HTTPS");
        }
    } else if !matches!(scheme, "http" | "https") {
        anyhow::bail!("разрешены только схемы http и https");
    }

    if !parsed.username().is_empty() || parsed.password().is_some() {
        anyhow::bail!("URL не должен содержать логин или пароль");
    }

    let Some(host) = parsed.host_str() else {
        anyhow::bail!("в URL отсутствует хост");
    };
    let lower = host.trim_end_matches('.').to_ascii_lowercase();
    if lower.is_empty() {
        anyhow::bail!("пустой хост в URL");
    }
    if (lower == "localhost" || lower.ends_with(".localhost")) && !allow_loopback {
        anyhow::bail!("подключение к localhost запрещено");
    }
    if lower.ends_with(".local") || lower.ends_with(".internal") || lower.ends_with(".arpa") {
        anyhow::bail!("подключение к внутренним доменам запрещено");
    }

    let port = parsed
        .port_or_known_default()
        .unwrap_or(if scheme == "https" { 443 } else { 80 });

    let clean_ip_host = lower.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = clean_ip_host.parse::<std::net::IpAddr>() {
        if is_forbidden_ip(ip, allow_loopback) {
            anyhow::bail!("подключение к приватным, link-local или локальным IP запрещено");
        }
        return Ok((parsed, vec![std::net::SocketAddr::new(ip, port)]));
    }

    let addrs = tokio::net::lookup_host((lower.as_str(), port))
        .await
        .map_err(|e| anyhow::anyhow!("не удалось разрешить хост {lower}: {e}"))?;
    let mut verified_addrs = Vec::new();
    for sock in addrs {
        if is_forbidden_dns_result_ip(sock.ip(), allow_loopback, true) {
            anyhow::bail!("хост {lower} разрешается в запрещённый приватный или локальный IP");
        }
        verified_addrs.push(sock);
    }
    if verified_addrs.is_empty() {
        anyhow::bail!("DNS не вернул адресов для {lower}");
    }
    Ok((parsed, verified_addrs))
}

/// Проверяет URL на безопасность против SSRF (схема, запрещённые хосты и DNS-резолв всех IP).
pub async fn validate_public_url(
    raw_url: &str,
    require_https: bool,
    allow_loopback: bool,
) -> anyhow::Result<url::Url> {
    let (parsed, _) = validate_public_url_resolved(raw_url, require_https, allow_loopback).await?;
    Ok(parsed)
}

/// Единая строгая проверка магических байтов растровых изображений (общая для клиента и сервера).
/// Категорически отклоняет `text/html`, `image/svg+xml`, `application/xhtml+xml` и любые не-растровые форматы.
pub fn detect_safe_raster_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() < 4 {
        return None;
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some("image/png");
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("image/gif");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    if bytes.starts_with(b"BM") && bytes.len() >= 14 {
        return Some("image/bmp");
    }
    if bytes.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
        return Some("image/x-icon");
    }
    if bytes.len() >= 12
        && &bytes[4..8] == b"ftyp"
        && (&bytes[8..12] == b"avif" || &bytes[8..12] == b"avis" || &bytes[8..12] == b"mif1")
    {
        return Some("image/avif");
    }
    None
}
