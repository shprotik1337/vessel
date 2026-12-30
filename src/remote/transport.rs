use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use serde::de::DeserializeOwned;
use url::Url;

use super::{
    MAX_AUTH_JSON_BYTES, MAX_ERROR_BODY_BYTES, MAX_SERVER_JSON_BYTES, REQUEST_TIMEOUT, RemoteError,
    ServerClient,
};
use crate::{
    protocol::{API_PREFIX, CREDENTIALS_HEADER},
    secrets::SecretStore,
};

/// Предвычисленные заголовки для HTTP-запроса (собраны асинхронно вне Tokio worker-потоков,
/// чтобы `attach_headers_with_auth` никогда не блокировал event loop на keyring/DPAPI/диске).
#[derive(Default)]
struct PreparedAuthHeaders {
    device_id: Option<String>,
    /// Полный заголовок `x-vessel-credentials` (для скомпилированного официального сервера).
    credentials_official: Option<String>,
    /// Ограниченный заголовок `x-vessel-credentials` (без локальных чувствительных токенов).
    credentials_basic: Option<String>,
}

impl ServerClient {
    pub(super) fn endpoint_for(base: &str, path: &str) -> String {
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

    pub(super) fn is_secure_base_url(base: &str) -> bool {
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

    pub(super) fn resolve_secrets(&self) -> Option<SecretStore> {
        if self.explicit_token_only {
            return None;
        }
        if let Some(ref s) = self.secrets {
            return Some(s.clone());
        }
        #[cfg(feature = "desktop-client")]
        if self.official {
            if let Ok(paths) = crate::config::AppPaths::discover() {
                return Some(SecretStore::new(paths.secrets_file));
            }
        }
        None
    }

    async fn prepare_auth_headers(
        &self,
        include_credentials: bool,
        secrets_opt: Option<&SecretStore>,
    ) -> PreparedAuthHeaders {
        let Some(secrets) = secrets_opt else {
            return PreparedAuthHeaders::default();
        };
        if !self.official {
            // Для стороннего сервера с `scoped_provider` разрешаем передачу ТОЛЬКО учётных данных
            // одного привязанного провайдера (никогда не сливаем ключи остальных платформ).
            let Some(scoped) = self.scoped_provider else {
                return PreparedAuthHeaders::default();
            };
            if !include_credentials {
                return PreparedAuthHeaders::default();
            }
            let secrets_bg = secrets.clone();
            let scoped_enc = tokio::task::spawn_blocking(move || {
                let mut creds = crate::credentials::collect_credentials(&secrets_bg);
                if scoped != crate::model::ProviderKind::SoundCloud {
                    creds.soundcloud_client_id = None;
                    creds.soundcloud_oauth_token = None;
                }
                if scoped != crate::model::ProviderKind::YandexMusic {
                    creds.yandex_token = None;
                }
                if scoped != crate::model::ProviderKind::Deezer {
                    creds.deezer_arl = None;
                }
                if scoped != crate::model::ProviderKind::Spotify {
                    creds.spotify_sp_dc = None;
                }
                // Чувствительные локальные секреты YouTube/Spotify refresh никогда не шлются сторонним серверам.
                creds.youtube_cookie = None;
                creds.youtube_oauth_refresh = None;
                creds.spotify_oauth_refresh = None;
                (!creds.is_empty()).then(|| creds.encode().ok()).flatten()
            })
            .await
            .unwrap_or(None);
            return PreparedAuthHeaders {
                device_id: None,
                credentials_official: None,
                credentials_basic: scoped_enc,
            };
        }
        let device_id = secrets.ensure_installation_id_async().await;
        if !include_credentials {
            return PreparedAuthHeaders {
                device_id: Some(device_id),
                credentials_official: None,
                credentials_basic: None,
            };
        }
        let secrets_bg = secrets.clone();
        let (credentials_official, credentials_basic) = tokio::task::spawn_blocking(move || {
            let full = crate::credentials::collect_credentials(&secrets_bg);
            let full_enc = (!full.is_empty()).then(|| full.encode().ok()).flatten();
            let mut basic = full;
            basic.youtube_cookie = None;
            basic.youtube_oauth_refresh = None;
            basic.spotify_oauth_refresh = None;
            let basic_enc = (!basic.is_empty()).then(|| basic.encode().ok()).flatten();
            (full_enc, basic_enc)
        })
        .await
        .unwrap_or((None, None));
        PreparedAuthHeaders {
            device_id: Some(device_id),
            credentials_official,
            credentials_basic,
        }
    }

    fn attach_headers_with_auth(
        &self,
        mut request: reqwest::RequestBuilder,
        target_base: &str,
        bearer: &str,
        session_token: Option<&str>,
        include_credentials: bool,
        prepared: &PreparedAuthHeaders,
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
            if let Some(ref device_id) = prepared.device_id {
                request = request.header(crate::protocol::DEVICE_ID_HEADER, device_id.as_str());
            }
            // На официальный сервер передаём x-vessel-credentials для эндпоинтов провайдеров/рекомендаций,
            // причём youtube_cookie/oauth_refresh отправляются ТОЛЬКО на скомпилированный официальный сервер.
            if include_credentials {
                let encoded = if crate::config::is_official_server_url(target_base) {
                    prepared.credentials_official.as_deref()
                } else {
                    prepared.credentials_basic.as_deref()
                };
                if let Some(encoded) = encoded {
                    request = request.header(CREDENTIALS_HEADER, encoded);
                }
            }
        } else if include_credentials && self.scoped_provider.is_some() {
            if let Some(encoded) = prepared.credentials_basic.as_deref() {
                request = request.header(CREDENTIALS_HEADER, encoded);
            }
        }
        request
    }

    /// Отправляет неидемпотентный запрос (например, ротацию refresh-токена) строго на активный узел
    /// без автоматического failover-ретрая.
    pub(super) async fn raw_send_single_node<F>(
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
        let response = build(&self.http, &primary_base)
            .send()
            .await
            .map_err(|err| anyhow!(RemoteError::Network(err.to_string())))?;
        if self.official && !response.status().is_server_error() {
            crate::config::mark_official_server_healthy(&primary_base);
        }
        Ok((primary_base, response))
    }

    pub(super) async fn raw_send_with_failover<F>(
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
                let status = response.status();
                // 502/504 с заголовком `x-request-id` означает, что сам Vessel Server жив,
                // а таймаут/ошибка пришли от внешнего провайдера (Deezer/Spotify/Yandex) — не роняем узел.
                let is_gateway_failure = matches!(status.as_u16(), 502 | 503 | 504)
                    && !(matches!(status.as_u16(), 502 | 504)
                        && response.headers().contains_key("x-request-id"));
                if is_gateway_failure
                    && let Some(fallback_base) = self.resolve_failover_base(&primary_base).await
                    && Self::is_secure_base_url(&fallback_base)
                {
                    crate::dlog!(
                        "[remote] failover retry on HTTP {}: {} -> {}",
                        status.as_u16(),
                        primary_base,
                        fallback_base
                    );
                    if let Ok(fallback_resp) = build(&self.http, &fallback_base).send().await {
                        if self.official && !fallback_resp.status().is_server_error() {
                            crate::config::mark_official_server_healthy(&fallback_base);
                        }
                        return Ok((fallback_base, fallback_resp));
                    }
                }
                if self.official && !status.is_server_error() {
                    crate::config::mark_official_server_healthy(&primary_base);
                }
                Ok((primary_base, response))
            }
            Err(first_error) => {
                if let Some(fallback_base) = self.resolve_failover_base(&primary_base).await {
                    if !Self::is_secure_base_url(&fallback_base) {
                        return Err(anyhow!(RemoteError::Network(format!(
                            "{primary_base}: {first_error}; резервный URL не использует HTTPS"
                        ))));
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
                        Err(second_error) => Err(anyhow!(RemoteError::Network(format!(
                            "{primary_base}: {first_error}; {fallback_base}: {second_error}"
                        )))),
                    };
                }
                Err(anyhow!(RemoteError::Network(first_error.to_string())))
            }
        }
    }

    pub(super) async fn resolve_failover_base(&self, failed_base: &str) -> Option<String> {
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
    pub(super) async fn execute_with_failover_auth<F>(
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
        let prepared = self
            .prepare_auth_headers(include_creds, secrets_opt.as_ref())
            .await;

        let (used_base, response) = self
            .raw_send_with_failover(|http, base| {
                self.attach_headers_with_auth(
                    build(http, base),
                    base,
                    &bearer,
                    resolved_session.as_deref(),
                    include_creds,
                    &prepared,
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
                                &prepared,
                            )
                        })
                        .await?;
                    return Ok((retry_base, retry_resp, fresh_bearer, fresh_session));
                }
            }
        }

        Ok((used_base, response, bearer, resolved_session))
    }

    /// Выполняет неидемпотентный мутирующий запрос строго на один узел (без авто-failover на PL/EU),
    /// сохраняя авторизацию Bearer и однократный retry после 401 refresh.
    pub(super) async fn execute_mutating<F>(
        &self,
        path: &str,
        session_token: Option<&str>,
        build: F,
    ) -> Result<(String, reqwest::Response)>
    where
        F: Fn(&reqwest::Client, &str) -> reqwest::RequestBuilder,
    {
        let include_creds = Self::should_attach_provider_credentials(path);
        let secrets_opt = self.resolve_secrets();
        let (bearer, resolved_session) = self
            .resolve_bearer_for_request(path, session_token, false, None)
            .await?;
        let prepared = self
            .prepare_auth_headers(include_creds, secrets_opt.as_ref())
            .await;

        let (used_base, response) = self
            .raw_send_single_node(|http, base| {
                self.attach_headers_with_auth(
                    build(http, base),
                    base,
                    &bearer,
                    resolved_session.as_deref(),
                    include_creds,
                    &prepared,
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
                        .raw_send_single_node(|http, base| {
                            self.attach_headers_with_auth(
                                build(http, base),
                                base,
                                &fresh_bearer,
                                fresh_session.as_deref(),
                                include_creds,
                                &prepared,
                            )
                        })
                        .await?;
                    return Ok((retry_base, retry_resp));
                }
            }
        }

        Ok((used_base, response))
    }

    pub(super) async fn execute_with_failover<F>(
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

    pub(super) async fn get_json<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, String)],
    ) -> Result<T> {
        self.get_user_json(path, None, query).await
    }

    pub(super) async fn get_user_json<T: DeserializeOwned>(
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

    pub(super) async fn post_json<B: serde::Serialize, T: DeserializeOwned>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<T> {
        self.post_user_json(path, None, body).await
    }

    pub(super) async fn post_user_json<B: serde::Serialize, T: DeserializeOwned>(
        &self,
        path: &str,
        session_token: Option<&str>,
        body: &B,
    ) -> Result<T> {
        self.post_user_json_with_timeout(path, session_token, body, REQUEST_TIMEOUT)
            .await
    }

    pub(super) async fn post_user_json_with_timeout<B: serde::Serialize, T: DeserializeOwned>(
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

    /// Неидемпотентный POST (без авто-failover на другой узел: toggle, chat, publish, login/register).
    pub(super) async fn post_json_mutating<B: serde::Serialize, T: DeserializeOwned>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<T> {
        self.post_user_json_mutating_with_timeout(path, None, body, REQUEST_TIMEOUT)
            .await
    }

    pub(super) async fn post_user_json_mutating<B: serde::Serialize, T: DeserializeOwned>(
        &self,
        path: &str,
        session_token: Option<&str>,
        body: &B,
    ) -> Result<T> {
        self.post_user_json_mutating_with_timeout(path, session_token, body, REQUEST_TIMEOUT)
            .await
    }

    pub(super) async fn post_user_json_mutating_with_timeout<
        B: serde::Serialize,
        T: DeserializeOwned,
    >(
        &self,
        path: &str,
        session_token: Option<&str>,
        body: &B,
        timeout: Duration,
    ) -> Result<T> {
        let (_, response) = self
            .execute_mutating(path, session_token, |http, base| {
                http.post(Self::endpoint_for(base, path))
                    .json(body)
                    .timeout(timeout)
            })
            .await?;
        Self::decode(response, path).await
    }

    pub(super) async fn post_user_empty_mutating<B: serde::Serialize>(
        &self,
        path: &str,
        session_token: Option<&str>,
        body: Option<&B>,
    ) -> Result<()> {
        let (_, response) = self
            .execute_mutating(path, session_token, |http, base| {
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
            return Err(anyhow!(RemoteError::from_status(status, path, detail)));
        }
        Ok(())
    }

    pub(super) async fn read_error_snippet(response: reqwest::Response) -> String {
        let Some(bytes) =
            crate::media::download::read_response_bytes_capped(response, MAX_ERROR_BODY_BYTES)
                .await
        else {
            return String::new();
        };
        if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&bytes) {
            if let Some(detail) = json
                .get("detail")
                .or_else(|| json.get("error"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                return detail.chars().take(256).collect();
            }
        }
        let text = String::from_utf8_lossy(&bytes);
        text.lines()
            .next()
            .unwrap_or("")
            .trim()
            .chars()
            .take(256)
            .collect()
    }

    pub(super) async fn read_json_capped<T: DeserializeOwned>(
        response: reqwest::Response,
        max_bytes: usize,
        path: &str,
    ) -> Result<T> {
        let bytes = crate::media::download::read_response_bytes_capped(response, max_bytes)
            .await
            .ok_or_else(|| {
                anyhow!(RemoteError::Decode {
                    path: path.to_string(),
                    detail: "слишком большой или оборванный ответ".to_string(),
                })
            })?;
        serde_json::from_slice::<T>(&bytes).map_err(|e| {
            anyhow!(RemoteError::Decode {
                path: path.to_string(),
                detail: e.to_string(),
            })
        })
    }

    pub(super) async fn post_user_empty_header<B: serde::Serialize>(
        &self,
        path: &str,
        session_token: Option<&str>,
        body: Option<&B>,
        header_name: &str,
    ) -> Result<Option<String>> {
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
            return Err(anyhow!(RemoteError::from_status(status, path, detail)));
        }
        let val = response
            .headers()
            .get(header_name)
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        Ok(val)
    }

    pub(super) async fn post_user_empty<B: serde::Serialize>(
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
            return Err(anyhow!(RemoteError::from_status(status, path, detail)));
        }
        Ok(())
    }

    pub(super) async fn delete_user_json_mutating<T: DeserializeOwned>(
        &self,
        path: &str,
        session_token: Option<&str>,
    ) -> Result<T> {
        let (_, response) = self
            .execute_mutating(path, session_token, |http, base| {
                http.delete(Self::endpoint_for(base, path))
                    .timeout(REQUEST_TIMEOUT)
            })
            .await?;
        Self::decode(response, path).await
    }

    pub(super) async fn delete_user_empty_mutating(
        &self,
        path: &str,
        session_token: Option<&str>,
    ) -> Result<()> {
        let (_, response) = self
            .execute_mutating(path, session_token, |http, base| {
                http.delete(Self::endpoint_for(base, path))
                    .timeout(REQUEST_TIMEOUT)
            })
            .await?;
        let status = response.status();
        if !status.is_success() {
            let detail = Self::read_error_snippet(response).await;
            return Err(anyhow!(RemoteError::from_status(status, path, detail)));
        }
        Ok(())
    }

    pub(super) async fn get_user_bytes_capped(
        &self,
        path: &str,
        session_token: Option<&str>,
        max_bytes: usize,
    ) -> Result<Vec<u8>> {
        let (_, response) = self
            .execute_with_failover(path, session_token, |http, base| {
                http.get(Self::endpoint_for(base, path))
                    .timeout(Duration::from_secs(20))
            })
            .await?;
        let status = response.status();
        if !status.is_success() {
            let detail = Self::read_error_snippet(response).await;
            return Err(anyhow!(RemoteError::from_status(status, path, detail)));
        }
        crate::media::download::read_response_bytes_capped(response, max_bytes)
            .await
            .ok_or_else(|| {
                anyhow!(RemoteError::Decode {
                    path: path.to_string(),
                    detail: "слишком большой или оборванный медиа-ответ".to_string(),
                })
            })
    }

    pub(super) async fn decode<T: DeserializeOwned>(response: reqwest::Response, path: &str) -> Result<T> {
        let status = response.status();
        if !status.is_success() {
            let detail = Self::read_error_snippet(response).await;
            return Err(anyhow!(RemoteError::from_status(status, path, detail)));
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

    /// Требует HTTPS для передачи паролей, сессий и ключей на удалённый сервер
    /// (для локальной отладки/тестов в debug разрешён loopback: localhost / 127.0.0.1 / ::1).
    pub(super) fn ensure_secure_transport(&self) -> Result<()> {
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
}
