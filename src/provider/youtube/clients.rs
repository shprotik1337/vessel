//! InnerTube client identities (по образцу Kopuz `clients.rs`, EUPL-1.2).
//! Константы — публичные идентификаторы клиентов YouTube (NewPipe, yt-dlp).

#[derive(Clone, Copy, Debug)]
pub struct YouTubeClient {
    pub client_name: &'static str,
    pub client_version: &'static str,
    /// Числовой id, идёт в `X-YouTube-Client-Name`.
    pub client_id: &'static str,
    pub user_agent: &'static str,
    pub os_name: &'static str,
    pub os_version: &'static str,
    pub device_make: &'static str,
    pub device_model: &'static str,
    pub android_sdk_version: Option<u32>,
    /// Отправлять `Cookie:` + `SAPISIDHASH`.
    pub login_supported: bool,
    /// Требует `playbackContext.contentPlaybackContext.signatureTimestamp`.
    pub use_signature_timestamp: bool,
}

pub const ORIGIN_YOUTUBE_MUSIC: &str = "https://music.youtube.com";

static SHARED_YOUTUBE_HTTP: std::sync::OnceLock<std::sync::Arc<reqwest::Client>> =
    std::sync::OnceLock::new();

/// Регистрирует общий keep-alive HTTP-клиент (например `state.http` из `vessel-server`),
/// чтобы probe `VISIONOS` прогревал тот же TCP+TLS пул, что и аудио-relay.
/// Вызывать один раз на старте процесса до первых запросов YouTube.
pub fn init_shared_http_client(client: reqwest::Client) {
    let _ = SHARED_YOUTUBE_HTTP.set(std::sync::Arc::new(client));
}

/// Общий HTTP-клиент для всех innertube/decipher/probe запросов (тёплый TLS + keep-alive).
pub fn clients_http() -> std::sync::Arc<reqwest::Client> {
    std::sync::Arc::clone(SHARED_YOUTUBE_HTTP.get_or_init(|| std::sync::Arc::new(new_client())))
}

fn new_client() -> reqwest::Client {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(std::time::Duration::from_secs(10))
        .read_timeout(std::time::Duration::from_secs(20))
        .pool_max_idle_per_host(16)
        .pool_idle_timeout(Some(std::time::Duration::from_secs(90)))
        .tcp_keepalive(Some(std::time::Duration::from_secs(60)))
        .dns_resolver(std::sync::Arc::new(
            crate::config::PublicOnlyDnsResolver::strict(),
        ))
        .build()
        .expect("youtube http client")
}

/// Проверяет, является ли хост узлом CDN `*.googlevideo.com`.
pub fn is_googlevideo_host(host: &str) -> bool {
    let lower = host.trim_end_matches('.').to_ascii_lowercase();
    lower == "googlevideo.com" || lower.ends_with(".googlevideo.com")
}

/// Устанавливает или заменяет только query-параметр `range={start}-{end}` в URL `googlevideo.com`,
/// не перекодируя подписанные параметры (`sparams`, `sig`, `lsig`, `n`, `pot`).
pub fn with_googlevideo_range_param(url: &url::Url, start: u64, end: u64) -> anyhow::Result<url::Url> {
    let raw = url.as_str();
    let range_val = format!("{start}-{end}");
    let (base_and_query, fragment) = match raw.split_once('#') {
        Some((before, frag)) => (before, Some(frag)),
        None => (raw, None),
    };
    let mut out = String::with_capacity(raw.len() + range_val.len() + 10);
    if let Some((base, query)) = base_and_query.split_once('?') {
        out.push_str(base);
        out.push('?');
        let mut replaced = false;
        let mut wrote_any = false;
        for part in query.split('&') {
            if part.is_empty() {
                continue;
            }
            if let Some((k, _)) = part.split_once('=')
                && k.eq_ignore_ascii_case("range")
            {
                if !replaced {
                    if wrote_any {
                        out.push('&');
                    }
                    out.push_str("range=");
                    out.push_str(&range_val);
                    replaced = true;
                    wrote_any = true;
                }
                continue;
            }
            if wrote_any {
                out.push('&');
            }
            out.push_str(part);
            wrote_any = true;
        }
        if !replaced {
            if wrote_any {
                out.push('&');
            }
            out.push_str("range=");
            out.push_str(&range_val);
        }
    } else {
        out.push_str(base_and_query);
        out.push_str("?range=");
        out.push_str(&range_val);
    }
    if let Some(frag) = fragment {
        out.push('#');
        out.push_str(frag);
    }
    url::Url::parse(&out).map_err(|e| anyhow::anyhow!("некорректный googlevideo URL после range: {e}"))
}

