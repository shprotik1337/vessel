use anyhow::{Context, Result, bail};

use super::{
    ACCESS_REFRESH_MARGIN_MS, DEVICE_REFRESH_MARGIN_MS, MAX_AUTH_JSON_BYTES, REQUEST_TIMEOUT,
    ServerClient, default_device_label, now_ms, official_auth_lock,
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
}
