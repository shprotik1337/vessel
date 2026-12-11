use std::{fs, path::PathBuf};

use anyhow::{Context, Result};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub config_file: PathBuf,
    pub database_file: PathBuf,
    pub secrets_file: PathBuf,
    pub control_endpoint_file: PathBuf,
}

impl AppPaths {
    pub fn discover() -> Result<Self> {
        let dirs = ProjectDirs::from("dev", "vessel", "vessel")
            .context("Не удалось определить каталог данных пользователя")?;
        Ok(Self::from_roots(
            dirs.config_dir().to_path_buf(),
            dirs.data_dir().to_path_buf(),
            dirs.cache_dir().to_path_buf(),
        ))
    }

    pub fn from_roots(config_dir: PathBuf, data_dir: PathBuf, cache_dir: PathBuf) -> Self {
        Self {
            config_file: config_dir.join("config.toml"),
            database_file: data_dir.join("library.sqlite3"),
            secrets_file: data_dir.join("secrets.json"),
            control_endpoint_file: data_dir.join("control.json"),
            config_dir,
            data_dir,
            cache_dir,
        }
    }

    pub fn ensure(&self) -> Result<()> {
        for path in [&self.config_dir, &self.data_dir, &self.cache_dir] {
            fs::create_dir_all(path)
                .with_context(|| format!("Не удалось создать {}", path.display()))?;
        }
        Ok(())
    }

    /// Корень каталогов пользователей. Лежит отдельно от кода и cache,
    /// чтобы всю папку Users можно было скопировать на другой компьютер.
    pub fn users_dir(&self) -> PathBuf {
        self.data_dir.join("Users")
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct HotkeyBindings {
    pub play_pause: String,
    pub next: String,
    pub previous: String,
    pub volume_up: String,
    pub volume_down: String,
}

pub const OFFICIAL_SERVER_ID: &str = "official";
pub const OFFICIAL_SERVER_NAME: &str = "Vessel Server";
pub const OFFICIAL_SERVER_URL: &str = match option_env!("VESSEL_OFFICIAL_SERVER_URL") {
    Some(url) => url,
    None => "",
};
pub const OFFICIAL_SERVER_URL_PL: &str = match option_env!("VESSEL_OFFICIAL_SERVER_URL_PL") {
    Some(url) => url,
    None => "",
};
pub const OFFICIAL_SERVER_URL_EU: &str = match option_env!("VESSEL_OFFICIAL_SERVER_URL_EU") {
    Some(url) => url,
    None => "",
};
pub const OFFICIAL_SERVERS: &[&str] = &[
    OFFICIAL_SERVER_URL,
    OFFICIAL_SERVER_URL_PL,
    OFFICIAL_SERVER_URL_EU,
];
/// Публичный Ed25519-ключ подписи официальных релизов (`SHA256SUMS.txt.sig`).
/// Приватный ключ хранится только в GitHub Actions Secrets (`VESSEL_RELEASE_SIGNING_KEY`).
pub const RELEASE_SIGNING_PUBLIC_KEY_HEX: &str =
    match option_env!("VESSEL_RELEASE_SIGNING_PUBLIC_KEY") {
        Some(pk) => pk,
        None => "2be325520c38f904770c87ca0cb5fefbb33fa789bf9fd4449e3920bb3c4990c3",
    };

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

fn is_forbidden_dns_result_ip(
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

/// Проверяет SHA-256 файла по ожидаемому hex-дайджесту (защита от подмены встроенных бинарников, например ffmpeg.exe).
pub fn verify_file_sha256(path: &std::path::Path, expected_hex: &str) -> bool {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buf[..n]),
            Err(_) => return false,
        }
    }
    let actual = hex::encode(hasher.finalize());
    actual.eq_ignore_ascii_case(expected_hex.trim())
}

/// Проверяет Ed25519-подпись манифеста релиза (`SHA256SUMS.txt` + `SHA256SUMS.txt.sig`).
pub fn verify_release_manifest_signature(manifest: &[u8], signature_hex: &str) -> bool {
    verify_ed25519_with_hex_key(RELEASE_SIGNING_PUBLIC_KEY_HEX, manifest, signature_hex)
}

pub fn verify_ed25519_with_hex_key(
    public_key_hex: &str,
    message: &[u8],
    signature_hex: &str,
) -> bool {
    use ed25519_dalek::{Signature, Verifier, VerifyingKey};
    let Ok(pk_vec) = hex::decode(public_key_hex.trim()) else {
        return false;
    };
    let Ok(pk_arr): Result<[u8; 32], _> = pk_vec.try_into() else {
        return false;
    };
    let Ok(sig_vec) = hex::decode(signature_hex.trim()) else {
        return false;
    };
    let Ok(sig_arr): Result<[u8; 64], _> = sig_vec.try_into() else {
        return false;
    };
    let Ok(vk) = VerifyingKey::from_bytes(&pk_arr) else {
        return false;
    };
    let sig = Signature::from_bytes(&sig_arr);
    vk.verify(message, &sig).is_ok()
}

const OFFICIAL_HEALTH_CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(30);
const OFFICIAL_ALL_FAILED_COOLDOWN: std::time::Duration = std::time::Duration::from_secs(5);
const OFFICIAL_FAILED_SERVER_COOLDOWN: std::time::Duration = std::time::Duration::from_secs(60);
const OFFICIAL_PROBE_CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(2500);
const OFFICIAL_PROBE_TOTAL_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(4500);
const OFFICIAL_PRIMARY_GRACE_WINDOW: std::time::Duration = std::time::Duration::from_millis(750);