const USER_AGENT_WEB: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:140.0) Gecko/20100101 Firefox/140.0";

/// Основной клиент: поиск/browse и `/player` с cookies (signatureCipher).
pub const WEB_REMIX: YouTubeClient = YouTubeClient {
    client_name: "WEB_REMIX",
    client_version: "1.20260911.08.00",
    client_id: "67",
    user_agent: USER_AGENT_WEB,
    os_name: "",
    os_version: "",
    device_make: "",
    device_model: "",
    android_sdk_version: None,
    login_supported: true,
    use_signature_timestamp: true,
};

/// ТВ-клиент (`TVHTML5` / Cobalt): требует `signatureTimestamp` + JS decipher (`n`/`sig`),
/// стабильно отдаёт полные аудиопотоки на серверных IP.
pub const TVHTML5: YouTubeClient = YouTubeClient {
    client_name: "TVHTML5",
    client_version: "7.20260707.07.00",
    client_id: "7",
    user_agent: "Mozilla/5.0 (ChromiumStylePlatform) Cobalt/25.lts.30.1034943-gold (unlike Gecko), Unknown_TV_Unknown_0/Unknown (Unknown, Unknown)",
    os_name: "",
    os_version: "",
    device_make: "",
    device_model: "",
    android_sdk_version: None,
    login_supported: false,
    use_signature_timestamp: true,
};

pub const ANDROID_VR_1_65_10: YouTubeClient = YouTubeClient {
    client_name: "ANDROID_VR",
    client_version: "1.65.10",
    client_id: "28",
    user_agent: "com.google.android.apps.youtube.vr.oculus/1.65.10 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip",
    os_name: "Android",
    os_version: "12L",
    device_make: "Oculus",
    device_model: "Quest 3",
    android_sdk_version: Some(32),
    login_supported: false,
    use_signature_timestamp: false,
};

pub const ANDROID_VR_1_43_32: YouTubeClient = YouTubeClient {
    client_name: "ANDROID_VR",
    client_version: "1.43.32",
    client_id: "28",
    user_agent: "com.google.android.apps.youtube.vr.oculus/1.43.32 \
                 (Linux; U; Android 12; en_US; Quest 3; Build/SQ3A.220605.009.A1; \
                 Cronet/107.0.5284.2)",
    os_name: "Android",
    os_version: "12",
    device_make: "Oculus",
    device_model: "Quest 3",
    android_sdk_version: Some(32),
    login_supported: false,
    use_signature_timestamp: false,
};

/// Запасной клиент для стрима: анонимный, отдаёт plain URL (с POT).
pub const ANDROID_VR_1_61_48: YouTubeClient = YouTubeClient {
    client_name: "ANDROID_VR",
    client_version: "1.61.48",
    client_id: "28",
    user_agent: "com.google.android.apps.youtube.vr.oculus/1.61.48 \
                 (Linux; U; Android 12; en_US; Quest 3; Build/SQ3A.220605.009.A1; \
                 Cronet/132.0.6808.3)",
    os_name: "Android",
    os_version: "12",
    device_make: "Oculus",
    device_model: "Quest 3",
    android_sdk_version: Some(32),
    login_supported: false,
    use_signature_timestamp: false,
};

pub const VISIONOS: YouTubeClient = YouTubeClient {
    client_name: "VISIONOS",
    client_version: "1.02",
    client_id: "101",
    user_agent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15",
    os_name: "visionOS",
    os_version: "26.5.23O471",
    device_make: "Apple",
    device_model: "RealityDevice17,1",
    android_sdk_version: None,
    login_supported: false,
    use_signature_timestamp: false,
};

pub const STREAM_FALLBACK_CLIENTS: &[YouTubeClient] =
    &[VISIONOS, TVHTML5, ANDROID_VR_1_65_10, ANDROID_VR_1_61_48, ANDROID_VR_1_43_32];

/// Premium itag'и (256–270 kbps аудио). Free-аккаунт их не видит (Kopuz).
pub fn is_premium_itag(itag: u32) -> bool {
    matches!(itag, 774 | 141 | 256 | 258)
}

/// Free-tier itag'и (~128 kbps). Их WEB_REMIX-URL у free-аккаунта всё равно
/// rate-capped на первый MiB — нужен ANDROID_VR+POT путь (Kopuz).
pub fn is_free_itag(itag: u32) -> bool {
    matches!(itag, 140 | 251 | 249 | 250)
}
