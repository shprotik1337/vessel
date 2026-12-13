use anyhow::{Context, Result, bail};
use reqwest::{
    Client,
    header::{CONTENT_TYPE, COOKIE, HeaderValue, USER_AGENT},
};
use serde_json::{Value, json};
use std::sync::{
    Mutex, RwLock,
    atomic::{AtomicU64, Ordering},
};
use std::time::{Duration, Instant};

/// Состояние активного OAuth-флоу: device code + опрос.
struct OAuthPending {
    device_code: String,
    interval: u64,
    client_id: String,
    client_secret: String,
}

const MUSIC_BASE: &str = "https://music.youtube.com/youtubei/v1";
const WWW_BASE: &str = "https://www.youtube.com/youtubei/v1";
const MUSIC_HOMEPAGE: &str = "https://music.youtube.com/";
const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";

const VISITOR_DATA_TTL: Duration = Duration::from_secs(25 * 60);

struct CachedVisitorData {
    value: String,
    fetched_at: Instant,
}

static GLOBAL_INNERTUBE_API_KEY: tokio::sync::OnceCell<String> =
    tokio::sync::OnceCell::const_new();
static GLOBAL_VISITOR_DATA: RwLock<Option<CachedVisitorData>> = RwLock::new(None);
static VISITOR_GEN: AtomicU64 = AtomicU64::new(1);
static VISITOR_REFRESH_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn cached_global_visitor_data_at(now: Instant) -> Option<(String, u64)> {
    let guard = GLOBAL_VISITOR_DATA
        .read()
        .unwrap_or_else(|p| p.into_inner());
    let entry = guard.as_ref()?;
    if entry.value.is_empty() || now.saturating_duration_since(entry.fetched_at) >= VISITOR_DATA_TTL {
        return None;
    }
    Some((entry.value.clone(), VISITOR_GEN.load(Ordering::Acquire)))
}

fn cached_global_visitor_data() -> Option<(String, u64)> {
    cached_global_visitor_data_at(Instant::now())
}

fn store_global_visitor_data(value: String) -> u64 {
    if value.is_empty() {
        return VISITOR_GEN.load(Ordering::Acquire);
    }
    let mut guard = GLOBAL_VISITOR_DATA
        .write()
        .unwrap_or_else(|p| p.into_inner());
    *guard = Some(CachedVisitorData {
        value,
        fetched_at: Instant::now(),
    });
    VISITOR_GEN.fetch_add(1, Ordering::AcqRel) + 1
}

/// Инвалидирует анонимный кэш visitorData (например, при 403 / 1 MiB cap на VISIONOS).
pub(crate) fn invalidate_visitor_data() -> u64 {
    *GLOBAL_VISITOR_DATA
        .write()
        .unwrap_or_else(|p| p.into_inner()) = None;
    VISITOR_GEN.fetch_add(1, Ordering::AcqRel) + 1
}

/// Версии клиентов Innertube. Постоянно обновляются у Google — держим актуальные.
const WEB_REMIX_VERSION: &str = super::clients::WEB_REMIX.client_version;
const ANDROID_VERSION: &str = "20.10.30";

pub struct YoutubeClient {
    http: Client,
    api_key: Mutex<String>,
    /// `(visitorData, gen)` — анонимный (или сессионный) ID, с которым поиск и стримы работают стабильнее.
    visitor_data: Mutex<(String, u64)>,
    /// URL HTTP-провайдера PO token (bgutil-ytdlp-pot-provider). Если задан —
    /// полный стрим, иначе YouTube отдаёт только ~1MB preview.
    potoken_provider: Mutex<Option<String>>,
    /// Cookie залогиненного YouTube-аккаунта. С ними отдаются полные треки.
    cookie: Mutex<String>,
    /// OAuth-состояние (device code flow).
    oauth: Mutex<Option<OAuthPending>>,
    /// access_token для авторизации запросов (из OAuth).
    oauth_token: Mutex<String>,
    /// refresh_token для обновления access_token между запусками.
    oauth_refresh: Mutex<Option<String>>,
}

