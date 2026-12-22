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

pub fn is_forbidden_dns_result_ip(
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

/// Максимально допустимый линейный размер растрового изображения (защита от decompression/pixel bombs).
pub const MAX_SAFE_RASTER_DIMENSION: u32 = 8_192;
/// Максимально допустимое число пикселей (32 МП ≈ 128 МиБ RGBA).
pub const MAX_SAFE_RASTER_PIXELS: u64 = 33_554_432;

fn raster_dims_ok(w: u32, h: u32) -> bool {
    w > 0
        && h > 0
        && w <= MAX_SAFE_RASTER_DIMENSION
        && h <= MAX_SAFE_RASTER_DIMENSION
        && (u64::from(w) * u64::from(h)) <= MAX_SAFE_RASTER_PIXELS
}

fn check_jpeg_dims_strict(bytes: &[u8]) -> bool {
    let mut i = 2usize;
    while i + 1 < bytes.len() {
        if bytes[i] != 0xFF {
            // До начала энтропийного потока вне маркеров не должно быть мусора
            return false;
        }
        while i < bytes.len() && bytes[i] == 0xFF {
            i += 1;
        }
        if i >= bytes.len() {
            return false;
        }
        let marker = bytes[i];
        i += 1;
        // Stuffed 0x00 или мусорный маркер до SOF отклоняем fail-closed
        if marker == 0x00 {
            return false;
        }
        // Standalone markers (SOI, EOI, RST0..7, TEM)
        if marker == 0xD8 || marker == 0xD9 || marker == 0x01 || (0xD0..=0xD7).contains(&marker) {
            continue;
        }
        if marker == 0xDA {
            // SOS достигнут без SOF — fail-closed
            return false;
        }
        if i + 2 > bytes.len() {
            return false;
        }
        let seg_len = u16::from_be_bytes([bytes[i], bytes[i + 1]]) as usize;
        if seg_len < 2 || i + seg_len > bytes.len() {
            return false;
        }
        // SOF0..SOF3, SOF5..SOF7, SOF9..SOF11, SOF13..SOF15
        let is_sof = matches!(
            marker,
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF
        );
        if is_sof {
            if seg_len < 7 {
                return false;
            }
            let h = u16::from_be_bytes([bytes[i + 3], bytes[i + 4]]) as u32;
            let w = u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]) as u32;
            return raster_dims_ok(w, h);
        }
        i += seg_len;
    }
    false
}

fn check_webp_vp8l_payload(payload: &[u8]) -> bool {
    if payload.len() < 5 || payload[0] != 0x2F {
        return false;
    }
    let bits = u32::from_le_bytes([payload[1], payload[2], payload[3], payload[4]]);
    let w = (bits & 0x3FFF) + 1;
    let h = ((bits >> 14) & 0x3FFF) + 1;
    raster_dims_ok(w, h)
}

fn check_webp_vp8_payload(payload: &[u8]) -> bool {
    if payload.len() < 10 || payload[3..6] != [0x9D, 0x01, 0x2A] {
        return false;
    }
    let w = (u16::from_le_bytes([payload[6], payload[7]]) & 0x3FFF) as u32;
    let h = (u16::from_le_bytes([payload[8], payload[9]]) & 0x3FFF) as u32;
    raster_dims_ok(w, h)
}

fn check_webp_anmf_payload(payload: &[u8]) -> bool {
    // ANMF: 16-байтовый заголовок кадра (x, y, width-1, height-1, duration, flags) + подчанки (ALPH?, VP8/VP8L).
    if payload.len() < 16 {
        return false;
    }
    let fw = 1 + u32::from_le_bytes([payload[6], payload[7], payload[8], 0]);
    let fh = 1 + u32::from_le_bytes([payload[9], payload[10], payload[11], 0]);
    if !raster_dims_ok(fw, fh) {
        return false;
    }
    let sub = &payload[16..];
    let mut sub_off = 0usize;
    let mut sub_chunks = 0usize;
    let mut found_bitstream = false;
    while sub_off + 8 <= sub.len() && sub_chunks < 16 {
        sub_chunks += 1;
        let sub_tag = &sub[sub_off..sub_off + 4];
        let sub_len = u32::from_le_bytes([
            sub[sub_off + 4],
            sub[sub_off + 5],
            sub[sub_off + 6],
            sub[sub_off + 7],
        ]) as usize;
        let sub_start = sub_off + 8;
        let Some(sub_end) = sub_start.checked_add(sub_len) else {
            return false;
        };
        if sub_end > sub.len() {
            return false;
        }
        let sub_payload = &sub[sub_start..sub_end];
        match sub_tag {
            b"VP8L" => {
                if !check_webp_vp8l_payload(sub_payload) {
                    return false;
                }
                found_bitstream = true;
            }
            b"VP8 " => {
                if !check_webp_vp8_payload(sub_payload) {
                    return false;
                }
                found_bitstream = true;
            }
            _ => {}
        }
        let padded = sub_len.saturating_add(sub_len & 1);
        let Some(next) = sub_start.checked_add(padded) else {
            return false;
        };
        if next <= sub_off {
            return false;
        }
        sub_off = next;
    }
    if sub_chunks >= 16 && sub_off + 8 <= sub.len() {
        return false;
    }
    found_bitstream
}