static ACTIVE_SERVER_INDEX: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

#[derive(Default)]
struct OfficialServerHealthState {
    last_verified_at: Option<std::time::Instant>,
    last_probe_failed_at: Option<std::time::Instant>,
    failed_until: std::collections::HashMap<usize, std::time::Instant>,
}

static OFFICIAL_HEALTH_STATE: std::sync::OnceLock<std::sync::Mutex<OfficialServerHealthState>> =
    std::sync::OnceLock::new();
static OFFICIAL_PROBE_LOCK: std::sync::OnceLock<tokio::sync::Mutex<()>> =
    std::sync::OnceLock::new();
static OFFICIAL_PROBE_CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
static OFFICIAL_ENTRIES: std::sync::OnceLock<Vec<(usize, &'static str)>> =
    std::sync::OnceLock::new();

fn health_state() -> &'static std::sync::Mutex<OfficialServerHealthState> {
    OFFICIAL_HEALTH_STATE.get_or_init(|| std::sync::Mutex::new(OfficialServerHealthState::default()))
}

fn probe_lock() -> &'static tokio::sync::Mutex<()> {
    OFFICIAL_PROBE_LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

fn probe_http_client() -> Option<&'static reqwest::Client> {
    if let Some(client) = OFFICIAL_PROBE_CLIENT.get() {
        return Some(client);
    }
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .dns_resolver(std::sync::Arc::new(PublicOnlyDnsResolver::new(cfg!(any(
            test,
            debug_assertions
        )))))
        .connect_timeout(OFFICIAL_PROBE_CONNECT_TIMEOUT)
        .timeout(OFFICIAL_PROBE_TOTAL_TIMEOUT)
        .build()
        .ok()?;
    Some(OFFICIAL_PROBE_CLIENT.get_or_init(|| client))
}

/// Нормализует базовый URL сервера: убирает пробелы, хвостовые `/` и случайный суффикс `/api/v1`.
pub fn normalize_server_url(raw: &str) -> &str {
    let trimmed = raw.trim().trim_end_matches('/');
    trimmed
        .strip_suffix(crate::protocol::API_PREFIX)
        .unwrap_or(trimmed)
        .trim_end_matches('/')
}

fn collect_unique_entries<'a>(raw_urls: &[&'a str]) -> Vec<(usize, &'a str)> {
    let mut out: Vec<(usize, &'a str)> = Vec::new();
    for (idx, &raw) in raw_urls.iter().enumerate() {
        let normalized = normalize_server_url(raw);
        if normalized.is_empty() {
            continue;
        }
        if out
            .iter()
            .any(|(_, existing)| existing.eq_ignore_ascii_case(normalized))
        {
            continue;
        }
        out.push((idx, normalized));
    }
    out
}

fn official_server_entries() -> &'static [(usize, &'static str)] {
    OFFICIAL_ENTRIES
        .get_or_init(|| collect_unique_entries(OFFICIAL_SERVERS))
        .as_slice()
}

/// Список всех уникальных непустых официальных URL (основной + резервные PL/EU).
pub fn official_server_urls() -> Vec<&'static str> {
    official_server_entries()
        .iter()
        .map(|(_, url)| *url)
        .collect()
}

pub fn has_official_servers() -> bool {
    !official_server_entries().is_empty()
}

pub fn has_official_server_fallback() -> bool {
    official_server_entries().len() > 1
}

pub fn primary_official_server_url() -> &'static str {
    official_server_entries()
        .first()
        .map(|(_, url)| *url)
        .unwrap_or("")
}

pub fn is_official_server_url(url: &str) -> bool {
    let normalized = normalize_server_url(url);
    if normalized.is_empty() {
        return false;
    }
    official_server_entries()
        .iter()
        .any(|(_, candidate)| candidate.eq_ignore_ascii_case(normalized))
}

pub fn active_official_server_index() -> usize {
    ACTIVE_SERVER_INDEX.load(std::sync::atomic::Ordering::Acquire)
}

pub fn active_official_server_url() -> &'static str {
    let idx = active_official_server_index();
    if let Some((_, url)) = official_server_entries().iter().find(|(i, _)| *i == idx) {
        return url;
    }
    if let Some(&raw) = OFFICIAL_SERVERS.get(idx) {
        let normalized = normalize_server_url(raw);
        if !normalized.is_empty() {
            return normalized;
        }
    }
    primary_official_server_url()
}

/// Возвращает актуальный URL для официального сервера (`id == "official"`):
/// при наличии вшитых официальных серверов всегда берёт активный (с учётом EU-failover),
/// и только в dev-сборках без `VESSEL_OFFICIAL_SERVER_URL*` падает на URL из `config.toml`.
pub fn resolve_official_server_url(configured_url: &str) -> String {
    let active = active_official_server_url();
    if !active.is_empty() {
        active.to_string()
    } else {
        normalize_server_url(configured_url).to_string()
    }
}

pub fn set_active_official_server_index(idx: usize) {
    if idx < OFFICIAL_SERVERS.len() {
        ACTIVE_SERVER_INDEX.store(idx, std::sync::atomic::Ordering::Release);
        if let Ok(mut state) = health_state().lock() {
            state.last_verified_at = None;
        }
    }
}

