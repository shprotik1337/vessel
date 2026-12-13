//! Vessel Server как провайдер: `ServerClient` (HTTP-транспорт `/api/v1`) и
//! `ServerProvider` — реализация `MusicProvider` поверх удалённого сервера.
//!
//! Ключевой приём: сервер использует те же реализации провайдеров, что и
//! локальный режим, поэтому нормализованные DTO (`TrackRef`, `SearchPage`,
//! `PlaybackSource`…) идентичны и клиентский код не различает источник.

use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use async_trait::async_trait;
use serde::de::DeserializeOwned;
use url::Url;

use crate::{
    model::{PlaybackSource, ProviderKind, TrackRef},
    protocol::{
        ACCESS_TOKEN_PREFIX, API_PREFIX, ActiveSessionsResponse, AuthResponse, CREDENTIALS_HEADER,
        CaptchaChallenge, CollectionsResponse, DeletePlaylistRequest, DeviceChallengeResponse,
        DeviceRegisterRequest, DeviceTokenRequest, DeviceTokenResponse,
        ExchangeLegacySessionRequest, GeniusArtistResponse, ImportPlaylistRequest,
        ImportedPlaylistResponse, LEGACY_SESSION_PREFIX, LikedRequest, LoginRequest,
        MigrateDataRequest, PageResponse, ProfileResponse, RefreshTokenRequest, RegisterRequest,
        RelatedRequest, ResolveSourceRequest, ResolveSourceResponse, SavePlaylistRequest,
        ServerInfo, SessionResponse, ToggleLikeRequest, ToggleLikeResponse, TracksResponse,
        UpdateProfileRequest, UserInfo, UserLibraryResponse, UserPlaylistsResponse,
        collection_segment, device_register_signing_message, device_token_signing_message,
        kind_segment, solve_device_pow,
    },
    provider::{
        ArtistProfile, CollectionItem, CollectionKind, ImportedPlaylist, MusicProvider, SearchPage,
    },
    secrets::{SECRET_USER_SESSION, SecretStore},
};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const OFFICIAL_CONNECT_TIMEOUT: Duration = Duration::from_secs(4);
const ACCESS_REFRESH_MARGIN_MS: i64 = 120_000;
const DEVICE_REFRESH_MARGIN_MS: i64 = 300_000;
const MAX_SERVER_JSON_BYTES: usize = 16 * 1024 * 1024;
const MAX_AUTH_JSON_BYTES: usize = 2 * 1024 * 1024;
const MAX_ERROR_BODY_BYTES: usize = 16 * 1024;

fn official_auth_lock() -> &'static tokio::sync::Mutex<()> {
    static LOCK: std::sync::OnceLock<tokio::sync::Mutex<()>> = std::sync::OnceLock::new();
    LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

pub fn default_device_label() -> String {
    let host = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let os = match std::env::consts::OS {
        "windows" => "Windows",
        "macos" => "macOS",
        "linux" => "Linux",
        other => other,
    };
    let raw = match host {
        Some(h) => format!("{h} ({os})"),
        None => format!("Vessel ({os})"),
    };
    raw.chars().take(60).collect()
}

fn shared_http_client(fast_connect: bool) -> Result<reqwest::Client> {
    static STANDARD: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    static OFFICIAL_FAST: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    let slot = if fast_connect {
        &OFFICIAL_FAST
    } else {
        &STANDARD
    };
    if let Some(client) = slot.get() {
        return Ok(client.clone());
    }
    let connect_timeout = if fast_connect {
        OFFICIAL_CONNECT_TIMEOUT
    } else {
        CONNECT_TIMEOUT
    };
    let built = reqwest::Client::builder()
        .user_agent(concat!("vessel/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(connect_timeout)
        .redirect(reqwest::redirect::Policy::none())
        .dns_resolver(std::sync::Arc::new(
            crate::config::PublicOnlyDnsResolver::new(cfg!(any(test, debug_assertions))),
        ))
        .build()
        .context("не удалось создать HTTP-клиент Vessel Server")?;
    Ok(slot.get_or_init(|| built).clone())
}

/// Ошибки клиентского транспорта при работе с серверным Vault.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VaultTransportError {
    Unauthorized,
    Conflict,
    ServiceUnavailable,
    Network(String),
    Server {
        status: reqwest::StatusCode,
        detail: String,
    },
    Decode(String),
}

impl std::fmt::Display for VaultTransportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unauthorized => write!(f, "Не авторизован: сессия недействительна (HTTP 401)"),
            Self::Conflict => write!(f, "Конфликт версии учетных данных на сервере (HTTP 409)"),
            Self::ServiceUnavailable => write!(f, "Серверное хранилище Vault недоступно (HTTP 503)"),
            Self::Network(msg) => write!(f, "Сетевая ошибка при обращении к Vault: {msg}"),
            Self::Server { status, detail } => {
                write!(f, "Ошибка сервера Vault [{status}]: {detail}")
            }
            Self::Decode(msg) => write!(f, "Ошибка формата данных ответа Vault: {msg}"),
        }
    }
}

impl std::error::Error for VaultTransportError {}

/// HTTP-клиент одного экземпляра Vessel Server. Потокобезопасен, клонируется
/// дешёво (Arc внутри reqwest).
#[derive(Clone)]
pub struct ServerClient {
    base: String,
    token: String,
    /// `true` для официального Vessel Server: URL читается динамически из
    /// `active_official_server_url()` и при сетевом сбое автоматически
    /// переключается на резервный PL/EU сервер.
    official: bool,
    /// Для сторонних серверов (`official == false`): ограничивает передачу
    /// `x-vessel-credentials` строго одним выбранным провайдером.
    scoped_provider: Option<ProviderKind>,
    /// Локальные секреты клиента: из них каждый запрос собирает учётные
    /// данные пользователя (`x-vessel-credentials`) — сервер работает под
    /// аккаунтом клиента, а не под своими.
    secrets: Option<SecretStore>,
    http: reqwest::Client,
    #[cfg(test)]
    test_fallback_base: Option<String>,
}

impl std::fmt::Debug for ServerClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServerClient")
            .field("base", &self.base)
            .field("token", &if self.token.is_empty() { "" } else { "[REDACTED]" })
            .field("official", &self.official)
            .field("scoped_provider", &self.scoped_provider)
            .field("has_secrets", &self.secrets.is_some())
            .finish()
    }
}

impl ServerClient {
    #[cfg(test)]
    pub fn new(base: &str, token: &str) -> Result<Self> {
        Self::with_secrets(base, token, None)
    }

    /// Клиент официального сервера с динамическим URL и авто-failover на резерв (PL/EU).
    pub fn official(base: &str, token: &str) -> Result<Self> {
        Self::official_with_secrets(base, token, None)
    }

    /// Клиент официального сервера с доступом к локальному SecretStore и авто-failover.
    pub fn official_with_secrets(
        base: &str,
        token: &str,
        secrets: Option<SecretStore>,
    ) -> Result<Self> {
        let resolved = crate::config::resolve_official_server_url(base);
        Self::build_client(
            &resolved,
            token,
            secrets,
            !resolved.trim().is_empty(),
            None,
        )
    }

    /// Клиент стороннего сервера, изолированный под один конкретный провайдер:
    /// никогда не отправляет официальный `x-vessel-session` и не раскрывает секреты других сервисов.
    #[cfg(test)]
    pub fn custom_for_provider(
        base: &str,
        token: &str,
        secrets: Option<SecretStore>,
        kind: ProviderKind,
    ) -> Result<Self> {
        Self::build_client(base, token, secrets, false, Some(kind))
    }

    /// Тот же клиент, но с доступом к локальному SecretStore — запросы к
    /// серверу будут нести credentials пользователя (sp_dc/ARL/…).
    #[cfg(test)]
    pub fn with_secrets(base: &str, token: &str, secrets: Option<SecretStore>) -> Result<Self> {
        let official = crate::config::is_official_server_url(base);
        Self::build_client(base, token, secrets, official, None)
    }

    fn build_client(
        base: &str,
        token: &str,
        secrets: Option<SecretStore>,
        official: bool,
        scoped_provider: Option<ProviderKind>,
    ) -> Result<Self> {
        let base = crate::config::normalize_server_url(base).to_string();
        let probe = Url::parse(&format!("{base}{API_PREFIX}/health"))
            .context("некорректный адрес Vessel Server")?;
        let _ = probe;
        let fast_connect = official && crate::config::has_official_server_fallback();
        let http = shared_http_client(fast_connect)?;
        Ok(Self {
            base,
            token: token.trim().to_string(),
            official,
            scoped_provider,
            secrets,
            http,
            #[cfg(test)]
            test_fallback_base: None,
        })
    }

    pub fn is_official(&self) -> bool {
        self.official
    }

    pub fn base_url(&self) -> &str {
        if self.official {
            let active = crate::config::active_official_server_url();
            if !active.is_empty() {
                return active;
            }
        }
        &self.base
    }

    pub fn auth_token(&self) -> &str {
        &self.token
    }