impl Clone for YoutubeClient {
    fn clone(&self) -> Self {
        Self {
            http: self.http.clone(),
            api_key: Mutex::new(
                self.api_key
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .clone(),
            ),
            visitor_data: Mutex::new(
                self.visitor_data
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .clone(),
            ),
            potoken_provider: Mutex::new(
                self.potoken_provider
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .clone(),
            ),
            cookie: Mutex::new(
                self.cookie
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .clone(),
            ),
            oauth: Mutex::new(None),
            oauth_token: Mutex::new(
                self.oauth_token
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .clone(),
            ),
            oauth_refresh: Mutex::new(
                self.oauth_refresh
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .clone(),
            ),
        }
    }
}

impl YoutubeClient {
    pub fn new() -> Result<Self> {
        let http = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(std::time::Duration::from_secs(10))
            .timeout(std::time::Duration::from_secs(20))
            .dns_resolver(std::sync::Arc::new(
                crate::config::PublicOnlyDnsResolver::new(cfg!(any(test, debug_assertions))),
            ))
            .user_agent(BROWSER_UA)
            .build()
            .context("не удалось создать HTTP-клиент YouTube")?;
        Ok(Self {
            http,
            api_key: Mutex::new(String::new()),
            visitor_data: Mutex::new((String::new(), 0)),
            potoken_provider: Mutex::new(None),
            cookie: Mutex::new(String::new()),
            oauth: Mutex::new(None),
            oauth_token: Mutex::new(String::new()),
            oauth_refresh: Mutex::new(None),
        })
    }

