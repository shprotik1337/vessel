use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock},
};

use super::{
    account_pending_delete_key, account_pending_save_key, account_secret_key, account_version_key,
    apply_server_credential_to_local, credential_payload_for_save, current_account_generation,
    local_payload_for_provider, provider_for_credential,
};
use crate::{
    credentials::CredentialKind,
    protocol::{
        DeleteUserCredentialResponse, SaveUserCredentialRequest, SaveUserCredentialResponse,
    },
    remote::{ServerClient, VaultTransportError},
    secrets::{SecretKey, SecretStore},
    session_guard::with_vault_sync_blocking,
    user::AccountState,
};

/// Пер-провайдерный async-мьютекс для `(user_id, provider_kind)`:
/// сериализует сетевые `PUT`/`DELETE`, исключая перестановку запросов на сервере (ABA).
fn provider_async_lock(user_id: &str, provider_kind: &str) -> Arc<tokio::sync::Mutex<()>> {
    static LOCKS: OnceLock<Mutex<HashMap<(String, String), Arc<tokio::sync::Mutex<()>>>>> =
        OnceLock::new();
    let map = LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock().unwrap_or_else(|p| p.into_inner());
    if guard.len() > 256 {
        guard.retain(|_, v| Arc::strong_count(v) > 1);
    }
    Arc::clone(
        guard
            .entry((user_id.to_string(), provider_kind.to_string()))
            .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(()))),
    )
}