    pub fn session_token(&self) -> Option<String> {
        // Официальный токен сессии НИКОГДА не выдаётся для неофициальных серверов.
        if !self.official {
            return None;
        }
        self.secrets.as_ref().and_then(|s| {
            s.get_named("vessel-user-session")
                .ok()
                .flatten()
                .filter(|v| !v.trim().is_empty())
                .or_else(|| {
                    s.get(crate::secrets::SecretKey::SessionToken)
                        .ok()
                        .flatten()
                        .filter(|v| !v.trim().is_empty())
                })
        })
    }

    fn endpoint_for(base: &str, path: &str) -> String {
        format!("{base}{API_PREFIX}{path}")
    }

    fn should_attach_provider_credentials(path: &str) -> bool {
        (path.starts_with("/providers/") && !path.ends_with("/probe"))
            || path == "/tracks/related"
            || path.starts_with("/wave/")
            || path.starts_with("/recommendations/")
    }

    /// Пути официального сервера, которым разрешён device-токен `vsl_dev_...` до входа в аккаунт.
    pub fn is_pre_auth_path(path: &str) -> bool {
        let bare = path.split('?').next().unwrap_or(path);
        matches!(
            bare,
            "/capabilities"
                | "/auth/captcha"
                | "/auth/login"
                | "/auth/register"
                | "/device/challenge"
                | "/device/register"
                | "/device/token"
                | "/auth/refresh"
                | "/auth/exchange-legacy"
                | "/health"
        )
    }

    fn is_secure_base_url(base: &str) -> bool {
        let Ok(parsed) = Url::parse(base) else {
            return false;
        };
        if parsed.scheme() == "https" {
            return true;
        }
        cfg!(any(test, debug_assertions))
            && parsed.scheme() == "http"
            && matches!(
                parsed.host_str(),
                Some("127.0.0.1" | "localhost" | "[::1]" | "::1")
            )
    }

    fn resolve_secrets(&self) -> Option<SecretStore> {
        if let Some(ref s) = self.secrets {
            return Some(s.clone());
        }
        if self.official {
            if let Ok(paths) = crate::config::AppPaths::discover() {
                return Some(SecretStore::new(paths.secrets_file));
            }
        }
        None
    }

    fn attach_headers_with_auth(
        &self,
        mut request: reqwest::RequestBuilder,
        target_base: &str,
        bearer: &str,
        session_token: Option<&str>,
        include_credentials: bool,
        secrets_opt: Option<&SecretStore>,
    ) -> reqwest::RequestBuilder {
        if !bearer.trim().is_empty() {
            request = request.header(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {}", bearer.trim()),
            );
        }
        if self.official {
            if let Some(session) = session_token.filter(|s| !s.trim().is_empty()) {
                request = request.header(crate::protocol::USER_SESSION_HEADER, session.trim());
            }
        }
        if let Some(secrets) = secrets_opt {
            if self.official {
                let device_id = secrets.ensure_installation_id();
                request = request.header(crate::protocol::DEVICE_ID_HEADER, device_id);
            }
            // На официальный сервер передаём x-vessel-credentials для эндпоинтов провайдеров/рекомендаций,
            // причём youtube_cookie/oauth_refresh отправляются ТОЛЬКО на скомпилированный официальный сервер.
            if include_credentials && self.official {
                let credentials = crate::runtime::providers::collect_credentials_for_target(
                    secrets,
                    target_base,
                );
                if !credentials.is_empty() {
                    if let Ok(encoded) = credentials.encode() {
                        request = request.header(CREDENTIALS_HEADER, encoded);
                    }
                }
            }
        }
        request
    }

    async fn raw_send_with_failover<F>(
        &self,
        build: F,
    ) -> Result<(String, reqwest::Response)>
    where
        F: Fn(&reqwest::Client, &str) -> reqwest::RequestBuilder,
    {
        let primary_base = self.base_url().to_string();
        if !Self::is_secure_base_url(&primary_base) {
            bail!("небезопасное подключение ({primary_base}): для обмена данными требуется HTTPS");
        }
        match build(&self.http, &primary_base).send().await {
            Ok(response) => {
                if self.official && !response.status().is_server_error() {
                    crate::config::mark_official_server_healthy(&primary_base);
                }
                Ok((primary_base, response))
            }
            Err(first_error) => {
                if let Some(fallback_base) = self.resolve_failover_base(&primary_base).await {
                    if !Self::is_secure_base_url(&fallback_base) {
                        return Err(anyhow!(
                            "Vessel Server недоступен ({primary_base}: {first_error}; резервный URL не использует HTTPS)"
                        ));
                    }
                    crate::dlog!(
                        "[remote] failover retry: {} -> {} ({})",
                        primary_base,
                        fallback_base,
                        first_error
                    );
                    return match build(&self.http, &fallback_base).send().await {
                        Ok(response) => {
                            if self.official && !response.status().is_server_error() {
                                crate::config::mark_official_server_healthy(&fallback_base);
                            }
                            Ok((fallback_base, response))
                        }
                        Err(second_error) => Err(anyhow!(
                            "Vessel Server недоступен ({primary_base}: {first_error}; {fallback_base}: {second_error})"
                        )),
                    };
                }
                Err(anyhow!("Vessel Server недоступен: {first_error}"))
            }
        }
    }

