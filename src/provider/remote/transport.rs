use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use serde::de::DeserializeOwned;
use url::Url;

use super::{
    MAX_AUTH_JSON_BYTES, MAX_ERROR_BODY_BYTES, MAX_SERVER_JSON_BYTES, REQUEST_TIMEOUT,
    ServerClient,
};
use crate::{
    protocol::{API_PREFIX, CREDENTIALS_HEADER},
    secrets::SecretStore,
};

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
                let credentials = crate::credentials::collect_credentials_for_target(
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

    pub(super) async fn read_error_snippet(response: reqwest::Response) -> String {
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

    pub(super) async fn read_json_capped<T: DeserializeOwned>(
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
            bail!("Vessel Server [{status}] {path}: {detail}");
        }
        Ok(())
    }

    pub(super) async fn delete_user_json<T: DeserializeOwned>(
        &self,
        path: &str,
        session_token: Option<&str>,
    ) -> Result<T> {
        let (_, response) = self
            .execute_with_failover(path, session_token, |http, base| {
                http.delete(Self::endpoint_for(base, path))
                    .timeout(REQUEST_TIMEOUT)
            })
            .await?;
        Self::decode(response, path).await
    }

    pub(super) async fn delete_user_empty(
        &self,
        path: &str,
        session_token: Option<&str>,
    ) -> Result<()> {
        let (_, response) = self
            .execute_with_failover(path, session_token, |http, base| {
                http.delete(Self::endpoint_for(base, path))
                    .timeout(REQUEST_TIMEOUT)
            })
            .await?;
        let status = response.status();
        if !status.is_success() {
            let detail = Self::read_error_snippet(response).await;
            bail!("Vessel Server [{status}] {path}: {detail}");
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
            bail!("Vessel Server [{status}] {path}: {detail}");
        }
        crate::provider::download::read_response_bytes_capped(response, max_bytes)
            .await
            .with_context(|| format!("слишком большой или оборванный медиа-ответ для {path}"))
    }

    pub(super) async fn decode<T: DeserializeOwned>(response: reqwest::Response, path: &str) -> Result<T> {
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