/// Синхронизирует credentials при успешном входе в Vessel Account.
pub async fn sync_credentials_on_login(
    client: &ServerClient,
    session_token: &str,
    user_id: &str,
    expected_generation: u64,
    secrets: &SecretStore,
) -> Result<(), VaultTransportError> {
    if current_account_generation() != expected_generation {
        return Ok(());
    }

    // 1. Досылаем отложенные удаления и офлайн-сохранения под per-provider async lock.
    for prov_kind in ["spotify", "yandex_music", "deezer", "soundcloud"] {
        let _net_lock = provider_async_lock(user_id, prov_kind).lock_owned().await;
        let pend_del_key = account_pending_delete_key(user_id, prov_kind);
        let pend_save_key = account_pending_save_key(user_id, prov_kind);
        let ver_key = account_version_key(user_id, prov_kind);

        let secrets_check = secrets.clone();
        let pend_del_check = pend_del_key.clone();
        let pend_save_check = pend_save_key.clone();
        let ver_check = ver_key.clone();
        let uid_check = user_id.to_string();
        let pending_action = with_vault_sync_blocking(move |guard| {
            if guard.current_generation() != expected_generation {
                return None;
            }
            let op_seq = guard.current_provider_op(&uid_check, prov_kind);
            let is_del = secrets_check
                .get_named(&pend_del_check)
                .ok()
                .flatten()
                .is_some_and(|v| v == "1");
            if is_del {
                return Some((op_seq, true, None));
            }
            let is_save = secrets_check
                .get_named(&pend_save_check)
                .ok()
                .flatten()
                .is_some_and(|v| v == "1");
            if is_save {
                let payload = local_payload_for_provider(&uid_check, prov_kind, &secrets_check);
                let expected_version = secrets_check
                    .get_named(&ver_check)
                    .ok()
                    .flatten()
                    .and_then(|s| s.parse::<i64>().ok());
                return Some((op_seq, false, payload.map(|p| (p, expected_version))));
            }
            Some((op_seq, false, None))
        })
        .await;

        let Some((op_seq, is_pending_delete, pending_save_payload)) = pending_action else {
            return Ok(());
        };

        if is_pending_delete {
            match client.user_credentials_delete(session_token, prov_kind).await {
                Ok(_) => {
                    let secrets_clear = secrets.clone();
                    let pend_key_clear = pend_del_key.clone();
                    let uid_clear = user_id.to_string();
                    let still_current = with_vault_sync_blocking(move |guard| {
                        if guard.current_generation() != expected_generation {
                            return false;
                        }
                        if guard.current_provider_op(&uid_clear, prov_kind) == op_seq {
                            if let Err(err) = secrets_clear.remove_named(&pend_key_clear) {
                                crate::dlog!(
                                    "[vault_sync] failed to clear pending_delete {pend_key_clear}: {err}"
                                );
                            }
                        }
                        true
                    })
                    .await;
                    if !still_current {
                        return Ok(());
                    }
                }
                Err(VaultTransportError::Server { status, .. })
                    if status == reqwest::StatusCode::NOT_FOUND =>
                {
                    let secrets_clear = secrets.clone();
                    let pend_key_clear = pend_del_key.clone();
                    let uid_clear = user_id.to_string();
                    let still_current = with_vault_sync_blocking(move |guard| {
                        if guard.current_generation() != expected_generation {
                            return false;
                        }
                        if guard.current_provider_op(&uid_clear, prov_kind) == op_seq {
                            if let Err(err) = secrets_clear.remove_named(&pend_key_clear) {
                                crate::dlog!(
                                    "[vault_sync] failed to clear pending_delete {pend_key_clear}: {err}"
                                );
                            }
                        }
                        true
                    })
                    .await;
                    if !still_current {
                        return Ok(());
                    }
                }
                Err(err) => {
                    crate::dlog!("[vault_sync] pending delete retry failed for {prov_kind}: {err}");
                }
            }
        } else if let Some((payload, expected_version)) = pending_save_payload {
            let req = SaveUserCredentialRequest {
                provider_kind: prov_kind.to_string(),
                payload,
                expected_version,
            };
            match client.user_credentials_save(session_token, &req).await {
                Ok(saved) => {
                    let secrets_clear = secrets.clone();
                    let pend_save_clear = pend_save_key.clone();
                    let ver_key_set = ver_key.clone();
                    let ver_str = saved.version.to_string();
                    let uid_clear = user_id.to_string();
                    let still_current = with_vault_sync_blocking(move |guard| {
                        if guard.current_generation() != expected_generation {
                            return false;
                        }
                        if guard.current_provider_op(&uid_clear, prov_kind) == op_seq {
                            let _ = secrets_clear.set_named(&ver_key_set, &ver_str);
                            let _ = secrets_clear.remove_named(&pend_save_clear);
                        }
                        true
                    })
                    .await;
                    if !still_current {
                        return Ok(());
                    }
                }
                Err(err) => {
                    crate::dlog!("[vault_sync] pending save retry failed for {prov_kind}: {err}");
                }
            }
        }
    }

    // Фиксируем текущие `op_seq` всех провайдеров ДО сетевого GET /user/credentials,
    // чтобы параллельный локальный DELETE/PUT во время запроса не был перетёрт устаревшим снимком (защита от ABA).
    let uid_snap = user_id.to_string();
    let pre_fetch_ops: std::collections::HashMap<String, u64> =
        with_vault_sync_blocking(move |guard| {
            let mut ops = std::collections::HashMap::new();
            for prov in ["spotify", "yandex_music", "deezer", "soundcloud", "youtube_music"] {
                ops.insert(prov.to_string(), guard.current_provider_op(&uid_snap, prov));
            }
            ops
        })
        .await;

    let resp = client.user_credentials(session_token).await?;

    // Если сервер вернул пустой список — НЕ очищаем существующие локальные секреты.
    // Защита от TOCTOU и ABA: применяем секреты под VAULT_SYNC_LOCK на blocking-пуле,
    // проверяя поколение аккаунта и неизменность `op_seq` провайдера перед каждой записью.
    let secrets_apply = secrets.clone();
    let user_id_owned = user_id.to_string();
    let credentials = resp.credentials;
    with_vault_sync_blocking(move |guard| {
        for item in &credentials {
            if guard.current_generation() != expected_generation {
                return;
            }
            let expected_op = pre_fetch_ops.get(&item.provider_kind).copied().unwrap_or(0);
            if guard.current_provider_op(&user_id_owned, &item.provider_kind) != expected_op {
                crate::dlog!(
                    "[vault_sync] skipping stale {} from server because local op_seq advanced",
                    item.provider_kind
                );
                continue;
            }
            let pend_del_key = account_pending_delete_key(&user_id_owned, &item.provider_kind);
            let is_pending_del = secrets_apply
                .get_named(&pend_del_key)
                .ok()
                .flatten()
                .is_some_and(|v| v == "1");
            if is_pending_del {
                crate::dlog!(
                    "[vault_sync] skipping {} from server because pending_delete is active",
                    item.provider_kind
                );
                continue;
            }
            let pend_save_key = account_pending_save_key(&user_id_owned, &item.provider_kind);
            let is_pending_save = secrets_apply
                .get_named(&pend_save_key)
                .ok()
                .flatten()
                .is_some_and(|v| v == "1");
            if is_pending_save {
                crate::dlog!(
                    "[vault_sync] skipping {} from server because pending_save is active",
                    item.provider_kind
                );
                continue;
            }
            apply_server_credential_to_local(&user_id_owned, item, &secrets_apply);
        }
    })
    .await;

    Ok(())
}