    /// Задаёт OAuth refresh_token — тогда access_token берётся через него
    /// (для использования после перезапуска приложения).
    pub fn set_oauth_refresh(&self, refresh: Option<String>) {
        *self
            .oauth_refresh
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = refresh
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty());
    }

    /// Задаёт cookie залогиненного YouTube-аккаунта.
    pub fn set_cookie(&self, cookie: Option<String>) {
        let next = cookie
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .unwrap_or_default();
        let mut guard = self.cookie.lock().unwrap_or_else(|p| p.into_inner());
        if *guard != next {
            *guard = next;
            *self
                .visitor_data
                .lock()
                .unwrap_or_else(|p| p.into_inner()) = (String::new(), 0);
        }
    }

    /// Сбрасывает локальный (и для анонимных клиентов — глобальный) visitorData,
    /// чтобы следующий запрос VISIONOS/innertube получил свежую сессию.
    pub(crate) fn invalidate_local_visitor_data(&self) {
        *self
            .visitor_data
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = (String::new(), 0);
        if self.cookie_value().is_empty() {
            invalidate_visitor_data();
        }
    }

    /// Текущий cookie-строку (для Kopuz-пути резолва стрима).
    pub fn cookie_value(&self) -> String {
        self.cookie
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    /// Задаёт URL potoken-провайдера. Разрешены только публичные HTTPS-адреса (или loopback в debug).
    pub fn set_potoken_provider(&self, url: Option<String>) {
        let validated = url
            .map(|value| value.trim().trim_end_matches('/').to_string())
            .filter(|value| !value.is_empty())
            .and_then(|value| {
                let parsed = url::Url::parse(&value).ok()?;
                if !parsed.username().is_empty() || parsed.password().is_some() {
                    return None;
                }
                let host = parsed.host_str()?.trim_end_matches('.').to_ascii_lowercase();
                if host.is_empty()
                    || host.ends_with(".local")
                    || host.ends_with(".internal")
                    || host.ends_with(".arpa")
                {
                    return None;
                }
                let allow_debug_local = cfg!(any(test, debug_assertions));
                if (host == "localhost" || host.ends_with(".localhost")) && !allow_debug_local {
                    return None;
                }
                let clean_ip = host.trim_start_matches('[').trim_end_matches(']');
                if let Ok(ip) = clean_ip.parse::<std::net::IpAddr>() {
                    if crate::config::is_forbidden_ip(ip, allow_debug_local) {
                        return None;
                    }
                }
                let ok_https = parsed.scheme() == "https";
                let ok_debug_local = allow_debug_local
                    && parsed.scheme() == "http"
                    && matches!(host.as_str(), "127.0.0.1" | "localhost" | "[::1]" | "::1");
                (ok_https || ok_debug_local).then_some(value)
            });
        *self
            .potoken_provider
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = validated;
    }

    /// Получает актуальный visitorData.
    pub async fn get_visitor_data(&self) -> String {
        self.ensure_visitor_data().await;
        self.visitor_data
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .0
            .clone()
    }

    /// OAuth: начало device code flow. Возвращает user_code и открывает браузер.
    /// После вызова жди oauth_complete().
    pub async fn oauth_begin(&self) -> Result<(String, String)> {
        let yttv = self
            .http
            .get("https://www.youtube.com/tv")
            .header(
                USER_AGENT,
                HeaderValue::from_static("Mozilla/5.0 (ChromiumStylePlatform) Cobalt/Version"),
            )
            .header("Accept-Language", HeaderValue::from_static("en-US"))
            .send()
            .await
            .context("TV страница не ответила")?
            .text()
            .await
            .context("TV страница повреждена")?;

        // Извлекаем client_id из base.js скрипта (строго относительный путь /... на www.youtube.com)
        let script_url = extract_youtube_tv_base_js_url(&yttv)
            .context("не найден безопасный base-js URL")?;
        let script = self
            .http
            .get(script_url)
            .header(USER_AGENT, HeaderValue::from_static(BROWSER_UA))
            .send()
            .await
            .context("base.js не загрузился")?
            .text()
            .await?;
        let client_id = script
            .split("clientId:\"")
            .nth(1)
            .and_then(|s| s.split('"').next())
            .context("clientId не найден в base.js")?
            .to_string();
        let client_secret = script
            .split("clientId:\"")
            .nth(1)
            .and_then(|s| s.split("\",\"").nth(1))
            .and_then(|s| s.split('"').next())
            .unwrap_or("")
            .to_string();

        // Device code
        let dev = self.http.post("https://www.youtube.com/o/oauth2/device/code")
            .json(&json!({
                "client_id": client_id,
                "scope": "http://gdata.youtube.com https://www.googleapis.com/auth/youtube-paid-content",
                "device_id": format!("ytlr_{}", uuid::Uuid::new_v4()),
                "device_model": "ytlr::"
            }))
            .send().await
            .context("device/code не ответил")?
            .error_for_status()
            .context("device/code отклонил")?
            .json::<Value>().await?;
        let user_code = dev
            .get("user_code")
            .and_then(Value::as_str)
            .context("нет user_code")?
            .to_string();
        let verification_url = dev
            .get("verification_url")
            .and_then(Value::as_str)
            .context("нет verification_url")?
            .to_string();
        let device_code = dev
            .get("device_code")
            .and_then(Value::as_str)
            .context("нет device_code")?
            .to_string();
        let interval = dev
            .get("interval")
            .and_then(Value::as_u64)
            .unwrap_or(5)
            .clamp(1, 60);

        *self.oauth.lock().unwrap_or_else(|p| p.into_inner()) = Some(OAuthPending {
            device_code,
            interval,
            client_id,
            client_secret,
        });
        // Открываем страницу активации с валидированным и percent-encoded кодом
        if user_code.len() <= 32
            && user_code
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-')
            && let Ok(act_url) =
                url::Url::parse_with_params("https://www.youtube.com/activate", &[("code", &user_code)])
        {
            let _ = open::that(act_url.as_str());
        }
        Ok((user_code, verification_url))
    }

    /// OAuth: ожидает подтверждения и возвращает refresh_token.
    pub async fn oauth_complete(&self) -> Result<String> {
        let pending = self
            .oauth
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take()
            .context("OAuth не был начат — вызови oauth_begin сначала")?;
        let deadline = tokio::time::Instant::now() + tokio::time::Duration::from_secs(600);
        loop {
            if tokio::time::Instant::now() >= deadline {
                bail!("OAuth-подтверждение не получено за 10 минут")
            }
            let poll_secs = pending.interval.clamp(1, 60);
            tokio::time::sleep(tokio::time::Duration::from_secs(poll_secs)).await;
            let resp = self
                .http
                .post("https://www.youtube.com/o/oauth2/token")
                .json(&json!({
                    "client_id": pending.client_id,
                    "client_secret": pending.client_secret,
                    "code": pending.device_code,
                    "grant_type": "http://oauth.net/grant_type/device/1.0"
                }))
                .send()
                .await
                .context("token endpoint не ответил")?;
            let value: Value = resp.json().await?;
            if let Some(err) = value.get("error").and_then(Value::as_str) {
                match err {
                    "authorization_pending" | "slow_down" => continue,
                    _ => bail!("OAuth: {err}"),
                }
            }
            let refresh = value
                .get("refresh_token")
                .and_then(Value::as_str)
                .context("нет refresh_token")?
                .to_string();
            let access = value
                .get("access_token")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if !access.is_empty() {
                *self.oauth_token.lock().unwrap_or_else(|p| p.into_inner()) = access;
            }
            return Ok(refresh);
        }
    }

    /// Обновляет access_token из сохранённого refresh_token.
    async fn refresh_access_token(&self) -> Result<()> {
        let refresh = self
            .oauth_refresh
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
            .context("нет refresh_token для обновления")?;
        let yttv = self
            .http
            .get("https://www.youtube.com/tv")
            .header(
                USER_AGENT,
                HeaderValue::from_static("Mozilla/5.0 (ChromiumStylePlatform) Cobalt/Version"),
            )
            .header("Accept-Language", HeaderValue::from_static("en-US"))
            .send()
            .await
            .context("TV страница не ответила при refresh")?
            .text()
            .await
            .context("TV страница повреждена при refresh")?;
        let script_url = extract_youtube_tv_base_js_url(&yttv)
            .context("не найден безопасный base-js URL при refresh")?;
        let script = self
            .http
            .get(script_url)
            .header(USER_AGENT, HeaderValue::from_static(BROWSER_UA))
            .send()
            .await
            .context("base.js не загрузился при refresh")?
            .text()
            .await?;
        let client_id = script
            .split("clientId:\"")
            .nth(1)
            .and_then(|s| s.split('"').next())
            .context("clientId не найден при refresh")?
            .to_string();
        let client_secret = script
            .split("clientId:\"")
            .nth(1)
            .and_then(|s| s.split("\",\"").nth(1))
            .and_then(|s| s.split('"').next())
            .unwrap_or("")
            .to_string();
        let resp = self
            .http
            .post("https://www.youtube.com/o/oauth2/token")
            .json(&json!({
                "client_id": client_id,
                "client_secret": client_secret,
                "refresh_token": refresh,
                "grant_type": "refresh_token"
            }))
            .send()
            .await
            .context("refresh token endpoint не ответил")?
            .error_for_status()
            .context("refresh token endpoint отклонил")?
            .json::<Value>()
            .await?;
        let access = resp
            .get("access_token")
            .and_then(Value::as_str)
            .context("нет access_token в ответе refresh")?
            .to_string();
        *self.oauth_token.lock().unwrap_or_else(|p| p.into_inner()) = access;
        Ok(())
    }

    /// Получает актуальный visitorData с TTL 25 минут и single-flight защитой.
    async fn ensure_visitor_data(&self) {
        let cookie_raw = self.cookie_value();
        if cookie_raw.is_empty() {
            if let Some((cached, generation)) = cached_global_visitor_data() {
                let mut guard = self
                    .visitor_data
                    .lock()
                    .unwrap_or_else(|p| p.into_inner());
                if guard.0 != cached || guard.1 != generation {
                    *guard = (cached, generation);
                }
                return;
            }
            let _refresh_guard = VISITOR_REFRESH_LOCK.lock().await;
            if let Some((cached, generation)) = cached_global_visitor_data() {
                *self
                    .visitor_data
                    .lock()
                    .unwrap_or_else(|p| p.into_inner()) = (cached, generation);
                return;
            }
            if let Ok(vid) = self.fetch_visitor_data_uncached(None).await {
                let generation = store_global_visitor_data(vid.clone());
                *self
                    .visitor_data
                    .lock()
                    .unwrap_or_else(|p| p.into_inner()) = (vid, generation);
            }
        } else {
            let needs_fetch = {
                let guard = self
                    .visitor_data
                    .lock()
                    .unwrap_or_else(|p| p.into_inner());
                guard.0.is_empty()
            };
            if needs_fetch {
                if let Ok(vid) = self
                    .fetch_visitor_data_uncached(Some(cookie_raw.as_str()))
                    .await
                {
                    let generation = VISITOR_GEN.load(Ordering::Acquire);
                    *self
                        .visitor_data
                        .lock()
                        .unwrap_or_else(|p| p.into_inner()) = (vid, generation);
                }
            }
        }
    }

    /// Загружает главную страницу `music.youtube.com` с cookie `SOCS=CAI` (обход EU-редиректа
    /// на consent.youtube.com) и безопасным до 4 хопов следованием редиректов строго внутри `https://*.youtube.com`.
    async fn fetch_music_homepage_html(&self) -> Result<String> {
        const MAX_HOMEPAGE_BYTES: usize = 8 * 1024 * 1024;
        let mut current = url::Url::parse(MUSIC_HOMEPAGE).context("некорректный MUSIC_HOMEPAGE")?;
        for _hop in 0..=4 {
            let host = current
                .host_str()
                .unwrap_or_default()
                .trim_end_matches('.')
                .to_ascii_lowercase();
            let mut req = self
                .http
                .get(current.clone())
                .header(USER_AGENT, HeaderValue::from_static(BROWSER_UA))
                .header("Accept-Language", HeaderValue::from_static("en-US,en;q=0.9"));
            if host != "consent.youtube.com" {
                req = req.header(reqwest::header::COOKIE, HeaderValue::from_static("SOCS=CAI"));
            }
            let response = req.send().await.context("YouTube Music не ответил")?;
            if response.status().is_redirection() {
                let Some(loc) = response
                    .headers()
                    .get(reqwest::header::LOCATION)
                    .and_then(|v| v.to_str().ok())
                else {
                    anyhow::bail!("YouTube Music вернул редирект без Location");
                };
                let next = current
                    .join(loc.trim())
                    .context("некорректный Location от YouTube Music")?;
                let next_host = next
                    .host_str()
                    .unwrap_or_default()
                    .trim_end_matches('.')
                    .to_ascii_lowercase();
                if next.scheme() != "https"
                    || (next_host != "youtube.com" && !next_host.ends_with(".youtube.com"))
                {
                    anyhow::bail!("YouTube Music перенаправил на недоверенный хост");
                }
                current = next;
                continue;
            }
            let bytes = crate::provider::download::read_response_bytes_capped(
                response,
                MAX_HOMEPAGE_BYTES,
            )
            .await
            .context("не удалось прочитать страницу YouTube Music")?;
            return String::from_utf8(bytes)
                .context("страница YouTube Music содержит некорректный UTF-8");
        }
        anyhow::bail!("слишком много редиректов от YouTube Music")
    }

    /// Возвращает актуальный Innertube API key, при необходимости получая его с music.youtube.com.
    async fn ensure_api_key(&self) -> Result<String> {
        {
            let guard = self.api_key.lock().unwrap_or_else(|p| p.into_inner());
            if !guard.is_empty() {
                return Ok(guard.clone());
            }
        }
        if let Some(cached) = GLOBAL_INNERTUBE_API_KEY.get() {
            if !cached.is_empty() {
                *self.api_key.lock().unwrap_or_else(|p| p.into_inner()) = cached.clone();
                return Ok(cached.clone());
            }
        }

        let text = self.fetch_music_homepage_html().await?;

        let key = extract_config(&text, "INNERTUBE_API_KEY")
            .context("YouTube Music не отдал INNERTUBE_API_KEY")?;
        let _ = GLOBAL_INNERTUBE_API_KEY.set(key.clone());
        *self.api_key.lock().unwrap_or_else(|p| p.into_inner()) = key.clone();

        if self
            .visitor_data
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .0
            .is_empty()
        {
            if let Some(vid) = extract_config(&text, "INNERTUBE_CONTEXT_CLIENT_VISITOR_DATA")
                .or_else(|| extract_config(&text, "VISITOR_DATA"))
            {
                let generation = if self.cookie_value().is_empty() {
                    if let Some((_, existing_gen)) = cached_global_visitor_data() {
                        existing_gen
                    } else {
                        store_global_visitor_data(vid.clone())
                    }
                } else {
                    VISITOR_GEN.load(Ordering::Acquire)
                };
                *self
                    .visitor_data
                    .lock()
                    .unwrap_or_else(|p| p.into_inner()) = (vid, generation);
            }
        }

        Ok(key)
    }

    /// Достаёт свежий visitorData напрямую (без чтения глобального кэша).
    async fn fetch_visitor_data_uncached(&self, cookie: Option<&str>) -> Result<String> {
        if cookie.is_none()
            && let Ok(vid) = super::innertube::visitor_data_from_sw_js().await
            && !vid.is_empty()
        {
            return Ok(vid);
        }
        if let Ok(vid) = super::innertube::visitor_id_maybe_auth(cookie).await {
            if !vid.is_empty() {
                return Ok(vid);
            }
        }

        let text = self.fetch_music_homepage_html().await?;

        if let Some(key) = extract_config(&text, "INNERTUBE_API_KEY") {
            let _ = GLOBAL_INNERTUBE_API_KEY.set(key.clone());
            *self.api_key.lock().unwrap_or_else(|p| p.into_inner()) = key;
        }
        extract_config(&text, "INNERTUBE_CONTEXT_CLIENT_VISITOR_DATA")
            .or_else(|| extract_config(&text, "VISITOR_DATA"))
            .context("YouTube Music не отдал visitorData")
    }

    /// Контекст клиента для music.youtube.com (WEB_REMIX).
    fn web_remix_context(&self) -> Value {
        let mut client = json!({
            "clientName": "WEB_REMIX",
            "clientVersion": WEB_REMIX_VERSION,
            "hl": "en",
            "gl": "US",
            "utcOffsetMinutes": 0,
        });
        let visitor_data = self
            .visitor_data
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .0
            .clone();
        if !visitor_data.is_empty() {
            client["visitorData"] = Value::String(visitor_data);
        }
        json!({ "context": { "client": client } })
    }

    /// Контекст ANDROID-клиента — часто отдаёт стримы без PO token.
    fn android_context(&self) -> Value {
        let mut client = json!({
            "clientName": "ANDROID",
            "clientVersion": ANDROID_VERSION,
            "androidSdkVersion": 30,
            "hl": "en",
            "gl": "US",
            "osName": "Android",
            "osVersion": "14",
            "deviceModel": "Pixel 8",
        });
        let visitor_data = self
            .visitor_data
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .0
            .clone();
        if !visitor_data.is_empty() {
            client["visitorData"] = Value::String(visitor_data);
        }
        json!({ "context": { "client": client } })
    }

    /// POST в youtubei/v1/{endpoint}. Возвращает сырой JSON.
    async fn call(&self, base: &str, endpoint: &str, body: Value) -> Result<Value> {
        // Если есть сохранённый refresh_token, но нет access — обновляем
        if self
            .oauth_token
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .is_empty()
            && self
                .oauth_refresh
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .is_some()
        {
            self.refresh_access_token().await.ok();
        }
        let api_key = self.ensure_api_key().await?;
        let url = format!("{base}/{endpoint}?key={api_key}");
        let mut request = self
            .http
            .post(&url)
            .header(CONTENT_TYPE, HeaderValue::from_static("application/json"))
            .header(USER_AGENT, HeaderValue::from_static(BROWSER_UA));
        let cookie = self
            .cookie
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        if !cookie.is_empty() {
            request = request.header(
                COOKIE,
                HeaderValue::from_str(&cookie).context("повреждённая cookie YouTube")?,
            );
        }
        let oauth_token = self
            .oauth_token
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        if !oauth_token.is_empty() {
            request = request.header(
                reqwest::header::AUTHORIZATION,
                HeaderValue::from_str(&format!("Bearer {oauth_token}"))
                    .context("повреждённый OAuth-токен YouTube")?,
            );
        }
        let response = request
            .json(&body)
            .send()
            .await
            .context("Innertube не ответил")?;
        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            bail!("Innertube отклонил запрос ({status}): {text}")
        }
        let value: Value = response
            .json()
            .await
            .context("Innertube вернул непонятный JSON")?;
        if let Some(error) = value.get("error") {
            bail!("Innertube: {error}")
        }
        Ok(value)
    }

    /// Поиск по музыке. Возвращает сырой ответ youtubei/v1/search.
    pub async fn search(&self, query: &str, params: Option<&str>) -> Result<Value> {
        self.ensure_visitor_data().await;
        let mut body = self.web_remix_context();
        body["query"] = Value::String(query.to_string());
        if let Some(params) = params {
            body["params"] = Value::String(params.to_string());
        }
        self.call(MUSIC_BASE, "search", body).await
    }

    /// Данные плейлиста/альбома/артиста через browse.
    pub async fn browse(&self, browse_id: &str, params: Option<&str>) -> Result<Value> {
        self.ensure_visitor_data().await;
        let mut body = self.web_remix_context();
        body["browseId"] = Value::String(browse_id.to_string());
        if let Some(params) = params {
            body["params"] = Value::String(params.to_string());
        }
        self.call(MUSIC_BASE, "browse", body).await
    }

    /// Поток видео. Пробуем ANDROID (без PO token), затем WEB_REMIX.
    /// Возвращает объект player response (playabilityStatus + streamingData).
    /// Если задан potoken-провайдер — подставляет pot= в URL форматов.
    pub async fn player(&self, video_id: &str) -> Result<Value> {
        self.ensure_visitor_data().await;
        let mut body = self.android_context();
        body["videoId"] = Value::String(video_id.to_string());
        let android = self.call(WWW_BASE, "player", body.clone()).await?;
        let mut result = if player_has_audio(&android) {
            android
        } else {
            // ANDROID не дал стримы — пробуем WEB_REMIX
            let mut body = self.web_remix_context();
            body["videoId"] = Value::String(video_id.to_string());
            self.call(MUSIC_BASE, "player", body).await?
        };
        // potoken-провайдер: подставляем pot= в URL всех форматов через Url::query_pairs_mut
        if let Some(token) = self.fetch_po_token(video_id).await {
            if let Some(formats) = result.pointer_mut("/streamingData/adaptiveFormats") {
                if let Some(items) = formats.as_array_mut() {
                    for item in items {
                        if let Some(url_val) = item.get_mut("url") {
                            if let Some(url_str) = url_val.as_str() {
                                if let Ok(mut parsed) = url::Url::parse(url_str) {
                                    parsed.query_pairs_mut().append_pair("pot", &token);
                                    *url_val = Value::String(parsed.into());
                                }
                            }
                        }
                    }
                }
            }
            if let Some(url_val) = result.pointer_mut("/streamingData/hlsManifestUrl") {
                if let Some(url_str) = url_val.as_str() {
                    if let Ok(mut parsed) = url::Url::parse(url_str) {
                        parsed.query_pairs_mut().append_pair("pot", &token);
                        *url_val = Value::String(parsed.into());
                    }
                }
            }
        }
        Ok(result)
    }

    /// Получает PO token у провайдера (bgutil-совместимый HTTP API).
    /// Возвращает None, если провайдер не настроен или недоступен.
    /// crate-видимость: player.rs использует как первичный источник POT
    /// (стабильнее локального BotGuard-mint на серверных IP).
    pub(crate) async fn fetch_po_token(&self, video_id: &str) -> Option<String> {
        let provider = self
            .potoken_provider
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()?;
        let allow_debug_local = cfg!(any(test, debug_assertions));
        let base_url =
            crate::config::validate_public_url(&provider, !allow_debug_local, allow_debug_local)
                .await
                .ok()?;
        let url = format!("{}/get_pot", base_url.as_str().trim_end_matches('/'));
        let response = self
            .http
            .post(&url)
            .header(CONTENT_TYPE, HeaderValue::from_static("application/json"))
            .header(USER_AGENT, HeaderValue::from_static(BROWSER_UA))
            .json(&json!({ "content_binding": video_id }))
            .send()
            .await
            .ok()?;
        if !response.status().is_success() {
            crate::dlog!("[youtube] potoken provider HTTP {}", response.status());
            return None;
        }
        let bytes =
            crate::provider::download::read_response_bytes_capped(response, 64 * 1024).await?;
        let value: Value = serde_json::from_slice(&bytes).ok()?;
        let token = value
            .get("poToken")
            .and_then(Value::as_str)
            .map(str::to_string)
            .filter(|token| !token.is_empty())?;
        Some(token)
    }

    /// Следующие треки (watch-next) для похожих/волны.
    pub async fn next(&self, video_id: &str) -> Result<Value> {
        self.ensure_visitor_data().await;
        let mut body = self.web_remix_context();
        body["videoId"] = Value::String(video_id.to_string());
        self.call(MUSIC_BASE, "next", body).await
    }

    pub fn http(&self) -> &Client {
        &self.http
    }
}

