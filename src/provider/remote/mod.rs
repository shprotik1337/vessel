//! Vessel Server как провайдер: `ServerClient` (HTTP-транспорт `/api/v1`) и
//! `ServerProvider` — реализация `MusicProvider` поверх удалённого сервера.
//!
//! Ключевой приём: сервер использует те же реализации провайдеров, что и
//! локальный режим, поэтому нормализованные DTO (`TrackRef`, `SearchPage`,
//! `PlaybackSource`…) идентичны и клиентский код не различает источник.

mod auth_flow;
mod auth_user;
mod catalog;
mod community;
mod server_provider;
mod telemetry;
mod transport;
#[cfg(test)]
mod tests;

pub use server_provider::ServerProvider;

use std::time::Duration;

use anyhow::{Context, Result};
use url::Url;

use crate::{
    model::ProviderKind,
    protocol::API_PREFIX,
    secrets::SecretStore,
};

pub(super) const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
pub(super) const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
pub(super) const OFFICIAL_CONNECT_TIMEOUT: Duration = Duration::from_secs(4);
pub(super) const ACCESS_REFRESH_MARGIN_MS: i64 = 120_000;
pub(super) const DEVICE_REFRESH_MARGIN_MS: i64 = 300_000;
pub(super) const MAX_SERVER_JSON_BYTES: usize = 16 * 1024 * 1024;
pub(super) const MAX_AUTH_JSON_BYTES: usize = 2 * 1024 * 1024;
pub(super) const MAX_ERROR_BODY_BYTES: usize = 16 * 1024;

pub(super) fn official_auth_lock() -> &'static tokio::sync::Mutex<()> {
    static LOCK: std::sync::OnceLock<tokio::sync::Mutex<()>> = std::sync::OnceLock::new();
    LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

pub(super) fn now_ms() -> i64 {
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

pub(super) fn shared_http_client(fast_connect: bool) -> Result<reqwest::Client> {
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

pub(super) fn urlencoding(value: &str) -> String {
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
    pub(super) base: String,
    pub(super) token: String,
    /// `true` для официального Vessel Server: URL читается динамически из
    /// `active_official_server_url()` и при сетевом сбое автоматически
    /// переключается на резервный PL/EU сервер.
    pub(super) official: bool,
    /// Для сторонних серверов (`official == false`): ограничивает передачу
    /// `x-vessel-credentials` строго одним выбранным провайдером.
    pub(super) scoped_provider: Option<ProviderKind>,
    /// Локальные секреты клиента: из них каждый запрос собирает учётные
    /// данные пользователя (`x-vessel-credentials`) — сервер работает под
    /// аккаунтом клиента, а не под своими.
    pub(super) secrets: Option<SecretStore>,
    pub(super) http: reqwest::Client,
    #[cfg(test)]
    pub(super) test_fallback_base: Option<String>,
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
}