    async fn refresh_user_tokens_locked(
        &self,
        secrets: &SecretStore,
        force: bool,
        attempted_bearer: Option<&str>,
    ) -> Result<Option<String>> {
        let _guard = official_auth_lock().lock().await;
        let start_gen = crate::vault_sync::current_account_generation();
        if let Some(cur) = secrets
            .get_named(SECRET_USER_SESSION)
            .ok()
            .flatten()
            .filter(|t| t.starts_with(ACCESS_TOKEN_PREFIX))
        {
            // Дедупликация конкурентных 401-ретраев: если другой поток УЖЕ обновил токен
            // пока мы ждали official_auth_lock, не шлём повторный /auth/refresh (иначе replay-отзыв!).
            if force {
                if let Some(attempted) = attempted_bearer {
                    if cur != attempted {
                        return Ok(Some(cur));
                    }
                }
            } else {
                let exp = secrets.get_access_expires_at_ms().unwrap_or(0);
                if exp == 0 || now_ms() + ACCESS_REFRESH_MARGIN_MS < exp {
                    return Ok(Some(cur));
                }
            }
        }
        let Some(refresh_token) = secrets.get_refresh_token() else {
            return Ok(None);
        };
        let body = RefreshTokenRequest { refresh_token };
        let (_, resp) = self
            .raw_send_with_failover(|http, base| {
                http.post(Self::endpoint_for(base, "/auth/refresh"))
                    .json(&body)
                    .timeout(REQUEST_TIMEOUT)
            })
            .await?;
        let status = resp.status();
        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            crate::dlog!("[auth] refresh token rejected ({status}), clearing local user session");
            crate::vault_sync::with_vault_sync_lock(|| {
                if crate::vault_sync::current_account_generation() == start_gen {
                    secrets.clear_user_auth_tokens();
                }
            });
            return Ok(None);
        }
        if !status.is_success() {
            bail!("auth/refresh returned {status}");
        }
        let auth_resp: AuthResponse =
            Self::read_json_capped(resp, MAX_AUTH_JSON_BYTES, "/auth/refresh").await?;
        let saved = crate::vault_sync::with_vault_sync_lock(|| {
            if crate::vault_sync::current_account_generation() != start_gen {
                return false;
            }
            secrets.save_auth_response(&auth_resp);
            true
        });
        if !saved {
            crate::dlog!("[auth] dropping stale /auth/refresh response after account transition");
            return Ok(None);
        }
        let active = auth_resp
            .access_token
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(auth_resp.token);
        Ok(Some(active))
    }

    async fn exchange_legacy_session_locked(
        &self,
        secrets: &SecretStore,
        legacy_token: &str,
    ) -> Result<Option<String>> {
        let _guard = official_auth_lock().lock().await;
        let start_gen = crate::vault_sync::current_account_generation();
        // Возможно, другой параллельный запрос уже обменял legacy-сессию
        if let Some(cur) = secrets
            .get_named(SECRET_USER_SESSION)
            .ok()
            .flatten()
            .filter(|t| t.starts_with(ACCESS_TOKEN_PREFIX))
        {
            return Ok(Some(cur));
        }
        let body = ExchangeLegacySessionRequest {
            installation_id: Some(secrets.ensure_installation_id()),
            device_label: Some(default_device_label()),
        };
        let (_, resp) = self
            .raw_send_with_failover(|http, base| {
                http.post(Self::endpoint_for(base, "/auth/exchange-legacy"))
                    .header(crate::protocol::USER_SESSION_HEADER, legacy_token.trim())
                    .json(&body)
                    .timeout(REQUEST_TIMEOUT)
            })
            .await?;
        let status = resp.status();
        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            crate::vault_sync::with_vault_sync_lock(|| {
                if crate::vault_sync::current_account_generation() == start_gen {
                    secrets.clear_user_auth_tokens();
                }
            });
            return Ok(None);
        }
        if !status.is_success() {
            bail!("auth/exchange-legacy returned {status}");
        }
        let auth_resp: AuthResponse =
            Self::read_json_capped(resp, MAX_AUTH_JSON_BYTES, "/auth/exchange-legacy").await?;
        let saved = crate::vault_sync::with_vault_sync_lock(|| {
            if crate::vault_sync::current_account_generation() != start_gen {
                return false;
            }
            secrets.save_auth_response(&auth_resp);
            true
        });
        if !saved {
            crate::dlog!(
                "[auth] dropping stale /auth/exchange-legacy response after account transition"
            );
            return Ok(None);
        }
        let active = auth_resp
            .access_token
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(auth_resp.token);
        Ok(Some(active))
    }

    async fn ensure_device_token_locked(
        &self,
        secrets: &SecretStore,
        force: bool,
    ) -> Result<String> {
        let _guard = official_auth_lock().lock().await;
        if !force {
            if let Some((tok, exp)) = secrets.get_device_token() {
                if now_ms() + DEVICE_REFRESH_MARGIN_MS < exp {
                    return Ok(tok);
                }
            }
        }

        // 1. Быстрый путь: обновление токена уже зарегистрированного устройства (Ed25519 без PoW)
        let ts = now_ms();
        let nonce = uuid::Uuid::new_v4().simple().to_string();
        let (device_id, _, _) = secrets.ensure_device_keypair();
        let token_msg = device_token_signing_message(&device_id, ts, &nonce);
        let (_, _, sig_hex) = secrets.sign_device_message(token_msg.as_bytes());
        let token_req = DeviceTokenRequest {
            device_id: device_id.clone(),
            timestamp_ms: ts,
            nonce,
            signature_hex: sig_hex,
        };
        if let Ok((_, resp)) = self
            .raw_send_with_failover(|http, base| {
                http.post(Self::endpoint_for(base, "/device/token"))
                    .json(&token_req)
                    .timeout(REQUEST_TIMEOUT)
            })
            .await
        {
            if resp.status().is_success() {
                if let Ok(parsed) =
                    Self::read_json_capped::<DeviceTokenResponse>(resp, MAX_AUTH_JSON_BYTES, "/device/token")
                        .await
                {
                    secrets.save_device_token(&parsed.token, parsed.expires_at_ms);
                    return Ok(parsed.token);
                }
            }
        }

        // 2. Регистрация нового устройства: challenge -> PoW (SHA-256) -> Ed25519 sign -> register
        let (_, ch_resp) = self
            .raw_send_with_failover(|http, base| {
                http.get(Self::endpoint_for(base, "/device/challenge"))
                    .timeout(REQUEST_TIMEOUT)
            })
            .await?;
        let challenge: DeviceChallengeResponse = Self::decode(ch_resp, "/device/challenge").await?;

        if challenge.difficulty_bits > crate::protocol::MAX_DEVICE_POW_DIFFICULTY_BITS {
            bail!(
                "сервер запросил чрезмерную сложность Proof-of-Work ({} бит)",
                challenge.difficulty_bits
            );
        }
        if challenge.challenge_id.len() > crate::protocol::MAX_DEVICE_POW_FIELD_LEN
            || challenge.nonce.len() > crate::protocol::MAX_DEVICE_POW_FIELD_LEN
            || device_id.len() > crate::protocol::MAX_DEVICE_POW_FIELD_LEN
        {
            bail!("сервер вернул некорректный размер полей Proof-of-Work");
        }
        let cid = challenge.challenge_id.clone();
        let cnonce = challenge.nonce.clone();
        let did = device_id.clone();
        let diff = challenge.difficulty_bits;
        let pow_nonce = tokio::task::spawn_blocking(move || {
            solve_device_pow(&cid, &cnonce, &did, diff)
        })
        .await
        .context("ошибка вычисления Proof-of-Work устройства")?;

        let reg_msg = device_register_signing_message(&device_id, &challenge.challenge_id, pow_nonce);
        let (_, pk_hex, reg_sig) = secrets.sign_device_message(reg_msg.as_bytes());
        let reg_req = DeviceRegisterRequest {
            device_id,
            public_key_hex: pk_hex,
            challenge_id: challenge.challenge_id,
            pow_nonce,
            signature_hex: reg_sig,
        };
        let (_, reg_resp) = self
            .raw_send_with_failover(|http, base| {
                http.post(Self::endpoint_for(base, "/device/register"))
                    .json(&reg_req)
                    .timeout(REQUEST_TIMEOUT)
            })
            .await?;
        let parsed: DeviceTokenResponse = Self::decode(reg_resp, "/device/register").await?;
        secrets.save_device_token(&parsed.token, parsed.expires_at_ms);
        Ok(parsed.token)
    }

    /// Возвращает `(bearer_token, optional_user_session)` для авторизованных запросов
    /// официального сервера (`vsl_acc_` с авто-refresh).
    pub async fn resolve_active_bearer(
        &self,
        explicit_session: Option<&str>,
    ) -> Result<(String, Option<String>)> {
        self.resolve_bearer_for_request("/community/ws", explicit_session, false, None)
            .await
    }

    async fn resolve_bearer_for_request(
        &self,
        path: &str,
        explicit_session: Option<&str>,
        force_refresh: bool,
        attempted_bearer: Option<&str>,
    ) -> Result<(String, Option<String>)> {
        if !self.official {
            // Сторонние серверы НИКОГДА не получают официальный токен сессии аккаунта Vessel.
            return Ok((self.token.clone(), None));
        }

        let secrets_opt = self.resolve_secrets();
        if let Some(ref secrets) = secrets_opt {
            let stored_session = secrets
                .get_named(SECRET_USER_SESSION)
                .ok()
                .flatten()
                .filter(|v| !v.trim().is_empty());
            let explicit_clean = explicit_session
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let candidate_session = match (stored_session, explicit_clean) {
                (Some(stored), _) if stored.starts_with(ACCESS_TOKEN_PREFIX) => Some(stored),
                (stored, Some(explicit)) => Some(explicit).or(stored),
                (stored, None) => stored,
            };

            // A. Активный v2 access_token
            if let Some(ref sess) = candidate_session {
                if sess.starts_with(ACCESS_TOKEN_PREFIX) {
                    let exp = secrets.get_access_expires_at_ms().unwrap_or(0);
                    let needs_refresh = force_refresh
                        || (exp > 0 && now_ms() + ACCESS_REFRESH_MARGIN_MS >= exp);
                    if !needs_refresh {
                        return Ok((sess.clone(), Some(sess.clone())));
                    }
                    if secrets.get_refresh_token().is_some() {
                        match self
                            .refresh_user_tokens_locked(secrets, force_refresh, attempted_bearer)
                            .await
                        {
                            Ok(Some(fresh)) => return Ok((fresh.clone(), Some(fresh))),
                            Ok(None) => {
                                // 401/403: сессия отозвана и очищена -> без pre-auth в vsl_dev_ не уходим
                            }
                            Err(err) => {
                                // Временный сетевой сбой или 5xx: не сбрасываем авторизованного пользователя
                                return Err(err);
                            }
                        }
                    } else if !force_refresh {
                        return Ok((sess.clone(), Some(sess.clone())));
                    }
                } else if sess.starts_with(LEGACY_SESSION_PREFIX) {
                    // B. Авто-миграция legacy v1.7.4 сессии (vsl_usr_...) -> v2 (vsl_acc_ + vsl_ref_)
                    match self.exchange_legacy_session_locked(secrets, sess).await {
                        Ok(Some(fresh)) => return Ok((fresh.clone(), Some(fresh))),
                        Ok(None) => {}
                        Err(e) => {
                            crate::dlog!("[auth] exchange-legacy fallback: {e}");
                            return Err(e);
                        }
                    }
                }
            } else if secrets.get_refresh_token().is_some() {
                match self
                    .refresh_user_tokens_locked(secrets, force_refresh, attempted_bearer)
                    .await
                {
                    Ok(Some(fresh)) => return Ok((fresh.clone(), Some(fresh))),
                    Ok(None) => {}
                    Err(err) => return Err(err),
                }
            }

            // C. Для официальных маршрутов вне pre-auth (логин/регистрация/bootstrap)
            // использование голого device-токена vsl_dev_ запрещено.
            if !Self::is_pre_auth_path(path) {
                anyhow::bail!("401 Unauthorized: Требуется вход в аккаунт Vessel");
            }

            if !force_refresh {
                if let Some((tok, exp)) = secrets.get_device_token() {
                    if now_ms() + DEVICE_REFRESH_MARGIN_MS < exp {
                        return Ok((tok, None));
                    }
                }
            }
            match self.ensure_device_token_locked(secrets, force_refresh).await {
                Ok(dev_tok) => return Ok((dev_tok, None)),
                Err(err) => {
                    crate::dlog!("[device-auth] bootstrap failed: {err}");
                    if !self.token.is_empty() {
                        return Ok((
                            self.token.clone(),
                            explicit_session.map(str::to_string),
                        ));
                    }
                    return Err(err);
                }
            }
        }

        if !Self::is_pre_auth_path(path)
            && !self.token.starts_with(ACCESS_TOKEN_PREFIX)
        {
            anyhow::bail!("401 Unauthorized: Требуется вход в аккаунт Vessel");
        }
        Ok((self.token.clone(), explicit_session.map(str::to_string)))
    }

    async fn resolve_failover_base(&self, failed_base: &str) -> Option<String> {
        #[cfg(test)]
        if let Some(ref fallback) = self.test_fallback_base {
            if !fallback.eq_ignore_ascii_case(failed_base) {
                return Some(fallback.clone());
            }
        }
        if !self.official {
            return None;
        }
        crate::config::failover_official_server_url(failed_base)
            .await
            .filter(|candidate| !candidate.eq_ignore_ascii_case(failed_base))
            .map(str::to_string)
    }

    /// Выполняет HTTP-запрос с динамическим базовым URL, индивидуальным Bearer-токеном
    /// (авто-refresh / device-bootstrap), однократным ретраем при 401 и failover на PL/EU.
    async fn execute_with_failover_auth<F>(
        &self,
        path: &str,
        session_token: Option<&str>,
        build: F,
    ) -> Result<(String, reqwest::Response, String, Option<String>)>
    where
        F: Fn(&reqwest::Client, &str) -> reqwest::RequestBuilder,
    {
        let include_creds = Self::should_attach_provider_credentials(path);
        let secrets_opt = self.resolve_secrets();
        let (bearer, resolved_session) = self
            .resolve_bearer_for_request(path, session_token, false, None)
            .await?;

        let (used_base, response) = self
            .raw_send_with_failover(|http, base| {
                self.attach_headers_with_auth(
                    build(http, base),
                    base,
                    &bearer,
                    resolved_session.as_deref(),
                    include_creds,
                    secrets_opt.as_ref(),
                )
            })
            .await?;

        let can_retry_401 = self.official
            && response.status() == reqwest::StatusCode::UNAUTHORIZED
            && !matches!(
                path,
                "/auth/login" | "/auth/register" | "/auth/change-password" | "/auth/logout"
            );

        if can_retry_401 {
            if let Ok((fresh_bearer, fresh_session)) = self
                .resolve_bearer_for_request(path, session_token, true, Some(&bearer))
                .await
            {
                if fresh_bearer != bearer {
                    let (retry_base, retry_resp) = self
                        .raw_send_with_failover(|http, base| {
                            self.attach_headers_with_auth(
                                build(http, base),
                                base,
                                &fresh_bearer,
                                fresh_session.as_deref(),
                                include_creds,
                                secrets_opt.as_ref(),
                            )
                        })
                        .await?;
                    return Ok((retry_base, retry_resp, fresh_bearer, fresh_session));
                }
            }
        }

        Ok((used_base, response, bearer, resolved_session))
    }

    async fn execute_with_failover<F>(
        &self,
        path: &str,
        session_token: Option<&str>,
        build: F,
    ) -> Result<(String, reqwest::Response)>
    where
        F: Fn(&reqwest::Client, &str) -> reqwest::RequestBuilder,
    {
        let (base, resp, _, _) = self
            .execute_with_failover_auth(path, session_token, build)
            .await?;
        Ok((base, resp))
    }

    async fn get_json<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, String)],
    ) -> Result<T> {
        self.get_user_json(path, None, query).await
    }

    async fn get_user_json<T: DeserializeOwned>(
        &self,
        path: &str,
        session_token: Option<&str>,
        query: &[(&str, String)],
    ) -> Result<T> {
        let (_, response) = self
            .execute_with_failover(path, session_token, |http, base| {
                let request = http.get(Self::endpoint_for(base, path)).timeout(REQUEST_TIMEOUT);
                query
                    .iter()
                    .fold(request, |acc, (key, value)| acc.query(&[(*key, &**value)]))
            })
            .await?;
        Self::decode(response, path).await
    }

    async fn post_json<B: serde::Serialize, T: DeserializeOwned>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<T> {
        self.post_user_json(path, None, body).await
    }

    async fn post_user_json<B: serde::Serialize, T: DeserializeOwned>(
        &self,
        path: &str,
        session_token: Option<&str>,
        body: &B,
    ) -> Result<T> {
        self.post_user_json_with_timeout(path, session_token, body, REQUEST_TIMEOUT)
            .await
    }

    async fn post_user_json_with_timeout<B: serde::Serialize, T: DeserializeOwned>(
        &self,
        path: &str,
        session_token: Option<&str>,
        body: &B,
        timeout: Duration,
    ) -> Result<T> {
        let (_, response) = self
            .execute_with_failover(path, session_token, |http, base| {
                http.post(Self::endpoint_for(base, path))
                    .json(body)
                    .timeout(timeout)
            })
            .await?;
        Self::decode(response, path).await
    }

    async fn read_error_snippet(response: reqwest::Response) -> String {
        let Some(bytes) =
            crate::provider::download::read_response_bytes_capped(response, MAX_ERROR_BODY_BYTES)
                .await
        else {
            return String::new();
        };
        let text = String::from_utf8_lossy(&bytes);
        text.lines()
            .next()
            .unwrap_or("")
            .trim()
            .chars()
            .take(256)
            .collect()
    }

    async fn read_json_capped<T: DeserializeOwned>(
        response: reqwest::Response,
        max_bytes: usize,
        path: &str,
    ) -> Result<T> {
        let bytes = crate::provider::download::read_response_bytes_capped(response, max_bytes)
            .await
            .with_context(|| {
                format!("Vessel Server вернул слишком большой или оборванный ответ для {path}")
            })?;
        serde_json::from_slice::<T>(&bytes)
            .with_context(|| format!("Vessel Server вернул неожиданный ответ для {path}"))
    }

    async fn post_user_empty<B: serde::Serialize>(
        &self,
        path: &str,
        session_token: Option<&str>,
        body: Option<&B>,
    ) -> Result<()> {
        let (_, response) = self
            .execute_with_failover(path, session_token, |http, base| {
                let mut request = http
                    .post(Self::endpoint_for(base, path))
                    .timeout(REQUEST_TIMEOUT);
                if let Some(b) = body {
                    request = request.json(b);
                }
                request
            })
            .await?;
        let status = response.status();
        if !status.is_success() {
            let detail = Self::read_error_snippet(response).await;
            bail!("Vessel Server [{status}] {path}: {detail}");
        }
        Ok(())
    }

    async fn decode<T: DeserializeOwned>(response: reqwest::Response, path: &str) -> Result<T> {
        let status = response.status();
        if !status.is_success() {
            let detail = Self::read_error_snippet(response).await;
            bail!("Vessel Server [{status}] {path}: {detail}");
        }
        let cap = if path.starts_with("/auth/")
            || path.starts_with("/device/")
            || path == "/capabilities"
        {
            MAX_AUTH_JSON_BYTES
        } else {
            MAX_SERVER_JSON_BYTES
        };
        Self::read_json_capped(response, cap, path).await
    }

    /// Быстрая неавторизованная проверка доступности `/api/v1/health` (с failover на резервный узел).
    pub async fn health_check(&self) -> bool {
        match self
            .raw_send_with_failover(|http, base| {
                http.get(Self::endpoint_for(base, "/health"))
                    .timeout(Duration::from_secs(4))
            })
            .await
        {
            Ok((_, resp)) if resp.status().is_success() => true,
            Ok((failed_base, _)) => {
                if let Some(fallback_base) = self.resolve_failover_base(&failed_base).await {
                    if Self::is_secure_base_url(&fallback_base)
                        && let Ok(resp) = self
                            .http
                            .get(Self::endpoint_for(&fallback_base, "/health"))
                            .timeout(Duration::from_secs(4))
                            .send()
                            .await
                        && resp.status().is_success()
                    {
                        if self.official {
                            crate::config::mark_official_server_healthy(&fallback_base);
                        }
                        return true;
                    }
                }
                false
            }
            Err(_) => false,
        }
    }

    pub async fn info(&self) -> Result<ServerInfo> {
        // через execute_with_failover(): обязательный Authorization: Bearer + failover
        self.get_json("/capabilities", &[]).await
    }

    /// Проверяет пользовательский ключ/cookie провайдера строго на сервере (только для авторизованного аккаунта).
    pub async fn probe_provider(
        &self,
        kind: ProviderKind,
        credential: &str,
    ) -> Result<crate::protocol::ProbeProviderResponse> {
        let path = format!("/providers/{}/probe", kind_segment(kind));
        let body = crate::protocol::ProbeProviderRequest {
            credential: credential.to_string(),
        };
        self.post_json(&path, &body).await
    }

    pub async fn search(
        &self,
        provider: ProviderKind,
        query: &str,
        cursor: Option<&str>,
    ) -> Result<SearchPage> {
        let mut pairs = vec![("q", query.to_string())];
        if let Some(cursor) = cursor {
            pairs.push(("cursor", cursor.to_string()));
        }
        let path = format!("/providers/{}/search", kind_segment(provider));
        let response: PageResponse = self
            .get_json(
                &path,
                &pairs
                    .iter()
                    .map(|(k, v)| (*k, v.clone()))
                    .collect::<Vec<_>>(),
            )
            .await?;
        Ok(response.page)
    }

    pub async fn search_collections(
        &self,
        provider: ProviderKind,
        query: &str,
        kind: CollectionKind,
    ) -> Result<Vec<CollectionItem>> {
        let path = format!("/providers/{}/collections", kind_segment(provider));
        let response: CollectionsResponse = self
            .get_json(
                &path,
                &[
                    ("q", query.to_string()),
                    ("type", collection_segment(kind).to_string()),
                ],
            )
            .await?;
        Ok(response.items)
    }

    pub async fn artist_profile(&self, provider: ProviderKind, id: &str) -> Result<ArtistProfile> {
        let path = format!(
            "/providers/{}/artists/{}",
            kind_segment(provider),
            urlencoding(id)
        );
        let response: ProfileResponse = self.get_json(&path, &[]).await?;
        Ok(response.profile)
    }

    pub async fn artist_all_tracks(
        &self,
        provider: ProviderKind,
        id: &str,
    ) -> Result<Vec<TrackRef>> {
        let path = format!(
            "/providers/{}/artists/{}/tracks",
            kind_segment(provider),
            urlencoding(id)
        );
        let response: TracksResponse = self.get_json(&path, &[]).await?;
        Ok(response.tracks)
    }

    pub async fn related(
        &self,
        target_provider: Option<ProviderKind>,
        track: &TrackRef,
        limit: usize,
    ) -> Result<Vec<TrackRef>> {
        let response: TracksResponse = self
            .post_json(
                "/tracks/related",
                &RelatedRequest {
                    track: track.clone(),
                    limit,
                    target_provider,
                },
            )
            .await?;
        Ok(response.tracks)
    }

    pub async fn import_playlist(
        &self,
        provider: ProviderKind,
        url: &str,
    ) -> Result<ImportedPlaylist> {
        let path = format!("/providers/{}/playlists/import", kind_segment(provider));
        let response: ImportedPlaylistResponse = self
            .post_json(
                &path,
                &ImportPlaylistRequest {
                    url: url.to_string(),
                },
            )
            .await?;
        Ok(response.playlist)
    }

    pub async fn personal_wave(
        &self,
        provider: ProviderKind,
        limit: usize,
    ) -> Result<Vec<TrackRef>> {
        let path = format!("/providers/{}/wave", kind_segment(provider));
        let response: TracksResponse = self
            .get_json(&path, &[("limit", limit.to_string())])
            .await?;
        Ok(response.tracks)
    }

    pub async fn liked_tracks(
        &self,
        provider: ProviderKind,
        profile_url: Option<&str>,
    ) -> Result<Vec<TrackRef>> {
        let path = format!("/providers/{}/liked", kind_segment(provider));
        let response: TracksResponse = self
            .post_json(
                &path,
                &LikedRequest {
                    profile_url: profile_url.map(str::to_string),
                },
            )
            .await?;
        Ok(response.tracks)
    }

    /// Разрешает источник воспроизведения. Если сервер выставил `relay_path`
    /// — подменяем URL на серверный релей и прокидываем Authorization.
    pub async fn playback_source(
        &self,
        track: &TrackRef,
        prefer_relay: bool,
    ) -> Result<PlaybackSource> {
        self.playback_source_with_preferred(track, prefer_relay, None).await
    }

    /// Разрешает источник воспроизведения с явным указанием желаемого источника
    /// звука для метаданных (`"auto"` | `"youtube_music"` | `"deezer"`).
    pub async fn playback_source_with_preferred(
        &self,
        track: &TrackRef,
        prefer_relay: bool,
        preferred_source: Option<String>,
    ) -> Result<PlaybackSource> {
        let path = format!(
            "/providers/{}/playback/resolve",
            kind_segment(track.provider)
        );
        let body = ResolveSourceRequest {
            track: track.clone(),
            prefer_relay,
            preferred_source,
        };
        let (resolved_base, raw_response, active_bearer, active_session) = self
            .execute_with_failover_auth(&path, None, |http, base| {
                http.post(Self::endpoint_for(base, &path))
                    .json(&body)
                    .timeout(REQUEST_TIMEOUT)
            })
            .await?;
        let response: ResolveSourceResponse = Self::decode(raw_response, &path).await?;
        let mut source = response.source;
        if let Some(relay_path) = response.relay_path {
            if !relay_path.starts_with("/api/v1/s/")
                || relay_path.contains("://")
                || relay_path.contains("..")
                || relay_path.contains('\\')
            {
                bail!("Vessel Server вернул недопустимый relay_path");
            }
            let base_parsed =
                Url::parse(&resolved_base).context("некорректный базовый URL сервера")?;
            let url = Url::parse(&format!("{resolved_base}{relay_path}"))
                .context("Vessel Server вернул некорректный relay_path")?;
            if url.scheme() != base_parsed.scheme()
                || url.host_str() != base_parsed.host_str()
                || url.port_or_known_default() != base_parsed.port_or_known_default()
            {
                bail!("relay_path изменяет origin сервера");
            }
            source.url = url;
            source.headers.clear();
            source.headers.insert(
                "Authorization".to_string(),
                format!("Bearer {active_bearer}"),
            );
            if self.official {
                if let Some(session) = active_session {
                    source
                        .headers
                        .insert(crate::protocol::USER_SESSION_HEADER.to_string(), session);
                }
            }
        } else {
            // Запрет file://, smb://, приватных IP и открытого HTTP от удалённого сервера
            let allow_debug_local = cfg!(any(test, debug_assertions))
                && source.url.scheme() == "http"
                && matches!(
                    source.url.host_str(),
                    Some("127.0.0.1" | "localhost" | "[::1]" | "::1")
                );
            if source.url.scheme() != "https" && !allow_debug_local {
                bail!(
                    "удалённый сервер вернул небезопасный источник аудио ({})",
                    source.url.scheme()
                );
            }
            crate::config::validate_public_url(
                source.url.as_str(),
                !allow_debug_local,
                allow_debug_local,
            )
            .await
            .context("удалённый сервер вернул недопустимый адрес потока")?;
            // Строгий белый список заголовков для прямых CDN-ссылок от удалённого сервера:
            // исключает утечку Authorization/Cookie/Host/Proxy-Authorization/x-vessel-* и CRLF-инъекции.
            source.headers.retain(|k, v| {
                is_allowed_external_stream_header(k) && !v.contains(['\r', '\n', '\0'])
            });
        }
        Ok(source)
    }

    /// Требует HTTPS для передачи паролей, сессий и ключей на удалённый сервер
    /// (для локальной отладки/тестов в debug разрешён loopback: localhost / 127.0.0.1 / ::1).
    fn ensure_secure_transport(&self) -> Result<()> {
        let base = self.base_url();
        let parsed = Url::parse(base).context("некорректный URL сервера Vessel")?;
        if parsed.scheme() == "https" {
            return Ok(());
        }
        let is_loopback = matches!(
            parsed.host_str(),
            Some("127.0.0.1" | "localhost" | "[::1]" | "::1")
        );
        if cfg!(any(test, debug_assertions)) && parsed.scheme() == "http" && is_loopback {
            return Ok(());
        }
        bail!("небезопасное подключение ({base}): для авторизации требуется HTTPS")
    }

    // -----------------------------------------------------------------------
    // Auth & Captcha
    // -----------------------------------------------------------------------

    pub async fn auth_captcha(&self) -> Result<CaptchaChallenge> {
        self.ensure_secure_transport()?;
        self.get_json("/auth/captcha", &[]).await
    }

    pub async fn auth_register(&self, req: &RegisterRequest) -> Result<AuthResponse> {
        self.ensure_secure_transport()?;
        self.post_json("/auth/register", req).await
    }

    pub async fn auth_login(&self, req: &LoginRequest) -> Result<AuthResponse> {
        self.ensure_secure_transport()?;
        self.post_json("/auth/login", req).await
    }

    pub async fn auth_session(&self, token: &str) -> Result<SessionResponse> {
        self.ensure_secure_transport()?;
        self.get_user_json("/auth/session", Some(token), &[]).await
    }

    pub async fn auth_sessions(&self, token: &str) -> Result<ActiveSessionsResponse> {
        self.ensure_secure_transport()?;
        self.get_user_json("/auth/sessions", Some(token), &[]).await
    }

    pub async fn auth_revoke_session(&self, token: &str, session_id: &str) -> Result<bool> {
        self.ensure_secure_transport()?;
        let path = format!("/auth/sessions/{}", urlencoding(session_id));
        let (_, response) = self
            .execute_with_failover(&path, Some(token), |http, base| {
                http.delete(Self::endpoint_for(base, &path))
                    .timeout(REQUEST_TIMEOUT)
            })
            .await?;
        let val: serde_json::Value = Self::decode(response, &path).await?;
        Ok(val.get("ok").and_then(|v| v.as_bool()).unwrap_or(false))
    }

    pub async fn auth_logout(&self, token: &str) -> Result<()> {
        self.ensure_secure_transport()?;
        self.post_user_empty::<()>("/auth/logout", Some(token), None)
            .await
    }

    pub async fn auth_logout_all(&self, token: &str) -> Result<()> {
        self.ensure_secure_transport()?;
        self.post_user_empty::<()>("/auth/logout-all", Some(token), None)
            .await
    }

    pub async fn auth_change_password(
        &self,
        token: &str,
        req: &crate::protocol::ChangePasswordRequest,
    ) -> Result<()> {
        self.ensure_secure_transport()?;
        let _: serde_json::Value = self
            .post_user_json("/auth/change-password", Some(token), req)
            .await?;
        Ok(())
    }

    // -----------------------------------------------------------------------
    // User Storage & Sync
    // -----------------------------------------------------------------------

    pub async fn user_profile(&self, token: &str) -> Result<UserInfo> {
        self.get_user_json("/user/profile", Some(token), &[]).await
    }

    pub async fn user_update_profile(
        &self,
        token: &str,
        req: &UpdateProfileRequest,
    ) -> Result<UserInfo> {
        self.post_user_json("/user/profile", Some(token), req).await
    }

    pub async fn user_library(&self, token: &str) -> Result<UserLibraryResponse> {
        self.get_user_json("/user/library", Some(token), &[]).await
    }

    pub async fn user_library_toggle(
        &self,
        token: &str,
        req: &ToggleLikeRequest,
    ) -> Result<ToggleLikeResponse> {
        self.post_user_json("/user/library/toggle", Some(token), req)
            .await
    }

    pub async fn user_playlists(&self, token: &str) -> Result<UserPlaylistsResponse> {
        self.get_user_json("/user/playlists", Some(token), &[])
            .await
    }

    pub async fn user_playlists_save(&self, token: &str, req: &SavePlaylistRequest) -> Result<()> {
        self.post_user_empty("/user/playlists/save", Some(token), Some(req))
            .await
    }

    pub async fn user_playlists_delete(
        &self,
        token: &str,
        req: &DeletePlaylistRequest,
    ) -> Result<()> {
        self.post_user_empty("/user/playlists/delete", Some(token), Some(req))
            .await
    }

    pub async fn user_history(&self, token: &str) -> Result<UserLibraryResponse> {
        self.get_user_json("/user/history", Some(token), &[]).await
    }

    pub async fn user_migrate(&self, token: &str, req: &MigrateDataRequest) -> Result<()> {
        self.post_user_empty("/user/migrate", Some(token), Some(req))
            .await
    }

    pub async fn user_settings(
        &self,
        token: &str,
    ) -> Result<crate::protocol::UserSettingsResponse> {
        self.get_user_json("/user/settings", Some(token), &[]).await
    }

    pub async fn user_settings_save(
        &self,
        token: &str,
        req: &crate::protocol::SaveUserSettingsRequest,
    ) -> Result<crate::protocol::SaveUserSettingsResponse> {
        self.post_user_json("/user/settings", Some(token), req)
            .await
    }

    pub async fn user_followed_artists(
        &self,
        token: &str,
    ) -> Result<crate::protocol::UserFollowedArtistsResponse> {
        self.get_user_json("/user/artists", Some(token), &[]).await
    }

    pub async fn user_follow_artist(
        &self,
        token: &str,
        req: &crate::protocol::FollowArtistRequest,
    ) -> Result<()> {
        self.post_user_empty("/user/artists/follow", Some(token), Some(req))
            .await
    }

    pub async fn user_unfollow_artist(
        &self,
        token: &str,
        req: &crate::protocol::UnfollowArtistRequest,
    ) -> Result<()> {
        self.post_user_empty("/user/artists/unfollow", Some(token), Some(req))
            .await
    }

    pub async fn user_sync_artists(
        &self,
        token: &str,
        req: &crate::protocol::SyncArtistsRequest,
    ) -> Result<crate::protocol::SyncArtistsResponse> {
        self.post_user_json("/user/artists/sync", Some(token), req)
            .await
    }

    // -----------------------------------------------------------------------
    // Vault & User Provider Credentials (Этап 6.5.1.D)
    // -----------------------------------------------------------------------

    pub async fn user_credentials(
        &self,
        session_token: &str,
    ) -> Result<crate::protocol::UserCredentialsResponse, VaultTransportError> {
        self.ensure_secure_transport()
            .map_err(|e| VaultTransportError::Network(e.to_string()))?;
        let (_, response) = self
            .execute_with_failover("/user/credentials", Some(session_token), |http, base| {
                http.get(Self::endpoint_for(base, "/user/credentials"))
                    .timeout(REQUEST_TIMEOUT)
            })
            .await
            .map_err(|e| VaultTransportError::Network(e.to_string()))?;

        let status = response.status();
        if status == reqwest::StatusCode::UNAUTHORIZED {
            return Err(VaultTransportError::Unauthorized);
        }
        if status == reqwest::StatusCode::CONFLICT {
            return Err(VaultTransportError::Conflict);
        }
        if status == reqwest::StatusCode::SERVICE_UNAVAILABLE {
            return Err(VaultTransportError::ServiceUnavailable);
        }
        if !status.is_success() {
            let detail = Self::read_error_snippet(response).await;
            return Err(VaultTransportError::Server { status, detail });
        }
        Self::read_json_capped::<crate::protocol::UserCredentialsResponse>(
            response,
            MAX_AUTH_JSON_BYTES,
            "/user/credentials",
        )
        .await
        .map_err(|e| VaultTransportError::Decode(e.to_string()))
    }

    pub async fn user_credentials_save(
        &self,
        session_token: &str,
        req: &crate::protocol::SaveUserCredentialRequest,
    ) -> Result<crate::protocol::SaveUserCredentialResponse, VaultTransportError> {
        self.ensure_secure_transport()
            .map_err(|e| VaultTransportError::Network(e.to_string()))?;
        let (_, response) = self
            .execute_with_failover("/user/credentials", Some(session_token), |http, base| {
                http.put(Self::endpoint_for(base, "/user/credentials"))
                    .json(req)
                    .timeout(REQUEST_TIMEOUT)
            })
            .await
            .map_err(|e| VaultTransportError::Network(e.to_string()))?;

        let status = response.status();
        if status == reqwest::StatusCode::UNAUTHORIZED {
            return Err(VaultTransportError::Unauthorized);
        }
        if status == reqwest::StatusCode::CONFLICT {
            return Err(VaultTransportError::Conflict);
        }
        if status == reqwest::StatusCode::SERVICE_UNAVAILABLE {
            return Err(VaultTransportError::ServiceUnavailable);
        }
        if !status.is_success() {
            let detail = Self::read_error_snippet(response).await;
            return Err(VaultTransportError::Server { status, detail });
        }
        Self::read_json_capped::<crate::protocol::SaveUserCredentialResponse>(
            response,
            MAX_AUTH_JSON_BYTES,
            "/user/credentials",
        )
        .await
        .map_err(|e| VaultTransportError::Decode(e.to_string()))
    }

    pub async fn user_credentials_delete(
        &self,
        session_token: &str,
        provider: &str,
    ) -> Result<crate::protocol::DeleteUserCredentialResponse, VaultTransportError> {
        self.ensure_secure_transport()
            .map_err(|e| VaultTransportError::Network(e.to_string()))?;
        let path = format!("/user/credentials/{}", urlencoding(provider));
        let (_, response) = self
            .execute_with_failover(&path, Some(session_token), |http, base| {
                http.delete(Self::endpoint_for(base, &path))
                    .timeout(REQUEST_TIMEOUT)
            })
            .await
            .map_err(|e| VaultTransportError::Network(e.to_string()))?;

        let status = response.status();
        if status == reqwest::StatusCode::UNAUTHORIZED {
            return Err(VaultTransportError::Unauthorized);
        }
        if status == reqwest::StatusCode::CONFLICT {
            return Err(VaultTransportError::Conflict);
        }
        if status == reqwest::StatusCode::SERVICE_UNAVAILABLE {
            return Err(VaultTransportError::ServiceUnavailable);
        }
        if !status.is_success() {
            let detail = Self::read_error_snippet(response).await;
            return Err(VaultTransportError::Server { status, detail });
        }
        Self::read_json_capped::<crate::protocol::DeleteUserCredentialResponse>(
            response,
            MAX_AUTH_JSON_BYTES,
            &path,
        )
        .await
        .map_err(|e| VaultTransportError::Decode(e.to_string()))
    }

    pub async fn genius_artist(&self, name: &str) -> Result<GeniusArtistResponse> {
        let pairs = [("q", name.to_string())];
        self.get_json("/genius/artist", &pairs).await
    }

    pub async fn lyrics(
        &self,
        track_name: Option<&str>,
        artist_name: Option<&str>,
        album_name: Option<&str>,
        duration: Option<f64>,
        q: Option<&str>,
        search: Option<bool>,
    ) -> Result<serde_json::Value> {
        let mut pairs: Vec<(&str, String)> = Vec::new();
        if let Some(t) = track_name {
            pairs.push(("track_name", t.to_string()));
        }
        if let Some(a) = artist_name {
            pairs.push(("artist_name", a.to_string()));
        }
        if let Some(al) = album_name {
            pairs.push(("album_name", al.to_string()));
        }
        if let Some(d) = duration {
            pairs.push(("duration", d.to_string()));
        }
        if let Some(query) = q {
            pairs.push(("q", query.to_string()));
        }
        if let Some(s) = search {
            pairs.push(("search", s.to_string()));
        }
        self.get_json("/lyrics", &pairs).await
    }

    pub async fn report_now_playing(&self, track: &TrackRef) -> Result<()> {
        self.post_user_empty("/platform/now-playing", None, Some(track))
            .await
    }

    pub async fn platform_now_playing(&self) -> Result<Vec<TrackRef>> {
        self.get_json("/platform/now-playing", &[]).await
    }

    pub async fn platform_charts(
        &self,
        limit: usize,
    ) -> Result<crate::protocol::PlatformChartsResponse> {
        let clamped = limit.clamp(1, 50);
        let pairs = [("limit", clamped.to_string())];
        self.get_json("/platform/charts", &pairs).await
    }

    pub async fn public_playlist(
        &self,
        playlist_id: &str,
    ) -> Result<crate::protocol::PublicPlaylistResponse> {
        let parsed = uuid::Uuid::parse_str(playlist_id.trim())
            .context("некорректный идентификатор плейлиста")?;
        let path = format!("/platform/playlists/{parsed}");
        self.get_json(&path, &[]).await
    }

    pub async fn send_telemetry_batch(
        &self,
        req: &crate::protocol::TelemetryBatchRequest,
    ) -> Result<crate::protocol::TelemetryBatchResponse> {
        self.post_user_json("/telemetry/batch", None, req).await
    }

    pub async fn wave_start(
        &self,
        req: &crate::protocol::ServerWaveStartRequest,
    ) -> Result<crate::protocol::ServerWaveChunkResponse> {
        self.post_user_json_with_timeout("/wave/start", None, req, Duration::from_secs(30))
            .await
    }

    pub async fn wave_next(
        &self,
        req: &crate::protocol::ServerWaveNextRequest,
    ) -> Result<crate::protocol::ServerWaveChunkResponse> {
        self.post_user_json_with_timeout("/wave/next", None, req, Duration::from_secs(25))
            .await
    }

    pub async fn home_recommendations(
        &self,
        req: &crate::protocol::ServerHomeRecommendationsRequest,
    ) -> Result<crate::protocol::ServerHomeRecommendationsResponse> {
        self.post_user_json_with_timeout(
            "/recommendations/home",
            None,
            req,
            Duration::from_secs(30),
        )
        .await
    }

    pub async fn explore_recommendations(
        &self,
        req: &crate::protocol::ServerExploreRequest,
    ) -> Result<crate::protocol::ServerExploreResponse> {
        self.post_user_json_with_timeout(
            "/recommendations/explore",
            None,
            req,
            Duration::from_secs(30),
        )
        .await
    }

    pub async fn user_taste(&self) -> Result<crate::protocol::UserTasteResponse> {
        self.get_user_json("/user/taste", None, &[]).await
    }

    pub async fn set_taste_preference(
        &self,
        req: &crate::protocol::SetTastePreferenceRequest,
    ) -> Result<crate::protocol::UserTasteResponse> {
        self.post_user_json("/user/taste/preferences", None, req)
            .await
    }

    pub async fn user_stats(&self, period: &str) -> Result<crate::protocol::UserStatsResponse> {
        let query = [("period", period.to_string())];
        self.get_user_json("/user/stats", None, &query).await
    }

    pub async fn exclude_track(
        &self,
        req: &crate::protocol::ExcludeTrackRequest,
    ) -> Result<crate::protocol::ExcludeTrackResponse> {
        self.post_user_json("/user/taste/exclude", None, req).await
    }

    pub async fn unexclude_track(
        &self,
        req: &crate::protocol::ExcludeTrackRequest,
    ) -> Result<()> {
        self.post_user_empty("/user/taste/unexclude", None, Some(req))
            .await
    }

    pub async fn exclude_artist(
        &self,
        req: &crate::protocol::ExcludeArtistRequest,
    ) -> Result<crate::protocol::ExcludeArtistResponse> {
        self.post_user_json("/user/taste/exclude-artist", None, req)
            .await
    }

    pub async fn track_station(
        &self,
        req: &crate::protocol::ServerTrackStationRequest,
    ) -> Result<crate::protocol::ServerWaveChunkResponse> {
        self.post_user_json_with_timeout("/wave/station", None, req, Duration::from_secs(30))
            .await
    }

    // --- Community: Friends, Rooms, Chat, Listeners ---

    pub async fn community_overview(&self) -> Result<crate::protocol::CommunityOverviewResponse> {
        self.get_user_json("/community/overview", None, &[]).await
    }

    pub async fn community_presence_heartbeat(
        &self,
        current_track: Option<TrackRef>,
    ) -> Result<()> {
        let req = crate::protocol::CommunityPresenceHeartbeatRequest { current_track };
        self.post_user_empty("/community/presence/heartbeat", None, Some(&req))
            .await
    }

    pub async fn community_friends_search(
        &self,
        query: &str,
    ) -> Result<crate::protocol::CommunityUsersSearchResponse> {
        let q = [("q", query.to_string())];
        self.get_user_json("/community/friends/search", None, &q)
            .await
    }

    pub async fn community_friends_request(
        &self,
        req: &crate::protocol::SendFriendRequestBody,
    ) -> Result<String> {
        let val: serde_json::Value = self
            .post_user_json("/community/friends/request", None, req)
            .await?;
        Ok(val
            .get("status")
            .and_then(|v| v.as_str())
            .unwrap_or("sent")
            .to_string())
    }

    pub async fn community_friends_accept(&self, user_id: &str) -> Result<()> {
        let req = crate::protocol::FriendTargetBody {
            user_id: user_id.to_string(),
        };
        self.post_user_empty("/community/friends/accept", None, Some(&req))
            .await
    }

    pub async fn community_friends_remove(&self, user_id: &str) -> Result<()> {
        let req = crate::protocol::FriendTargetBody {
            user_id: user_id.to_string(),
        };
        self.post_user_empty("/community/friends/remove", None, Some(&req))
            .await
    }

    pub async fn community_room_create(
        &self,
        req: &crate::protocol::CreateRoomRequest,
    ) -> Result<crate::protocol::RoomResponse> {
        self.post_user_json("/community/rooms", None, req).await
    }

    pub async fn community_room_join(
        &self,
        req: &crate::protocol::JoinRoomRequest,
    ) -> Result<crate::protocol::RoomResponse> {
        self.post_user_json("/community/rooms/join", None, req).await
    }

    pub async fn community_room_get(&self, room_id: &str) -> Result<crate::protocol::RoomResponse> {
        self.get_user_json(
            &format!("/community/rooms/{}", urlencoding(room_id)),
            None,
            &[],
        )
        .await
    }

    pub async fn community_room_leave(&self, room_id: &str) -> Result<()> {
        self.post_user_empty::<serde_json::Value>(
            &format!("/community/rooms/{}/leave", urlencoding(room_id)),
            None,
            None,
        )
        .await
    }

    pub async fn community_room_close(&self, room_id: &str) -> Result<()> {
        self.post_user_empty::<serde_json::Value>(
            &format!("/community/rooms/{}/close", urlencoding(room_id)),
            None,
            None,
        )
        .await
    }

    pub async fn community_room_host_sync(
        &self,
        room_id: &str,
        req: &crate::protocol::RoomHostSyncRequest,
    ) -> Result<crate::protocol::RoomPlaybackState> {
        self.post_user_json(
            &format!("/community/rooms/{}/sync", urlencoding(room_id)),
            None,
            req,
        )
        .await
    }

    pub async fn community_room_chat(
        &self,
        room_id: &str,
        text: &str,
    ) -> Result<crate::protocol::RoomChatMessage> {
        let req = crate::protocol::RoomChatSendRequest {
            text: text.to_string(),
        };
        self.post_user_json(
            &format!("/community/rooms/{}/chat", urlencoding(room_id)),
            None,
            &req,
        )
        .await
    }

    pub async fn community_room_suggest(
        &self,
        room_id: &str,
        track: &TrackRef,
    ) -> Result<crate::protocol::RoomTrackSuggestion> {
        let req = crate::protocol::RoomSuggestTrackRequest {
            track: track.clone(),
        };
        self.post_user_json(
            &format!("/community/rooms/{}/suggest", urlencoding(room_id)),
            None,
            &req,
        )
        .await
    }

    pub async fn community_room_decide_suggestion(
        &self,
        room_id: &str,
        suggestion_id: &str,
        approve: bool,
        play_immediately: bool,
    ) -> Result<Option<TrackRef>> {
        let req = crate::protocol::RoomDecideSuggestionRequest {
            approve,
            play_immediately,
        };
        let val: serde_json::Value = self
            .post_user_json(
                &format!(
                    "/community/rooms/{}/suggestions/{}/decide",
                    urlencoding(room_id),
                    urlencoding(suggestion_id)
                ),
                None,
                &req,
            )
            .await?;
        Ok(val
            .get("approved_track")
            .and_then(|v| serde_json::from_value::<TrackRef>(v.clone()).ok()))
    }

    pub async fn community_room_kick(
        &self,
        room_id: &str,
        user_id: &str,
    ) -> Result<crate::protocol::RoomResponse> {
        let req = crate::protocol::RoomUserActionRequest {
            user_id: user_id.to_string(),
        };
        self.post_user_json(
            &format!("/community/rooms/{}/kick", urlencoding(room_id)),
            None,
            &req,
        )
        .await
    }

    pub async fn community_room_transfer(
        &self,
        room_id: &str,
        user_id: &str,
    ) -> Result<crate::protocol::RoomResponse> {
        let req = crate::protocol::RoomUserActionRequest {
            user_id: user_id.to_string(),
        };
        self.post_user_json(
            &format!("/community/rooms/{}/transfer", urlencoding(room_id)),
            None,
            &req,
        )
        .await
    }

    pub async fn community_user_profile(
        &self,
        user_id: &str,
        period: Option<&str>,
    ) -> Result<crate::protocol::CommunityUserProfileResponse> {
        let mut query = Vec::new();
        if let Some(p) = period.map(str::trim).filter(|s| !s.is_empty()) {
            query.push(("period", p.to_string()));
        }
        self.get_user_json(
            &format!("/community/users/{}/profile", urlencoding(user_id)),
            None,
            &query,
        )
        .await
    }
}