/// Извлекает и строго валидирует относительный URL `base-js` на `https://www.youtube.com`.
fn extract_youtube_tv_base_js_url(html: &str) -> Result<url::Url> {
    let raw = html
        .split("base-js")
        .nth(1)
        .and_then(|s| s.split("src=\"").nth(1))
        .and_then(|s| s.split('"').next())
        .context("атрибут src для base-js не найден")?
        .trim();
    if !raw.starts_with('/') || raw.starts_with("//") || raw.contains("..") || raw.contains('\\') {
        bail!("недопустимый путь base-js: {raw}");
    }
    let parsed = url::Url::parse(&format!("https://www.youtube.com{raw}"))
        .context("некорректный URL base-js")?;
    if parsed.scheme() != "https"
        || parsed.host_str() != Some("www.youtube.com")
        || parsed.port().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        bail!("URL base-js выходит за пределы https://www.youtube.com");
    }
    Ok(parsed)
}

/// Достаёт значение из ytcfg-объекта в HTML: `"KEY": "value"`.
fn extract_config(html: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\":");
    let idx = html.find(&needle)?;
    let rest = &html[idx + needle.len()..];
    let rest = rest.trim_start();
    // значение может быть строкой, числом или массивом — берём до запятой/скобки
    let value = rest
        .chars()
        .take_while(|ch| *ch != ',' && *ch != '}' && *ch != '\n')
        .collect::<String>()
        .trim()
        .trim_matches('"')
        .to_string();
    (!value.is_empty()).then_some(value)
}