fn check_webp_dims_strict(bytes: &[u8]) -> bool {
    if bytes.len() < 20 {
        return false;
    }
    const MAX_WEBP_CHUNKS: usize = 512;
    // Обходим все RIFF-чанки начиная со смещения 12:
    // - JUNK/EXIF перед VP8X/VP8L/VP8 не обходят проверку;
    // - VP8X НЕ завершает проверку досрочно (поддельный 1x1 VP8X перед pixel-бомбой VP8L/VP8/ANMF будет отклонён);
    // - все кадры VP8L / VP8  / ANMF обязаны пройти проверку размеров.
    let mut off = 12usize;
    let mut chunks_checked = 0usize;
    let mut vp8x_ok = false;
    let mut found_bitstream = false;
    while off + 8 <= bytes.len() && chunks_checked < MAX_WEBP_CHUNKS {
        chunks_checked += 1;
        let tag = &bytes[off..off + 4];
        let payload_len =
            u32::from_le_bytes([bytes[off + 4], bytes[off + 5], bytes[off + 6], bytes[off + 7]])
                as usize;
        let payload_start = off + 8;
        let Some(payload_end) = payload_start.checked_add(payload_len) else {
            return false;
        };
        if payload_end > bytes.len() {
            return false;
        }
        let payload = &bytes[payload_start..payload_end];
        match tag {
            b"VP8X" => {
                if payload.len() < 10 {
                    return false;
                }
                let w = 1 + u32::from_le_bytes([payload[4], payload[5], payload[6], 0]);
                let h = 1 + u32::from_le_bytes([payload[7], payload[8], payload[9], 0]);
                if !raster_dims_ok(w, h) {
                    return false;
                }
                vp8x_ok = true;
            }
            b"VP8L" => {
                if !check_webp_vp8l_payload(payload) {
                    return false;
                }
                found_bitstream = true;
            }
            b"VP8 " => {
                if !check_webp_vp8_payload(payload) {
                    return false;
                }
                found_bitstream = true;
            }
            b"ANMF" => {
                if !vp8x_ok || !check_webp_anmf_payload(payload) {
                    return false;
                }
                found_bitstream = true;
            }
            _ => {}
        }
        let padded = payload_len.saturating_add(payload_len & 1);
        let Some(next) = payload_start.checked_add(padded) else {
            return false;
        };
        if next <= off {
            return false;
        }
        off = next;
    }
    if chunks_checked >= MAX_WEBP_CHUNKS && off + 8 <= bytes.len() {
        return false;
    }
    found_bitstream
}

