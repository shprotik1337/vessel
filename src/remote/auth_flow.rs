use anyhow::{Context, Result, bail};

use super::{
    ACCESS_REFRESH_MARGIN_MS, DEVICE_REFRESH_MARGIN_MS, MAX_AUTH_JSON_BYTES, REQUEST_TIMEOUT,
    ServerClient, default_device_label, now_ms, official_device_auth_lock, official_user_auth_lock,
};
use crate::{
    protocol::{
        ACCESS_TOKEN_PREFIX, AuthResponse, DeviceChallengeResponse, DeviceRegisterRequest,
        DeviceTokenRequest, DeviceTokenResponse, ExchangeLegacySessionRequest,
        LEGACY_SESSION_PREFIX, RefreshTokenRequest, device_register_signing_message,
        device_token_signing_message, solve_device_pow,
    },
    secrets::{SECRET_USER_SESSION, SecretStore},
};

impl ServerClient {
    pub(super) async fn refresh_user_tokens_locked(
        &self,
        secrets: &SecretStore,
        force: bool,
        attempted_bearer: Option<&str>,
    ) -> Result<Option<String>> {
        let _guard = official_user_auth_lock().lock().await;
        let start_gen = crate::session_guard::current_account_generation();
        if self
            .bound_account_generation
            .is_some_and(|exp| exp != start_gen)
        {
            bail!("сессия аккаунта изменилась");
        }
        if let Some(cur) = secrets
            .get_named_async(SECRET_USER_SESSION)
            .await
            .ok()
            .flatten()
            .filter(|t| t.starts_with(ACCESS_TOKEN_PREFIX))
        {
            if crate::session_guard::current_account_generation() != start_gen {
                bail!("сессия аккаунта изменилась");
            }
            // Дедупликация конкурентных 401-ретраев: если другой поток УЖЕ обновил токен
            // пока мы ждали official_auth_lock, не шлём повторный /auth/refresh (иначе replay-отзыв!).
            if force {
                if let Some(attempted) = attempted_bearer {
                    if cur != attempted {
                        return Ok(Some(cur));
                    }
                }
            } else {
                let exp = secrets.get_access_expires_at_ms_async().await.unwrap_or(0);
                if exp == 0 || now_ms() + ACCESS_REFRESH_MARGIN_MS < exp {
                    return Ok(Some(cur));
                }
            }
        }
        let Some(refresh_token) = secrets.get_refresh_token_async().await else {
            return Ok(None);
        };
        let body = RefreshTokenRequest { refresh_token };
        // Неидемпотентный POST /auth/refresh нельзя ретраить на другой узел через failover:
        // при потере ответа после ротации на primary повтор на PL/EU спровоцирует replay-отзыв всей семьи сессий.
        let (_, resp) = self
            .raw_send_single_node(|http, base| {
                http.post(Self::endpoint_for(base, "/auth/refresh"))
                    .json(&body)
                    .timeout(REQUEST_TIMEOUT)
            })
            .await?;
        let status = resp.status();
        // КРИТИЧНО: только 401 Unauthorized означает отозванную/протухшую сессию.
        // 403 Forbidden (WAF/прокси/geo-блок) НЕ должен разлогинивать пользователя.
        if status == reqwest::StatusCode::UNAUTHORIZED {
            crate::dlog!("[auth] refresh token rejected ({status}), clearing local user session");
            let secrets_bg = secrets.clone();
            crate::session_guard::with_vault_sync_blocking(move |guard| {
                if guard.current_generation() == start_gen {
                    let _ = secrets_bg.clear_user_auth_tokens();
                }
            })
            .await;
            return Ok(None);
        }
        if !status.is_success() {
            bail!("auth/refresh returned {status}");
        }
        let auth_resp: AuthResponse =
            Self::read_json_capped(resp, MAX_AUTH_JSON_BYTES, "/auth/refresh").await?;
        let secrets_bg = secrets.clone();
        let resp_bg = auth_resp.clone();
        let saved = crate::session_guard::with_vault_sync_blocking(move |guard| {
            if guard.current_generation() != start_gen {
                return false;
            }
            secrets_bg.save_auth_response(&resp_bg).is_ok()
        })
        .await;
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
        let _guard = official_user_auth_lock().lock().await;
        let start_gen = crate::session_guard::current_account_generation();
        // Возможно, другой параллельный запрос уже обменял legacy-сессию
        if let Some(cur) = secrets
            .get_named_async(SECRET_USER_SESSION)
            .await
            .ok()
            .flatten()
            .filter(|t| t.starts_with(ACCESS_TOKEN_PREFIX))
        {
            return Ok(Some(cur));
        }
        let body = ExchangeLegacySessionRequest {
            installation_id: Some(secrets.ensure_installation_id_async().await),
            device_label: Some(default_device_label()),
        };
        let (_, resp) = self
            .raw_send_single_node(|http, base| {
                http.post(Self::endpoint_for(base, "/auth/exchange-legacy"))
                    .header(crate::protocol::USER_SESSION_HEADER, legacy_token.trim())
                    .json(&body)
                    .timeout(REQUEST_TIMEOUT)
            })
            .await?;
        let status = resp.status();
        if status == reqwest::StatusCode::UNAUTHORIZED {
            let secrets_bg = secrets.clone();
            crate::session_guard::with_vault_sync_blocking(move |guard| {
                if guard.current_generation() == start_gen {
                    let _ = secrets_bg.clear_user_auth_tokens();
                }
            })
            .await;
            return Ok(None);
        }
        if !status.is_success() {
            bail!("auth/exchange-legacy returned {status}");
        }
        let auth_resp: AuthResponse =
            Self::read_json_capped(resp, MAX_AUTH_JSON_BYTES, "/auth/exchange-legacy").await?;
        let secrets_bg = secrets.clone();
        let resp_bg = auth_resp.clone();
        let saved = crate::session_guard::with_vault_sync_blocking(move |guard| {
            if guard.current_generation() != start_gen {
                return false;
            }
            secrets_bg.save_auth_response(&resp_bg).is_ok()
        })
        .await;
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
        let _guard = official_device_auth_lock().lock().await;
        if !force {
            if let Some((tok, exp)) = secrets.get_device_token_async().await {
                if now_ms() + DEVICE_REFRESH_MARGIN_MS < exp {
                    return Ok(tok);
                }
            }
        }

        // 1. Быстрый путь: обновление токена уже зарегистрированного устройства (Ed25519 без PoW)
        let ts = now_ms();
        let nonce = uuid::Uuid::new_v4().simple().to_string();
        let (device_id, _, _) = secrets.ensure_device_keypair_async().await?;
        let token_msg = device_token_signing_message(&device_id, ts, &nonce);
        let (_, _, sig_hex) = secrets
            .sign_device_message_async(token_msg.into_bytes())
            .await?;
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
                    secrets
                        .save_device_token_async(parsed.token.clone(), parsed.expires_at_ms)
                        .await;
                    return Ok(parsed.token);
                }
            }
        }

        // 2. Регистрация нового устройства: challenge -> PoW (SHA-256) -> Ed25519 sign -> register
        // Запоминаем `challenge_base`, чтобы отправить /device/register строго на тот же узел,
        // который выдал `challenge_id` (исключает 400 при переключении ACTIVE_SERVER_INDEX за время PoW).
        let (challenge_base, ch_resp) = self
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
        let (_, pk_hex, reg_sig) = secrets
            .sign_device_message_async(reg_msg.into_bytes())
            .await?;
        let reg_req = DeviceRegisterRequest {
            device_id,
            public_key_hex: pk_hex,
            challenge_id: challenge.challenge_id,
            pow_nonce,
            signature_hex: reg_sig,
        };
        // Регистрация устройства привязана к выданному challenge_id на конкретном узле `challenge_base` —
        // без failover-повтора и без смены узла даже при переключении ACTIVE_SERVER_INDEX во время PoW.
        if !Self::is_secure_base_url(&challenge_base) {
            bail!("небезопасный URL сервера для регистрации устройства ({challenge_base})");
        }
        let reg_resp = self
            .http
            .post(Self::endpoint_for(&challenge_base, "/device/register"))
            .json(&reg_req)
            .timeout(REQUEST_TIMEOUT)
            .send()
            .await
            .with_context(|| format!("не удалось отправить /device/register на {challenge_base}"))?;
        let parsed: DeviceTokenResponse = Self::decode(reg_resp, "/device/register").await?;
        secrets
            .save_device_token_async(parsed.token.clone(), parsed.expires_at_ms)
            .await;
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

    pub(super) async fn resolve_bearer_for_request(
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

        if let Some(bound_gen) = self.bound_account_generation {
            if crate::session_guard::current_account_generation() != bound_gen {
                return Err(anyhow::anyhow!(super::RemoteError::Unauthorized {
                    path: path.to_string(),
                    detail: "Сессия аккаунта изменилась".to_string(),
                }));
            }
        }

        if self.explicit_token_only {
            let explicit = explicit_session
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| self.token.trim());
            if !Self::is_pre_auth_path(path)
                && !explicit.starts_with(ACCESS_TOKEN_PREFIX)
                && !explicit.starts_with(LEGACY_SESSION_PREFIX)
            {
                return Err(anyhow::anyhow!(super::RemoteError::Unauthorized {
                    path: path.to_string(),
                    detail: "Требуется вход в аккаунт Vessel".to_string(),
                }));
            }
            let user_session = (!explicit.is_empty()).then(|| explicit.to_string());
            return Ok((explicit.to_string(), user_session));
        }

        let secrets_opt = self.resolve_secrets();
        // На pre-auth маршрутах `/auth/login` и `/auth/register` НИКОГДА не подставляем
        // `SECRET_USER_SESSION` предыдущего аккаунта и не запускаем его refresh —
        // пропускаем только блоки A/B и переходим к получению `vsl_dev_...` ниже.
        let bypass_user_session = matches!(path, "/auth/login" | "/auth/register");
        if let Some(ref secrets) = secrets_opt {
            if !bypass_user_session {
            let stored_session = secrets
                .get_named_async(SECRET_USER_SESSION)
                .await
                .ok()
                .flatten()
                .filter(|v| !v.trim().is_empty());
            let explicit_clean = explicit_session
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            // КРИТИЧНО: если вызывающая сторона передала явный session_token (v2 или legacy),
            // и он отличается от текущего `stored_session` в SecretStore (смена аккаунта A→B),
            // НИКОГДА не подменяем его `stored_session` нового пользователя — ни на первой попытке, ни на 401-ретрае!
            let explicit_differs_from_stored = matches!(
                (&stored_session, &explicit_clean),
                (Some(stored), Some(explicit)) if stored != explicit
            );
            if explicit_differs_from_stored {
                if force_refresh {
                    bail!("сессия аккаунта изменилась, повтор запроса отменён");
                }
                if let Some(explicit) = explicit_clean {
                    return Ok((explicit.clone(), Some(explicit)));
                }
            }
            let candidate_session = match (stored_session, explicit_clean) {
                (_, Some(explicit)) if explicit.starts_with(ACCESS_TOKEN_PREFIX) && !force_refresh => {
                    Some(explicit)
                }
                (Some(stored), _) if stored.starts_with(ACCESS_TOKEN_PREFIX) => Some(stored),
                (stored, Some(explicit)) => Some(explicit).or(stored),
                (stored, None) => stored,
            };

            // A. Активный v2 access_token
            if let Some(ref sess) = candidate_session {
                if sess.starts_with(ACCESS_TOKEN_PREFIX) {
                    if explicit_differs_from_stored && !force_refresh {
                        return Ok((sess.clone(), Some(sess.clone())));
                    }
                    let exp = secrets.get_access_expires_at_ms_async().await.unwrap_or(0);
                    let needs_refresh = force_refresh
                        || (exp > 0 && now_ms() + ACCESS_REFRESH_MARGIN_MS >= exp);
                    if !needs_refresh {
                        return Ok((sess.clone(), Some(sess.clone())));
                    }
                    if secrets.get_refresh_token_async().await.is_some() {
                        match self
                            .refresh_user_tokens_locked(secrets, force_refresh, attempted_bearer)
                            .await
                        {
                            Ok(Some(fresh)) => return Ok((fresh.clone(), Some(fresh))),
                            Ok(None) => {
                                // 401: сессия отозвана и очищена -> без pre-auth в vsl_dev_ не уходим
                            }
                            Err(err) => {
                                // Временный сетевой сбой или 5xx/403: не сбрасываем авторизованного пользователя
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
            } else if secrets.get_refresh_token_async().await.is_some() {
                match self
                    .refresh_user_tokens_locked(secrets, force_refresh, attempted_bearer)
                    .await
                {
                    Ok(Some(fresh)) => return Ok((fresh.clone(), Some(fresh))),
                    Ok(None) => {}
                    Err(err) => return Err(err),
                }
            }
            }

            // C. Для официальных маршрутов вне pre-auth (логин/регистрация/bootstrap)
            // использование голого device-токена vsl_dev_ запрещено.
            if !Self::is_pre_auth_path(path) {
                return Err(anyhow::anyhow!(super::RemoteError::Unauthorized {
                    path: path.to_string(),
                    detail: "Требуется вход в аккаунт Vessel".to_string(),
                }));
            }

            if !force_refresh {
                if let Some((tok, exp)) = secrets.get_device_token_async().await {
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
            return Err(anyhow::anyhow!(super::RemoteError::Unauthorized {
                path: path.to_string(),
                detail: "Требуется вход в аккаунт Vessel".to_string(),
            }));
        }
        Ok((self.token.clone(), explicit_session.map(str::to_string)))
    }
}