/// Сохраняет credentials с синхронизацией в серверный Vault.
///
/// Для Guest и Offline Profile сохраняет строго локально без сетевых запросов.
/// Для Vessel Account сохраняет локально, ставит `pending_save`, выделяет `op_seq`
/// и отправляет в облачный Vault под per-provider async lock.
pub async fn sync_save_credential(
    client: Option<&ServerClient>,
    session_token: Option<&str>,
    account_state: &AccountState,
    kind: CredentialKind,
    value: &str,
    secrets: &SecretStore,
) -> Result<Option<SaveUserCredentialResponse>, VaultTransportError> {
    sync_save_credential_for_gen(client, session_token, account_state, kind, value, secrets, None)
        .await
}

pub async fn sync_save_credential_for_gen(
    client: Option<&ServerClient>,
    session_token: Option<&str>,
    account_state: &AccountState,
    kind: CredentialKind,
    value: &str,
    secrets: &SecretStore,
    expected_gen: Option<u64>,
) -> Result<Option<SaveUserCredentialResponse>, VaultTransportError> {
    // 1. Для Guest и Offline Profile — строго локальное сохранение
    let user_id = match account_state {
        AccountState::Authenticated { user_id, .. } => user_id.clone(),
        _ => {
            let secrets_local = secrets.clone();
            let value_owned = value.to_string();
            with_vault_sync_blocking(move |guard| {
                if expected_gen.is_some_and(|exp| guard.current_generation() != exp) {
                    return;
                }
                let _ = secrets_local.set(kind.secret_key(), &value_owned);
            })
            .await;
            return Ok(None);
        }
    };

    let secrets_prep = secrets.clone();
    let value_owned = value.to_string();
    let uid_prep = user_id.clone();
    let prep = with_vault_sync_blocking(move |guard| {
        let generation = guard.current_generation();
        if expected_gen.is_some_and(|exp| generation != exp) {
            return None;
        }
        // 2. Сохраняем в активный runtime
        let _ = secrets_prep.set(kind.secret_key(), &value_owned);

        // 3. Сохраняем в пространство имён аккаунта
        let ns_key = account_secret_key(&uid_prep, kind.secret_key().name());
        let _ = secrets_prep.set_named(&ns_key, &value_owned);

        // 4. Проверяем, поддерживается ли провайдер серверным хранилищем
        let provider_kind = provider_for_credential(kind)?;
        let op_seq = guard.next_provider_op(&uid_prep, provider_kind);

        // Снимаем флаг отложенного удаления и ставим флаг отложенного сохранения (на случай офлайна/5xx)
        let _ = secrets_prep.remove_named(&account_pending_delete_key(&uid_prep, provider_kind));
        let pend_save_key = account_pending_save_key(&uid_prep, provider_kind);
        let _ = secrets_prep.set_named(&pend_save_key, "1");

        let payload =
            credential_payload_for_save(kind, &value_owned, &secrets_prep, Some(&uid_prep));

        // Читаем текущую версию для оптимистического контроля
        let ver_key = account_version_key(&uid_prep, provider_kind);
        let cached_version: Option<i64> = secrets_prep
            .get_named(&ver_key)
            .ok()
            .flatten()
            .and_then(|s| s.parse().ok());

        let req = SaveUserCredentialRequest {
            provider_kind: provider_kind.to_string(),
            payload,
            expected_version: cached_version,
        };
        Some((generation, op_seq, provider_kind, req, ver_key, pend_save_key))
    })
    .await;

    let Some((expected_generation, op_seq, provider_kind, req, ver_key, pend_save_key)) = prep
    else {
        return Ok(None);
    };

    let Some(client) = client else {
        return Ok(None);
    };
    let Some(session_token) = session_token else {
        return Ok(None);
    };

    // Сериализуем сетевой вызов для `(user_id, provider_kind)` и отменяем устаревший PUT до отправки.
    let _net_lock = provider_async_lock(&user_id, provider_kind)
        .lock_owned()
        .await;
    let uid_check = user_id.clone();
    let still_latest = with_vault_sync_blocking(move |guard| {
        guard.current_generation() == expected_generation
            && guard.current_provider_op(&uid_check, provider_kind) == op_seq
    })
    .await;
    if !still_latest {
        return Ok(None);
    }

    let res = client.user_credentials_save(session_token, &req).await?;

    // Обновляем версию и снимаем pending_save только если поколение и op_seq не сменились
    let secrets_ver = secrets.clone();
    let ver_str = res.version.to_string();
    let uid_fin = user_id.clone();
    with_vault_sync_blocking(move |guard| {
        if guard.current_generation() == expected_generation
            && guard.current_provider_op(&uid_fin, provider_kind) == op_seq
        {
            let _ = secrets_ver.set_named(&ver_key, &ver_str);
            let _ = secrets_ver.remove_named(&pend_save_key);
        }
    })
    .await;

    Ok(Some(res))
}