/// Отмечает успешный ответ официального сервера, продлевая TTL кэша health-пробы.
pub fn mark_official_server_healthy(url: &str) {
    let normalized = normalize_server_url(url);
    if normalized.is_empty() {
        return;
    }
    let Some((idx, _)) = official_server_entries()
        .iter()
        .find(|(_, candidate)| candidate.eq_ignore_ascii_case(normalized))
        .copied()
    else {
        return;
    };
    let now = std::time::Instant::now();
    if let Ok(mut state) = health_state().lock() {
        state.failed_until.remove(&idx);
        state.last_probe_failed_at = None;
        if active_official_server_index() == idx {
            state.last_verified_at = Some(now);
        }
    }
}

async fn probe_official_health(client: &reqwest::Client, base_url: &str) -> bool {
    let url = format!("{}/api/v1/health", normalize_server_url(base_url));
    let Ok(resp) = client.get(&url).send().await else {
        return false;
    };
    if !resp.status().is_success() {
        return false;
    }
    let Some(bytes) =
        crate::provider::download::read_response_bytes_capped(resp, 16 * 1024).await
    else {
        return false;
    };
    let Ok(body) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return false;
    };
    body.get("ok").and_then(|v| v.as_bool()).unwrap_or(false)
}

async fn wait_until_optional(deadline: Option<tokio::time::Instant>) {
    match deadline {
        Some(dl) => tokio::time::sleep_until(dl).await,
        None => std::future::pending().await,
    }
}