fn check_ico_dims_strict(bytes: &[u8]) -> bool {
    if bytes.len() < 6 {
        return false;
    }
    let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
    if count == 0 || count > 64 {
        return false;
    }
    let dir_end = 6usize.saturating_add(count.saturating_mul(16));
    if bytes.len() < dir_end {
        return false;
    }
    for idx in 0..count {
        let off = 6 + idx * 16;
        let w = if bytes[off] == 0 { 256u32 } else { bytes[off] as u32 };
        let h = if bytes[off + 1] == 0 { 256u32 } else { bytes[off + 1] as u32 };
        if !raster_dims_ok(w, h) {
            return false;
        }
        let img_size =
            u32::from_le_bytes([bytes[off + 8], bytes[off + 9], bytes[off + 10], bytes[off + 11]])
                as usize;
        let img_off = u32::from_le_bytes([
            bytes[off + 12],
            bytes[off + 13],
            bytes[off + 14],
            bytes[off + 15],
        ]) as usize;
        let Some(img_end) = img_off.checked_add(img_size) else {
            return false;
        };
        if img_off < dir_end || img_end > bytes.len() {
            return false;
        }
        let entry = &bytes[img_off..img_end];
        // Vista+ PNG-in-ICO: обязательно проверяем IHDR вложенного PNG и совпадение с ICONDIRENTRY!
        if entry.starts_with(b"\x89PNG\r\n\x1a\n") {
            if entry.len() < 24 || &entry[12..16] != b"IHDR" {
                return false;
            }
            let pw = u32::from_be_bytes([entry[16], entry[17], entry[18], entry[19]]);
            let ph = u32::from_be_bytes([entry[20], entry[21], entry[22], entry[23]]);
            if !raster_dims_ok(pw, ph) || pw != w || ph != h {
                return false;
            }
        } else {
            // Классический BMP/DIB-in-ICO: проверяем заголовок BITMAPCOREHEADER (12)
            // или BITMAPINFOHEADER+ (>=40) и строгое соответствие ICONDIRENTRY (biHeight = 2*h).
            if entry.len() < 12 {
                return false;
            }
            let dib_size = u32::from_le_bytes([entry[0], entry[1], entry[2], entry[3]]);
            if dib_size as usize > entry.len() {
                return false;
            }
            let (dw, dh) = if dib_size == 12 {
                (
                    u16::from_le_bytes([entry[4], entry[5]]) as u32,
                    u16::from_le_bytes([entry[6], entry[7]]) as u32,
                )
            } else if dib_size >= 40 && entry.len() >= 40 {
                (
                    i32::from_le_bytes([entry[4], entry[5], entry[6], entry[7]]).unsigned_abs(),
                    i32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]).unsigned_abs(),
                )
            } else {
                return false;
            };
            if dw != w || dh != h.saturating_mul(2) || !raster_dims_ok(dw, dh) {
                return false;
            }
        }
    }
    true
}

fn check_avif_ispe_in_boxes(bytes: &[u8], depth: u8, found_valid: &mut bool) -> bool {
    if depth > 6 {
        return false;
    }
    let mut off = 0usize;
    let mut boxes_seen = 0usize;
    while off + 8 <= bytes.len() && boxes_seen < 64 {
        boxes_seen += 1;
        let raw_size =
            u32::from_be_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
                as u64;
        let box_type = &bytes[off + 4..off + 8];
        let (header_len, total_size) = if raw_size == 1 {
            if off + 16 > bytes.len() {
                return false;
            }
            let ext = u64::from_be_bytes([
                bytes[off + 8],
                bytes[off + 9],
                bytes[off + 10],
                bytes[off + 11],
                bytes[off + 12],
                bytes[off + 13],
                bytes[off + 14],
                bytes[off + 15],
            ]);
            (16usize, ext)
        } else if raw_size == 0 {
            (8usize, (bytes.len() - off) as u64)
        } else {
            (8usize, raw_size)
        };
        let Ok(total_usize) = usize::try_from(total_size) else {
            return false;
        };
        if total_usize < header_len || off.saturating_add(total_usize) > bytes.len() {
            return false;
        }
        let payload = &bytes[off + header_len..off + total_usize];
        match box_type {
            b"ispe" => {
                // FullBox: 4 байта version/flags + 4 байта width + 4 байта height
                if payload.len() < 12 {
                    return false;
                }
                let w = u32::from_be_bytes([payload[4], payload[5], payload[6], payload[7]]);
                let h = u32::from_be_bytes([payload[8], payload[9], payload[10], payload[11]]);
                if !raster_dims_ok(w, h) {
                    return false;
                }
                *found_valid = true;
            }
            b"meta" => {
                // meta — FullBox (4 байта version/flags перед дочерними боксами)
                if payload.len() < 4 {
                    return false;
                }
                if !check_avif_ispe_in_boxes(&payload[4..], depth + 1, found_valid) {
                    return false;
                }
            }
            b"iprp" | b"ipco" => {
                if !check_avif_ispe_in_boxes(payload, depth + 1, found_valid) {
                    return false;
                }
            }
            b"moov" => {
                // Анимированные последовательности (`avis` с видеодорожкой `moov -> trak -> stsd`)
                // не имеют единого `ispe` для всех кадров — отклоняем fail-closed.
                return false;
            }
            _ => {}
        }
        off += total_usize;
    }
    if boxes_seen >= 64 && off + 8 <= bytes.len() {
        return false;
    }
    true
}