/// Есть ли в player-ответе пригодный аудио-стрим.
fn player_has_audio(value: &Value) -> bool {
    let status = value
        .pointer("/playabilityStatus/status")
        .and_then(Value::as_str)
        .unwrap_or("");
    if status != "OK" {
        return false;
    }
    let formats = value.pointer("/streamingData/adaptiveFormats");
    match formats {
        Some(Value::Array(items)) => items.iter().any(|item| {
            item.get("mimeType")
                .and_then(Value::as_str)
                .is_some_and(|mime| mime.starts_with("audio/"))
        }),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn visitor_data_ttl_and_generation_sync() {
        // Очищаем глобальный кэш и проверяем TTL + инвалидацию поколений.
        invalidate_visitor_data();
        assert!(cached_global_visitor_data().is_none());

        let gen1 = store_global_visitor_data("visitor-v1".to_string());
        let cached = cached_global_visitor_data().expect("fresh visitorData");
        assert_eq!(cached.0, "visitor-v1");
        assert_eq!(cached.1, gen1);

        // Проверяем, что TTL 25m отсекает устаревшую запись.
        let future = Instant::now() + VISITOR_DATA_TTL + Duration::from_secs(1);
        assert!(cached_global_visitor_data_at(future).is_none());

        // Анонимный клиент забирает глобальное значение и синхронизирует generation.
        let anon_client = YoutubeClient::new().unwrap();
        assert_eq!(anon_client.get_visitor_data().await, "visitor-v1");
        assert_eq!(anon_client.visitor_data.lock().unwrap().1, gen1);

        // Инвалидация + запись нового значения поднимает поколение, и старый инстанс подтягивает его.
        let gen2 = invalidate_visitor_data();
        assert!(gen2 > gen1);
        let gen3 = store_global_visitor_data("visitor-v2".to_string());
        assert!(gen3 >= gen2);
        assert_eq!(anon_client.get_visitor_data().await, "visitor-v2");
        assert_eq!(anon_client.visitor_data.lock().unwrap().1, gen3);

        // Клиент с cookie не затирается анонимным глобальным кэшем (у него собственный слот),
        // а set_cookie с новой cookie сбрасывает его локальный visitorData.
        let auth_client = YoutubeClient::new().unwrap();
        auth_client.set_cookie(Some("SID=abc".to_string()));
        *auth_client.visitor_data.lock().unwrap() = ("auth-visitor".to_string(), gen3);
        assert_eq!(
            cached_global_visitor_data().map(|(v, _)| v),
            Some("visitor-v2".to_string())
        );
        auth_client.set_cookie(Some("SID=xyz".to_string()));
        assert!(auth_client.visitor_data.lock().unwrap().0.is_empty());

        invalidate_visitor_data();
    }
}