/// Параллельно проверяет кандидатов с небольшим grace-окном для `preferred_idx`:
/// - если `preferred_idx` ответил `ok` — возвращаем его мгновенно;
/// - если `preferred_idx` быстро упал (TCP RST / connection refused) — сразу возвращаем первый здоровый резерв;
/// - если `preferred_idx` «висит» (DPI/blackhole drop), а резерв уже ответил `ok` — ждём не дольше `grace_window` и переключаемся на резерв.
async fn select_best_candidate_with_probe<'a, F, Fut>(
    candidates: &[(usize, &'a str)],
    preferred_idx: usize,
    grace_window: std::time::Duration,
    probe: F,
) -> Option<(usize, &'a str)>
where
    F: Fn(&'a str) -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    use futures_util::stream::{FuturesUnordered, StreamExt};

    if candidates.is_empty() {
        return None;
    }
    if candidates.len() == 1 {
        let (idx, url) = candidates[0];
        return if probe(url).await {
            Some((idx, url))
        } else {
            None
        };
    }

    let mut in_flight = FuturesUnordered::new();
    for &(idx, url) in candidates {
        let fut = probe(url);
        in_flight.push(async move { (idx, url, fut.await) });
    }

    let mut preferred_pending = candidates.iter().any(|(idx, _)| *idx == preferred_idx);
    let mut fallback_winner: Option<(usize, &'a str)> = None;
    let mut grace_deadline: Option<tokio::time::Instant> = None;

    loop {
        tokio::select! {
            biased;
            maybe = in_flight.next() => {
                let Some((idx, url, ok)) = maybe else {
                    return fallback_winner;
                };
                if idx == preferred_idx {
                    preferred_pending = false;
                    if ok {
                        return Some((idx, url));
                    }
                    if fallback_winner.is_some() {
                        return fallback_winner;
                    }
                } else if ok {
                    if !preferred_pending {
                        return Some((idx, url));
                    }
                    if fallback_winner.is_none() {
                        fallback_winner = Some((idx, url));
                        grace_deadline = Some(tokio::time::Instant::now() + grace_window);
                    }
                }
            }
            _ = wait_until_optional(grace_deadline), if grace_deadline.is_some() => {
                return fallback_winner;
            }
        }
    }
}

fn has_fresh_health_cache(now: std::time::Instant) -> bool {
    let Ok(state) = health_state().lock() else {
        return false;
    };
    if let Some(verified) = state.last_verified_at {
        if now.duration_since(verified) < OFFICIAL_HEALTH_CACHE_TTL {
            return true;
        }
    }
    if let Some(failed) = state.last_probe_failed_at {
        if now.duration_since(failed) < OFFICIAL_ALL_FAILED_COOLDOWN {
            return true;
        }
    }
    false
}

pub async fn resolve_best_official_server_url() -> &'static str {
    let entries = official_server_entries();
    if entries.is_empty() {
        return "";
    }
    if entries.len() == 1 {
        let (idx, url) = entries[0];
        ACTIVE_SERVER_INDEX.store(idx, std::sync::atomic::Ordering::Release);
        return url;
    }

    let now = std::time::Instant::now();
    if has_fresh_health_cache(now) {
        return active_official_server_url();
    }

    let _guard = probe_lock().lock().await;
    let now = std::time::Instant::now();
    if has_fresh_health_cache(now) {
        return active_official_server_url();
    }

    let current_url = active_official_server_url();
    let current_idx = active_official_server_index();
    let preferred_idx = {
        let state = health_state().lock().ok();
        let in_cooldown = |idx: usize| -> bool {
            state
                .as_ref()
                .and_then(|s| s.failed_until.get(&idx))
                .is_some_and(|until| *until > now)
        };
        if entries.iter().any(|(i, _)| *i == current_idx) && !in_cooldown(current_idx) {
            current_idx
        } else {
            entries
                .iter()
                .find(|(i, _)| !in_cooldown(*i))
                .map(|(i, _)| *i)
                .unwrap_or(entries[0].0)
        }
    };

    let Some(http) = probe_http_client() else {
        return current_url;
    };

    if let Some((winner_idx, winner_url)) = select_best_candidate_with_probe(
        entries,
        preferred_idx,
        OFFICIAL_PRIMARY_GRACE_WINDOW,
        |url| probe_official_health(http, url),
    )
    .await
    {
        let finished_at = std::time::Instant::now();
        ACTIVE_SERVER_INDEX.store(winner_idx, std::sync::atomic::Ordering::Release);
        if let Ok(mut state) = health_state().lock() {
            state.last_verified_at = Some(finished_at);
            state.last_probe_failed_at = None;
            state.failed_until.remove(&winner_idx);
            if winner_idx != preferred_idx {
                state
                    .failed_until
                    .insert(preferred_idx, finished_at + OFFICIAL_FAILED_SERVER_COOLDOWN);
            }
        }
        if !winner_url.eq_ignore_ascii_case(current_url) {
            crate::dlog!(
                "[server] switched active official server: {} -> {}",
                current_url,
                winner_url
            );
        }
        return winner_url;
    }

    if let Ok(mut state) = health_state().lock() {
        state.last_verified_at = None;
        state.last_probe_failed_at = Some(std::time::Instant::now());
    }
    current_url
}

/// Переключает активный официальный сервер после сетевого сбоя `failed_url`.
/// Возвращает `Some(new_url)`, если удалось найти живой резервный сервер (или соседний
/// конкурентный запрос уже переключил клиент на другой URL).
pub async fn failover_official_server_url(failed_url: &str) -> Option<&'static str> {
    let entries = official_server_entries();
    if entries.len() < 2 {
        return None;
    }

    let failed_norm = normalize_server_url(failed_url);
    let failed_idx = entries
        .iter()
        .find(|(_, url)| url.eq_ignore_ascii_case(failed_norm))
        .map(|(idx, _)| *idx)?;

    // Быстрый путь: другой параллельный запрос уже успел переключить сервер.
    let current_now = active_official_server_url();
    if active_official_server_index() != failed_idx
        && !current_now.is_empty()
        && !current_now.eq_ignore_ascii_case(failed_norm)
    {
        return Some(current_now);
    }

    let _guard = probe_lock().lock().await;
    let current_after_lock = active_official_server_url();
    if active_official_server_index() != failed_idx
        && !current_after_lock.is_empty()
        && !current_after_lock.eq_ignore_ascii_case(failed_norm)
    {
        return Some(current_after_lock);
    }

    let now = std::time::Instant::now();
    if let Ok(mut state) = health_state().lock() {
        state
            .failed_until
            .insert(failed_idx, now + OFFICIAL_FAILED_SERVER_COOLDOWN);
        state.last_verified_at = None;
    }

    let alternatives: Vec<(usize, &'static str)> = entries
        .iter()
        .copied()
        .filter(|(idx, _)| *idx != failed_idx)
        .collect();
    let preferred_alt = alternatives.first().map(|(i, _)| *i)?;

    let http = probe_http_client()?;
    if let Some((winner_idx, winner_url)) = select_best_candidate_with_probe(
        &alternatives,
        preferred_alt,
        OFFICIAL_PRIMARY_GRACE_WINDOW,
        |url| probe_official_health(http, url),
    )
    .await
    {
        let finished_at = std::time::Instant::now();
        ACTIVE_SERVER_INDEX.store(winner_idx, std::sync::atomic::Ordering::Release);
        if let Ok(mut state) = health_state().lock() {
            state.last_verified_at = Some(finished_at);
            state.last_probe_failed_at = None;
            state.failed_until.remove(&winner_idx);
        }
        crate::dlog!(
            "[server] runtime failover: {} -> {}",
            failed_norm,
            winner_url
        );
        return Some(winner_url);
    }

    if let Ok(mut state) = health_state().lock() {
        state.last_probe_failed_at = Some(std::time::Instant::now());
    }
    None
}

/// Экземпляр Vessel Server (не тип! тип всегда Vessel Server, это конфиг
/// подключения): id — стабильный ключ в provider_routing и в SecretStore
/// (`vessel-server:<id>`), url — базовый адрес API.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct VesselServerConfig {
    pub id: String,
    pub name: String,
    pub url: String,
}

impl Default for HotkeyBindings {
    fn default() -> Self {
        Self {
            play_pause: "Ctrl+Alt+Space".to_string(),
            next: "Ctrl+Alt+Right".to_string(),
            previous: "Ctrl+Alt+Left".to_string(),
            volume_up: "Ctrl+Alt+Up".to_string(),
            volume_down: "Ctrl+Alt+Down".to_string(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct AppConfig {
    pub theme: String,
    pub language: String,
    pub audio_output: Option<String>,
    pub volume_percent: u8,
    pub cover_cache_mb: u16,
    pub search_debounce_ms: u64,
    pub frame_limit: u16,
    pub onboarding_completed: bool,
    pub soundcloud_enabled: bool,
    pub yandex_enabled: bool,
    pub deezer_enabled: bool,
    pub spotify_enabled: bool,
    pub youtube_music_enabled: bool,
    pub soundcloud_client_id_override: Option<String>,
    pub global_hotkeys_enabled: bool,
    pub hotkeys: HotkeyBindings,
    pub keybindings_notice_seen: bool,
    #[serde(default)]
    pub download_dir: Option<String>,
    #[serde(default)]
    pub track_cache_dir: Option<String>,
    #[serde(default)]
    pub spotify_proxy: Option<String>,
    #[serde(default = "default_history_limit")]
    pub history_limit: usize,
    #[serde(default)]
    pub users_dir_override: Option<String>,
    #[serde(default)]
    pub auto_login_user: Option<String>,
    #[serde(default)]
    pub wave_source: Option<String>,
    #[serde(default)]
    pub wave_providers: Option<String>,
    #[serde(default)]
    pub recommendation_providers: Option<String>,
    #[serde(default)]
    pub youtube_potoken_provider: Option<String>,
    /// Источник аудио для Spotify-треков: "youtube_music" | "deezer".
    /// None = авто (цепочка Deezer → YouTube Music).
    #[serde(default)]
    pub spotify_playback_source: Option<String>,
    /// Экземпляры Vessel Server, к которым может обращаться клиент.
    #[serde(default)]
    pub vessel_servers: Vec<VesselServerConfig>,
    /// Маршрутизация «провайдер → где обрабатывать»: ключ — сегмент
    /// провайдера (`spotify`, `youtube_music`, …), значение — `local` или
    /// `server:<id>` из `vessel_servers`.
    #[serde(default)]
    pub provider_routing: std::collections::BTreeMap<String, String>,
    /// Discord Rich Presence (RPC) статус
    #[serde(default = "default_discord_rpc")]
    pub discord_rpc: bool,
    #[serde(default)]
    pub discord_rpc_client_id: Option<String>,
    /// Параметры отображения Discord Rich Presence
    #[serde(default)]
    pub discord_rpc_settings: DiscordRpcSettings,
    /// Учитывать треки из плейлистов в рекомендациях и персональных миксах
    #[serde(default = "default_include_playlists_in_recommendations")]
    pub include_playlists_in_recommendations: bool,
    /// Список ID плейлистов, исключённых из анализа музыкального вкуса
    #[serde(default)]
    pub excluded_recommendation_playlist_ids: Vec<String>,
    /// Автоматическое фоновое сохранение воспроизводимых треков в локальный кэш
    #[serde(default = "default_auto_cache")]
    pub auto_cache: bool,
    /// Автоматический кросс-платформенный поиск (YouTube Music -> Deezer -> SoundCloud) при недоступности трека
    #[serde(default = "default_auto_fallback")]
    pub auto_fallback: bool,
    /// Кастомная конфигурация темы (шрифты, цвета, положение панелей, обои)
    #[serde(default)]
    pub customization: Option<serde_json::Value>,
    /// Пользовательские сохраненные пресеты тем (слоты 1..3)
    #[serde(default)]
    pub user_presets: Option<serde_json::Value>,
}

fn default_auto_fallback() -> bool {
    true
}

fn default_auto_cache() -> bool {
    true
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DiscordStatusFormat {
    Artist,
    Title,
    ArtistTitle,
    TitleArtist,
    #[default]
    #[serde(alias = "custom")]
    App,
}

#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(default)]
pub struct DiscordRpcSettings {
    pub status_format: DiscordStatusFormat,
    pub show_time: bool,
    pub show_artwork: bool,
    pub custom_artwork_url: String,
    pub show_small_icon: bool,
    pub show_paused: bool,
    pub show_room: bool,
    pub show_download_button: bool,
}

impl Default for DiscordRpcSettings {
    fn default() -> Self {
        Self {
            status_format: DiscordStatusFormat::App,
            show_time: true,
            show_artwork: true,
            custom_artwork_url: String::new(),
            show_small_icon: true,
            show_paused: true,
            show_room: true,
            show_download_button: true,
        }
    }
}

fn default_discord_rpc() -> bool {
    true
}

fn default_include_playlists_in_recommendations() -> bool {
    true
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: "amoled".to_string(),
            language: "ru".to_string(),
            audio_output: None,
            volume_percent: 75,
            cover_cache_mb: 96,
            search_debounce_ms: 280,
            frame_limit: 30,
            onboarding_completed: false,
            soundcloud_enabled: true,
            yandex_enabled: true,
            deezer_enabled: true,
            spotify_enabled: true,
            youtube_music_enabled: true,
            soundcloud_client_id_override: None,
            global_hotkeys_enabled: false,
            hotkeys: HotkeyBindings::default(),
            keybindings_notice_seen: false,
            download_dir: None,
            track_cache_dir: None,
            spotify_proxy: None,
            history_limit: 2000,
            users_dir_override: None,
            auto_login_user: None,
            wave_source: None,
            wave_providers: None,
            recommendation_providers: None,
            youtube_potoken_provider: None,
            spotify_playback_source: None,
            vessel_servers: if !has_official_servers() {
                Vec::new()
            } else {
                vec![VesselServerConfig {
                    id: OFFICIAL_SERVER_ID.to_string(),
                    name: OFFICIAL_SERVER_NAME.to_string(),
                    url: primary_official_server_url().to_string(),
                }]
            },
            provider_routing: if !has_official_servers() {
                std::collections::BTreeMap::new()
            } else {
                let mut map = std::collections::BTreeMap::new();
                map.insert(
                    "soundcloud".to_string(),
                    format!("server:{OFFICIAL_SERVER_ID}"),
                );
                map.insert("deezer".to_string(), format!("server:{OFFICIAL_SERVER_ID}"));
                map.insert(
                    "yandex_music".to_string(),
                    format!("server:{OFFICIAL_SERVER_ID}"),
                );
                map.insert(
                    "spotify".to_string(),
                    format!("server:{OFFICIAL_SERVER_ID}"),
                );
                map.insert(
                    "youtube_music".to_string(),
                    format!("server:{OFFICIAL_SERVER_ID}"),
                );
                map.insert(
                    "lyrics".to_string(),
                    format!("server:{OFFICIAL_SERVER_ID}"),
                );
                map
            },
            discord_rpc: true,
            discord_rpc_client_id: None,
            discord_rpc_settings: DiscordRpcSettings::default(),
            include_playlists_in_recommendations: true,
            excluded_recommendation_playlist_ids: Vec::new(),
            auto_cache: true,
            auto_fallback: true,
            customization: None,
            user_presets: None,
        }
    }
}

impl AppConfig {
    pub fn load(paths: &AppPaths) -> Result<Self> {
        if !paths.config_file.exists() {
            return Ok(Self::default());
        }
        let source = fs::read_to_string(&paths.config_file)
            .with_context(|| format!("Не удалось прочитать {}", paths.config_file.display()))?;
        toml::from_str(&source).context("Настройки повреждены")
    }

    pub fn save(&self, paths: &AppPaths) -> Result<()> {
        paths.ensure()?;
        let mut clean = self.clone();
        clean.customization = clean.customization.take().and_then(sanitize_json_for_toml);
        clean.user_presets = clean.user_presets.take().and_then(sanitize_json_for_toml);
        let source = toml::to_string_pretty(&clean).context("Не удалось собрать настройки")?;
        let tmp_path = paths.config_file.with_extension("toml.tmp");
        fs::write(&tmp_path, &source)
            .with_context(|| format!("Не удалось записать {}", tmp_path.display()))?;
        if fs::rename(&tmp_path, &paths.config_file).is_err() {
            let _ = fs::remove_file(&tmp_path);
            fs::write(&paths.config_file, source)
                .with_context(|| format!("Не удалось сохранить {}", paths.config_file.display()))?;
        }
        Ok(())
    }

    pub fn normalized(mut self) -> Self {
        self.customization = self.customization.take().and_then(sanitize_json_for_toml);
        self.user_presets = self.user_presets.take().and_then(sanitize_json_for_toml);
        // юзер может вписать 9000 fps, но железо не обязано участвовать в этом перформансе 🤡
        self.volume_percent = self.volume_percent.min(100);
        self.cover_cache_mb = self.cover_cache_mb.clamp(16, 1024);
        self.search_debounce_ms = self.search_debounce_ms.clamp(100, 2_000);
        self.frame_limit = self.frame_limit.clamp(10, 60);
        self.soundcloud_client_id_override = self
            .soundcloud_client_id_override
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        self.history_limit = self.history_limit.clamp(500, 10_000);

        // Строго official-only режим: сторонние/custom серверы и ручной `"local"` роутинг вырезаются.
        self.vessel_servers
            .retain(|s| s.id == OFFICIAL_SERVER_ID);
        let default_official = active_official_server_url();
        if !default_official.is_empty() {
            if let Some(official) = self
                .vessel_servers
                .iter_mut()
                .find(|s| s.id == OFFICIAL_SERVER_ID)
            {
                let norm = normalize_server_url(&official.url);
                if !is_official_server_url(norm) {
                    official.url = default_official.to_string();
                } else if official.url != norm {
                    official.url = norm.to_string();
                }
                official.name = OFFICIAL_SERVER_NAME.to_string();
            } else {
                self.vessel_servers.push(VesselServerConfig {
                    id: OFFICIAL_SERVER_ID.to_string(),
                    name: OFFICIAL_SERVER_NAME.to_string(),
                    url: default_official.to_string(),
                });
            }
            let official_target = format!("server:{OFFICIAL_SERVER_ID}");
            self.provider_routing.clear();
            for key in [
                "soundcloud",
                "deezer",
                "yandex_music",
                "spotify",
                "youtube_music",
                "lyrics",
            ] {
                self.provider_routing
                    .insert(key.to_string(), official_target.clone());
            }
        } else {
            self.vessel_servers.clear();
            self.provider_routing.clear();
        }
        // В клиентском server-only режиме обнуляем серверные overrides и восстанавливаем все 5 платформ,
        // если в старом config.toml от v1.8.3 остались *_enabled = false после выхода из аккаунта.
        #[cfg(not(feature = "server-providers"))]
        {
            self.soundcloud_enabled = true;
            self.yandex_enabled = true;
            self.deezer_enabled = true;
            self.spotify_enabled = true;
            self.youtube_music_enabled = true;
            self.spotify_proxy = None;
            self.youtube_potoken_provider = None;
        }
        self
    }
}

fn default_history_limit() -> usize {
    2000
}

/// Удаляет `null`-значения из произвольного JSON перед сериализацией в TOML,
/// так как формат TOML не поддерживает тип `null`.
pub fn sanitize_json_for_toml(value: serde_json::Value) -> Option<serde_json::Value> {
    match value {
        serde_json::Value::Null => None,
        serde_json::Value::Array(items) => {
            let cleaned: Vec<serde_json::Value> = items
                .into_iter()
                .filter_map(sanitize_json_for_toml)
                .collect();
            Some(serde_json::Value::Array(cleaned))
        }
        serde_json::Value::Object(map) => {
            let mut cleaned = serde_json::Map::new();
            for (k, v) in map {
                if let Some(clean_v) = sanitize_json_for_toml(v) {
                    cleaned.insert(k, clean_v);
                }
            }
            Some(serde_json::Value::Object(cleaned))
        }
        other => Some(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_roundtrip_preserves_values() {
        let temp = tempfile::tempdir().unwrap();
        let paths = AppPaths::from_roots(
            temp.path().join("config"),
            temp.path().join("data"),
            temp.path().join("cache"),
        );
        let config = AppConfig {
            volume_percent: 42,
            onboarding_completed: true,
            ..AppConfig::default()
        };
        config.save(&paths).unwrap();
        let loaded = AppConfig::load(&paths).unwrap();
        assert_eq!(loaded.volume_percent, 42);
        assert!(loaded.onboarding_completed);
    }

    #[test]
    fn unsafe_config_values_are_clamped() {
        let config = AppConfig {
            volume_percent: 255,
            frame_limit: 500,
            search_debounce_ms: 1,
            ..AppConfig::default()
        }
        .normalized();
        assert_eq!(config.volume_percent, 100);
        assert_eq!(config.frame_limit, 60);
        assert_eq!(config.search_debounce_ms, 100);
    }

    #[test]
    fn hotkey_bindings_roundtrip_and_have_cross_platform_defaults() {
        let temp = tempfile::tempdir().unwrap();
        let paths = AppPaths::from_roots(
            temp.path().join("config"),
            temp.path().join("data"),
            temp.path().join("cache"),
        );
        let mut config = AppConfig {
            global_hotkeys_enabled: true,
            ..AppConfig::default()
        };
        config.hotkeys.play_pause = "Ctrl+Alt+P".to_string();
        config.save(&paths).unwrap();
        let loaded = AppConfig::load(&paths).unwrap();
        assert!(loaded.global_hotkeys_enabled);
        assert_eq!(loaded.hotkeys.play_pause, "Ctrl+Alt+P");
        assert!(!loaded.hotkeys.next.trim().is_empty());
    }

    #[test]
    fn discord_rpc_gif_persists_even_with_nulls_and_nested_tables_in_customization() {
        let temp = tempfile::tempdir().unwrap();
        let paths = AppPaths::from_roots(
            temp.path().join("config"),
            temp.path().join("data"),
            temp.path().join("cache"),
        );
        let gif_url = "https://media.tenor.com/8m06EkG3MXMAAAAj/hello-starfire.gif";
        let config = AppConfig {
            discord_rpc: true,
            discord_rpc_settings: DiscordRpcSettings {
                custom_artwork_url: gif_url.to_string(),
                show_paused: false,
                ..DiscordRpcSettings::default()
            },
            customization: Some(serde_json::json!({
                "a_nested_first": { "flag": true, "empty": null },
                "borderRadius": "round",
                "theme": {
                    "appBgColor": "#000000",
                    "wallpaperData": null,
                    "customTrackArt": null
                },
                "z_scalar_after_table": 42
            })),
            user_presets: Some(serde_json::json!([
                {
                    "id": "preset-1",
                    "name": "Dark",
                    "wallpaperData": null,
                    "customTrackArt": null
                }
            ])),
            ..AppConfig::default()
        };
        config.save(&paths).unwrap();
        let loaded = AppConfig::load(&paths).unwrap();
        assert_eq!(loaded.discord_rpc_settings.custom_artwork_url, gif_url);
        assert!(!loaded.discord_rpc_settings.show_paused);
        assert!(loaded.customization.is_some());
    }

    #[test]
    fn normalize_and_deduplicate_official_urls() {
        assert_eq!(
            normalize_server_url("  https://eu.vessel.test:7700/  "),
            "https://eu.vessel.test:7700"
        );
        assert_eq!(
            normalize_server_url("https://eu.vessel.test:7700/api/v1/"),
            "https://eu.vessel.test:7700"
        );
        assert_eq!(normalize_server_url("   "), "");

        let entries = collect_unique_entries(&[
            "https://ru.vessel.test:7700/",
            "HTTPS://RU.VESSEL.TEST:7700/api/v1",
            "",
            "https://pl.vessel.test:7700/",
            "https://eu.vessel.test:7700",
        ]);
        assert_eq!(
            entries,
            vec![
                (0, "https://ru.vessel.test:7700"),
                (3, "https://pl.vessel.test:7700"),
                (4, "https://eu.vessel.test:7700"),
            ]
        );

        let pl_only = collect_unique_entries(&["", "https://pl.vessel.test:7700/"]);
        assert_eq!(pl_only, vec![(1, "https://pl.vessel.test:7700")]);
    }

    #[tokio::test]
    async fn parallel_probe_prefers_primary_within_grace_window() {
        let candidates = [(0, "https://ru"), (1, "https://eu")];
        let winner = select_best_candidate_with_probe(
            &candidates,
            0,
            std::time::Duration::from_millis(200),
            |url| async move {
                if url == "https://eu" {
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                } else {
                    tokio::time::sleep(std::time::Duration::from_millis(80)).await;
                }
                true
            },
        )
        .await;
        assert_eq!(winner, Some((0, "https://ru")));
    }

    #[tokio::test]
    async fn parallel_probe_switches_immediately_on_primary_rst() {
        let candidates = [(0, "https://ru"), (1, "https://eu")];
        let started = std::time::Instant::now();
        let winner = select_best_candidate_with_probe(
            &candidates,
            0,
            std::time::Duration::from_millis(500),
            |url| async move {
                if url == "https://ru" {
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                    false
                } else {
                    tokio::time::sleep(std::time::Duration::from_millis(40)).await;
                    true
                }
            },
        )
        .await;
        assert_eq!(winner, Some((1, "https://eu")));
        assert!(started.elapsed() < std::time::Duration::from_millis(300));
    }

    #[tokio::test]
    async fn parallel_probe_switches_to_eu_when_primary_blackholed() {
        let candidates = [(0, "https://ru"), (1, "https://eu")];
        let started = std::time::Instant::now();
        let winner = select_best_candidate_with_probe(
            &candidates,
            0,
            std::time::Duration::from_millis(120),
            |url| async move {
                if url == "https://ru" {
                    std::future::pending::<bool>().await
                } else {
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                    true
                }
            },
        )
        .await;
        assert_eq!(winner, Some((1, "https://eu")));
        assert!(started.elapsed() < std::time::Duration::from_millis(400));
    }

    #[tokio::test]
    async fn probe_official_health_rejects_isp_html_block_page() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        async fn spawn_one_shot(response: &'static str) -> String {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            tokio::spawn(async move {
                if let Ok((mut sock, _)) = listener.accept().await {
                    let mut buf = [0u8; 512];
                    let _ = sock.read(&mut buf).await;
                    let _ = sock.write_all(response.as_bytes()).await;
                    let _ = sock.shutdown().await;
                }
            });
            format!("http://{addr}")
        }

        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(2))
            .build()
            .unwrap();

        let ok_url = spawn_one_shot(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"ok\":true}",
        )
        .await;
        assert!(probe_official_health(&client, &ok_url).await);

        let html_block_url = spawn_one_shot(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 21\r\nConnection: close\r\n\r\n<html>Blocked!</html>",
        )
        .await;
        assert!(!probe_official_health(&client, &html_block_url).await);

        let false_url = spawn_one_shot(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 12\r\nConnection: close\r\n\r\n{\"ok\":false}",
        )
        .await;
        assert!(!probe_official_health(&client, &false_url).await);
    }

    #[test]
    fn forbidden_ip_blocks_private_link_local_and_loopback() {
        use std::net::IpAddr;
        for addr in [
            "127.0.0.1",
            "10.0.0.1",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "::1",
            "fe80::1",
            "fc00::1",
            "::ffff:127.0.0.1",
            "::ffff:169.254.169.254",
        ] {
            let ip: IpAddr = addr.parse().unwrap();
            assert!(is_forbidden_ip(ip, false), "must block {addr}");
        }
        assert!(!is_forbidden_ip("127.0.0.1".parse().unwrap(), true));
        assert!(is_forbidden_ip("192.168.1.1".parse().unwrap(), true));
        assert!(!is_forbidden_ip("1.1.1.1".parse().unwrap(), false));
        assert!(!is_forbidden_ip("2606:4700::1111".parse().unwrap(), false));
    }

    #[tokio::test]
    async fn validate_public_url_rejects_ssrf_targets() {
        assert!(validate_public_url("http://127.0.0.1:7700", false, false).await.is_err());
        assert!(validate_public_url("http://169.254.169.254/latest/meta-data", false, false).await.is_err());
        assert!(validate_public_url("https://192.168.1.10", true, false).await.is_err());
        assert!(validate_public_url("http://localhost:8080", true, false).await.is_err());
        assert!(validate_public_url("file:///etc/passwd", false, false).await.is_err());
        assert!(validate_public_url("https://user:pass@1.1.1.1", true, false).await.is_err());
        assert!(validate_public_url("https://1.1.1.1/image.png", true, false).await.is_ok());
    }

    #[tokio::test]
    async fn h9_public_only_dns_resolver_and_expanded_ip_blocklist() {
        use std::net::IpAddr;
        // Expanded IPv4 & IPv6 SSRF ranges
        for addr in [
            "240.0.0.1",
            "192.0.0.1",
            "fec0::1",
            "::ffff:0:1.1.1.1",
            "100::1",
            "2001:2::1",
            "2001:100::1",
            "64:ff9b:1::1.1.1.1",
        ] {
            let ip: IpAddr = addr.parse().unwrap();
            assert!(is_forbidden_ip(ip, false), "must block {addr}");
        }

        let strict = PublicOnlyDnsResolver::strict();
        assert!(strict.resolve_host("127.0.0.1").await.is_err());
        assert!(strict.resolve_host("localhost").await.is_err());
        assert!(strict.resolve_host("internal.local").await.is_err());
        assert!(strict.resolve_host("169.254.169.254").await.is_err());
        assert!(strict.resolve_host("1.1.1.1").await.is_ok());
    }

    #[tokio::test]
    async fn fake_ip_vpn_allowed_only_for_client_domain_dns_results() {
        use std::net::IpAddr;

        let fake_ip_1: IpAddr = "198.18.0.2".parse().unwrap();
        let fake_ip_2: IpAddr = "198.19.0.181".parse().unwrap();

        // Прямой доступ к IP-литералам 198.18.0.0/15 запрещён всегда
        assert!(is_forbidden_ip(fake_ip_1, false));
        assert!(is_forbidden_ip(fake_ip_2, false));
        assert!(PublicOnlyDnsResolver::strict()
            .resolve_host("198.19.0.181")
            .await
            .is_err());
        assert!(PublicOnlyDnsResolver::server_strict()
            .resolve_host("198.19.0.181")
            .await
            .is_err());
        assert!(validate_public_url("https://198.19.0.181/cover.jpg", true, false)
            .await
            .is_err());

        // В клиентском режиме FakeIP (198.18.0.0/15) разрешён как результат DNS для домена,
        // а серверный strict-режим продолжает блокировать его.
        assert!(!is_forbidden_dns_result_ip(fake_ip_1, false, true));
        assert!(!is_forbidden_dns_result_ip(fake_ip_2, false, true));
        assert!(is_forbidden_dns_result_ip(fake_ip_1, false, false));
        assert!(is_forbidden_dns_result_ip(fake_ip_2, false, false));

        // Все настоящие приватные/локальные/метаданные сети остаются под запретом
        for addr in ["127.0.0.1", "10.0.0.1", "172.16.0.1", "192.168.1.1", "169.254.169.254", "100.64.0.1"] {
            let ip: IpAddr = addr.parse().unwrap();
            assert!(is_forbidden_dns_result_ip(ip, false, true));
        }
    }
}