fn check_avif_ftyp(bytes: &[u8]) -> Option<usize> {
    if bytes.len() < 12 || &bytes[4..8] != b"ftyp" {
        return None;
    }
    let raw_size = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as u64;
    let (header_len, total_size) = if raw_size == 1 {
        if bytes.len() < 16 {
            return None;
        }
        let ext = u64::from_be_bytes([
            bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15],
        ]);
        (16usize, ext)
    } else if raw_size == 0 {
        return None;
    } else {
        (8usize, raw_size)
    };
    let total_usize = usize::try_from(total_size).ok()?;
    if total_usize < header_len + 8 || total_usize > bytes.len() {
        return None;
    }
    let payload = &bytes[header_len..total_usize];
    let major_brand = &payload[0..4];
    let compat_bytes = &payload[8..];
    if compat_bytes.len() % 4 != 0 {
        return None;
    }
    if major_brand == b"mif1" {
        let has_avif_compat = compat_bytes
            .chunks_exact(4)
            .any(|brand| brand == b"avif" || brand == b"avis");
        if !has_avif_compat {
            return None;
        }
    } else if major_brand != b"avif" && major_brand != b"avis" {
        return None;
    }
    Some(total_usize)
}

fn check_avif_dims_strict(bytes: &[u8]) -> bool {
    let Some(_ftyp_end) = check_avif_ftyp(bytes) else {
        return false;
    };
    let mut found_valid = false;
    check_avif_ispe_in_boxes(bytes, 0, &mut found_valid) && found_valid
}

/// Единая строгая проверка магических байтов и размеров заголовков растровых изображений
/// (общая для клиента и сервера). Категорически отклоняет `text/html`, `image/svg+xml`,
/// `application/xhtml+xml`, pixel-бомбы (>8192×8192 / >32 МП) и любые не-растровые форматы.
pub fn detect_safe_raster_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() < 4 {
        return None;
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        if bytes.len() < 24 || &bytes[12..16] != b"IHDR" {
            return None;
        }
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        if !raster_dims_ok(w, h) {
            return None;
        }
        return Some("image/png");
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        if !check_jpeg_dims_strict(bytes) {
            return None;
        }
        return Some("image/jpeg");
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        if bytes.len() < 10 {
            return None;
        }
        let w = u16::from_le_bytes([bytes[6], bytes[7]]) as u32;
        let h = u16::from_le_bytes([bytes[8], bytes[9]]) as u32;
        if !raster_dims_ok(w, h) {
            return None;
        }
        return Some("image/gif");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        if !check_webp_dims_strict(bytes) {
            return None;
        }
        return Some("image/webp");
    }
    if bytes.starts_with(b"BM") {
        if bytes.len() < 26 {
            return None;
        }
        let dib_size = u32::from_le_bytes([bytes[14], bytes[15], bytes[16], bytes[17]]);
        let Some(dib_end) = 14usize.checked_add(dib_size as usize) else {
            return None;
        };
        if bytes.len() < dib_end {
            return None;
        }
        let (w, h) = if dib_size == 12 {
            (
                u16::from_le_bytes([bytes[18], bytes[19]]) as u32,
                u16::from_le_bytes([bytes[20], bytes[21]]) as u32,
            )
        } else if dib_size >= 40 && bytes.len() >= 54 {
            (
                i32::from_le_bytes([bytes[18], bytes[19], bytes[20], bytes[21]]).unsigned_abs(),
                i32::from_le_bytes([bytes[22], bytes[23], bytes[24], bytes[25]]).unsigned_abs(),
            )
        } else {
            return None;
        };
        if !raster_dims_ok(w, h) {
            return None;
        }
        return Some("image/bmp");
    }
    if bytes.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
        if !check_ico_dims_strict(bytes) {
            return None;
        }
        return Some("image/x-icon");
    }
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        if !check_avif_dims_strict(bytes) {
            return None;
        }
        return Some("image/avif");
    }
    None
}