fn is_allowed_external_stream_header(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "range"
            | "referer"
            | "origin"
            | "user-agent"
            | "accept"
            | "accept-language"
            | "accept-encoding"
    )
}

fn urlencoding(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                String::from(byte as char)
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

fn provider_site(kind: ProviderKind) -> Url {
    let raw = match kind {
        ProviderKind::SoundCloud => "https://soundcloud.com",
        ProviderKind::YandexMusic => "https://music.yandex.ru",
        ProviderKind::Deezer => "https://www.deezer.com",
        ProviderKind::Spotify => "https://open.spotify.com",
        ProviderKind::YouTubeMusic => "https://music.youtube.com",
        ProviderKind::Local => "file:///",
    };
    Url::parse(raw).expect("статический URL правильный")
}

/// Провайдер, делегирующий MusicProvider на Vessel Server.
#[derive(Clone, Debug)]
pub struct ServerProvider {
    kind: ProviderKind,
    client: ServerClient,
    preferred_source: Option<String>,
}

impl ServerProvider {
    pub fn new(kind: ProviderKind, client: ServerClient) -> Self {
        Self {
            kind,
            client,
            preferred_source: None,
        }
    }

    pub fn with_preferred_source(
        kind: ProviderKind,
        client: ServerClient,
        preferred_source: Option<String>,
    ) -> Self {
        Self {
            kind,
            client,
            preferred_source,
        }
    }

    pub fn client(&self) -> &ServerClient {
        &self.client
    }

    pub fn set_preferred_source(&mut self, preferred: Option<String>) {
        self.preferred_source = preferred;
    }
}

#[async_trait]
impl MusicProvider for ServerProvider {
    fn kind(&self) -> ProviderKind {
        self.kind
    }

    fn is_remote(&self) -> bool {
        true
    }

    fn attribution(&self) -> crate::provider::Attribution {
        crate::provider::Attribution {
            label: format!("{} · Vessel Server", self.kind.label()),
            url: provider_site(self.kind),
        }
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    async fn search(&self, query: &str, cursor: Option<&str>) -> Result<SearchPage> {
        self.client.search(self.kind, query, cursor).await
    }

    async fn search_collections(
        &self,
        query: &str,
        kind: CollectionKind,
    ) -> Result<Vec<CollectionItem>> {
        self.client.search_collections(self.kind, query, kind).await
    }

    async fn artist_profile(&self, artist_id: &str) -> Result<ArtistProfile> {
        self.client.artist_profile(self.kind, artist_id).await
    }

    async fn artist_all_tracks(&self, artist_id: &str) -> Result<Vec<TrackRef>> {
        self.client.artist_all_tracks(self.kind, artist_id).await
    }

    async fn import_playlist(&self, url: &Url) -> Result<ImportedPlaylist> {
        self.client
            .import_playlist(self.kind, &url.to_string())
            .await
    }

    async fn related(&self, track: &TrackRef, limit: usize) -> Result<Vec<TrackRef>> {
        self.client.related(Some(self.kind), track, limit).await
    }

    async fn personal_wave(&self, limit: usize) -> Result<Vec<TrackRef>> {
        self.client.personal_wave(self.kind, limit).await
    }

    async fn liked_tracks(&self, profile_url: Option<&str>) -> Result<Vec<TrackRef>> {
        self.client.liked_tracks(self.kind, profile_url).await
    }

    async fn playback_source(&self, track: &TrackRef) -> Result<PlaybackSource> {
        // Офлайн и повторные прослушивания: локальный кэш важнее сервера
        if let Some(cached) = crate::provider::cache::cached_source(track) {
            return Ok(cached);
        }
        self.client
            .playback_source_with_preferred(track, true, self.preferred_source.clone())
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn official_client_stays_official_without_compile_time_env() {
        let client =
            ServerClient::official_with_secrets("https://local-official.example.test", "", None)
                .unwrap();
        assert!(client.is_official());
    }

    #[tokio::test]
    async fn failover_retries_playback_resolve_and_rewrites_relay_to_fallback_base() {
        // Занимаем и сразу освобождаем локальный порт — имитация недоступного primary-сервера (RST/refused).
        let dead_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let dead_addr = dead_listener.local_addr().unwrap();
        drop(dead_listener);

        let fallback_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let fallback_addr = fallback_listener.local_addr().unwrap();
        let fallback_base = format!("http://{fallback_addr}");

        let response_payload = serde_json::to_string(&ResolveSourceResponse {
            source: PlaybackSource {
                url: Url::parse("https://cdn.example.com/audio.mp3").unwrap(),
                headers: Default::default(),
                mime_type: Some("audio/mpeg".to_string()),
                supports_range: true,
                expires_at_ms: None,
                capability: crate::model::PlaybackCapability::Full,
                duration_ms: Some(180_000),
                content_length: None,
            },
            relay_path: Some("/api/v1/s/eu-relay-token".to_string()),
        })
        .unwrap();

        tokio::spawn(async move {
            if let Ok((mut sock, _)) = fallback_listener.accept().await {
                let mut buf = [0u8; 4096];
                let _ = sock.read(&mut buf).await;
                let http_resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    response_payload.len(),
                    response_payload
                );
                let _ = sock.write_all(http_resp.as_bytes()).await;
                let _ = sock.shutdown().await;
            }
        });

        let mut client = ServerClient::new(&format!("http://{dead_addr}"), "test-token").unwrap();
        client.test_fallback_base = Some(fallback_base.clone());

        let track = TrackRef {
            provider: ProviderKind::Deezer,
            id: "123".to_string(),
            title: "Test".to_string(),
            artists: vec!["Artist".to_string()],
            duration_ms: Some(180_000),
            artwork_url: None,
            web_url: Url::parse("https://www.deezer.com/track/123").unwrap(),
            capability: crate::model::PlaybackCapability::Full,
            genres: Vec::new(),
            explicit: false,
            drm: false,
            isrc: None,
            origin: crate::model::TrackOrigin::Original,
            album_url: None,
            album_title: None,
        };

        let resolved = client.playback_source(&track, true).await.unwrap();
        assert_eq!(
            resolved.url.as_str(),
            format!("{fallback_base}/api/v1/s/eu-relay-token")
        );
        assert_eq!(
            resolved.headers.get("Authorization").map(String::as_str),
            Some("Bearer test-token")
        );
    }

    #[tokio::test]
    async fn official_client_blocks_device_token_on_streaming_routes() {
        assert!(ServerClient::is_pre_auth_path("/capabilities"));
        assert!(ServerClient::is_pre_auth_path("/auth/captcha"));
        assert!(ServerClient::is_pre_auth_path("/auth/login"));
        assert!(ServerClient::is_pre_auth_path("/auth/register"));
        assert!(!ServerClient::is_pre_auth_path("/providers/youtube_music/search"));
        assert!(!ServerClient::is_pre_auth_path("/providers/spotify/probe"));
        assert!(!ServerClient::is_pre_auth_path("/s/abc"));
        assert!(!ServerClient::is_pre_auth_path("/lyrics"));

        let temp = tempfile::tempdir().unwrap();
        let secrets = SecretStore::file_only(temp.path().join("secrets.json"));
        // Эмулируем наличие только device-токена vsl_dev_ (без vsl_acc_ сессии).
        secrets.save_device_token("vsl_dev_fake_token", i64::MAX / 2);
        let client = ServerClient::official_with_secrets(
            "https://vessel.example.test",
            "",
            Some(secrets),
        )
        .unwrap();

        let err = client
            .search(ProviderKind::YouTubeMusic, "test", None)
            .await
            .unwrap_err();
        assert!(
            format!("{err:#}").contains("Требуется вход в аккаунт Vessel"),
            "unexpected error: {err:#}"
        );
    }
}