/// Удаляет credentials с синхронизацией в серверный Vault.
pub async fn sync_delete_credential(
    client: Option<&ServerClient>,
    session_token: Option<&str>,
    account_state: &AccountState,
    kind: CredentialKind,
    secrets: &SecretStore,
) -> Result<Option<DeleteUserCredentialResponse>, VaultTransportError> {
    sync_delete_credential_for_gen(client, session_token, account_state, kind, secrets, None).await
}

pub async fn sync_delete_credential_for_gen(
    client: Option<&ServerClient>,
    session_token: Option<&str>,
    account_state: &AccountState,
    kind: CredentialKind,
    secrets: &SecretStore,
    expected_gen: Option<u64>,
) -> Result<Option<DeleteUserCredentialResponse>, VaultTransportError> {
    let user_id = match account_state {
        AccountState::Authenticated { user_id, .. } => user_id.clone(),
        _ => {
            // Для Guest и Offline Profile — удаление только локально
            let secrets_local = secrets.clone();
            with_vault_sync_blocking(move |guard| {
                if expected_gen.is_some_and(|exp| guard.current_generation() != exp) {
                    return;
                }
                let _ = secrets_local.remove(kind.secret_key());
                if kind == CredentialKind::SoundCloudOAuthToken
                    || kind == CredentialKind::SoundCloudClientId
                {
                    let _ = secrets_local.remove(SecretKey::SoundCloudClientId);
                    let _ = secrets_local.remove(SecretKey::SoundCloudClientIdOverride);
                    let _ = secrets_local.remove(SecretKey::SoundCloudOAuthToken);
                }
                if kind == CredentialKind::SpotifySpDc
                    || kind == CredentialKind::SpotifyOAuthRefreshToken
                {
                    let _ = secrets_local.remove(SecretKey::SpotifySpDc);
                    let _ = secrets_local.remove(SecretKey::SpotifyOAuthRefreshToken);
                }
            })
            .await;
            return Ok(None);
        }
    };

    let secrets_prep = secrets.clone();
    let uid_prep = user_id.clone();
    let prep = with_vault_sync_blocking(move |guard| {
        let generation = guard.current_generation();
        if expected_gen.is_some_and(|exp| generation != exp) {
            return None;
        }
        // Удаляем из активного runtime
        let _ = secrets_prep.remove(kind.secret_key());

        // Удаляем из пространства имён аккаунта
        let ns_key = account_secret_key(&uid_prep, kind.secret_key().name());
        let _ = secrets_prep.remove_named(&ns_key);

        if kind == CredentialKind::SoundCloudOAuthToken
            || kind == CredentialKind::SoundCloudClientId
        {
            let _ = secrets_prep.remove(SecretKey::SoundCloudOAuthToken);
            let _ = secrets_prep.remove(SecretKey::SoundCloudClientIdOverride);
            let _ = secrets_prep.remove(SecretKey::SoundCloudClientId);
            let ns_tok = account_secret_key(&uid_prep, SecretKey::SoundCloudOAuthToken.name());
            let ns_cid =
                account_secret_key(&uid_prep, SecretKey::SoundCloudClientIdOverride.name());
            let ns_pub = account_secret_key(&uid_prep, SecretKey::SoundCloudClientId.name());
            let _ = secrets_prep.remove_named(&ns_tok);
            let _ = secrets_prep.remove_named(&ns_cid);
            let _ = secrets_prep.remove_named(&ns_pub);
        }
        if kind == CredentialKind::YouTubeCookie || kind == CredentialKind::YouTubeOAuthRefresh {
            let _ = secrets_prep.remove(SecretKey::YouTubeCookie);
            let _ = secrets_prep.remove(SecretKey::YouTubeOAuthRefresh);
            let ns_cookie = account_secret_key(&uid_prep, SecretKey::YouTubeCookie.name());
            let ns_refresh = account_secret_key(&uid_prep, SecretKey::YouTubeOAuthRefresh.name());
            let _ = secrets_prep.remove_named(&ns_cookie);
            let _ = secrets_prep.remove_named(&ns_refresh);
        }
        if kind == CredentialKind::SpotifySpDc || kind == CredentialKind::SpotifyOAuthRefreshToken {
            let _ = secrets_prep.remove(SecretKey::SpotifySpDc);
            let _ = secrets_prep.remove(SecretKey::SpotifyOAuthRefreshToken);
            let ns_sp_dc = account_secret_key(&uid_prep, SecretKey::SpotifySpDc.name());
            let ns_sp_ref =
                account_secret_key(&uid_prep, SecretKey::SpotifyOAuthRefreshToken.name());
            let _ = secrets_prep.remove_named(&ns_sp_dc);
            let _ = secrets_prep.remove_named(&ns_sp_ref);
        }

        let provider_kind = provider_for_credential(kind)?;
        let op_seq = guard.next_provider_op(&uid_prep, provider_kind);

        let ver_key = account_version_key(&uid_prep, provider_kind);
        let _ = secrets_prep.remove_named(&ver_key);
        let _ = secrets_prep.remove_named(&account_pending_save_key(&uid_prep, provider_kind));
        let pend_key = account_pending_delete_key(&uid_prep, provider_kind);
        let _ = secrets_prep.set_named(&pend_key, "1");
        Some((generation, op_seq, provider_kind, pend_key))
    })
    .await;

    let Some((expected_generation, op_seq, provider_kind, pend_key)) = prep else {
        return Ok(None);
    };

    let Some(client) = client else {
        return Ok(None);
    };
    let Some(session_token) = session_token else {
        return Ok(None);
    };

    // Сериализуем сетевой вызов для `(user_id, provider_kind)` и не шлём устаревший DELETE.
    let _net_lock = provider_async_lock(&user_id, provider_kind)
        .lock_owned()
        .await;
    let uid_check = user_id.clone();
    let still_latest = with_vault_sync_blocking(move |guard| {
        guard.current_generation() == expected_generation
            && guard.current_provider_op(&uid_check, provider_kind) == op_seq
    })
    .await;
    if !still_latest {
        return Ok(None);
    }

    match client
        .user_credentials_delete(session_token, provider_kind)
        .await
    {
        Ok(res) => {
            let secrets_clear = secrets.clone();
            let uid_fin = user_id.clone();
            with_vault_sync_blocking(move |guard| {
                if guard.current_generation() == expected_generation
                    && guard.current_provider_op(&uid_fin, provider_kind) == op_seq
                {
                    let _ = secrets_clear.remove_named(&pend_key);
                }
            })
            .await;
            Ok(Some(res))
        }
        Err(VaultTransportError::Server { status, .. })
            if status == reqwest::StatusCode::NOT_FOUND =>
        {
            let secrets_clear = secrets.clone();
            let uid_fin = user_id.clone();
            with_vault_sync_blocking(move |guard| {
                if guard.current_generation() == expected_generation
                    && guard.current_provider_op(&uid_fin, provider_kind) == op_seq
                {
                    let _ = secrets_clear.remove_named(&pend_key);
                }
            })
            .await;
            Ok(None)
        }
        Err(err) => Err(err),
    }
}
