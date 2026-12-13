use super::{
    account_pending_delete_key, account_secret_key, account_version_key,
    apply_server_credential_to_local, credential_payload_for_save, current_account_generation,
    lock_vault_sync, provider_for_credential,
};
use crate::{
    credentials::CredentialKind,
    protocol::{
        DeleteUserCredentialResponse, SaveUserCredentialRequest, SaveUserCredentialResponse,
    },
    provider::remote::{ServerClient, VaultTransportError},
    secrets::{SecretKey, SecretStore},
    user::AccountState,
};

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

    // Сначала пробуем дослать отложенные удаления (если пользователь нажал «Выйти» из сервиса оффлайн или при сбое сети).
    for prov_kind in ["spotify", "yandex_music", "deezer", "soundcloud"] {
        let pend_key = account_pending_delete_key(user_id, prov_kind);
        let is_pending = {
            let _guard = lock_vault_sync();
            if current_account_generation() != expected_generation {
                return Ok(());
            }
            secrets
                .get_named(&pend_key)
                .ok()
                .flatten()
                .is_some_and(|v| v == "1")
        };
        if is_pending {
            match client.user_credentials_delete(session_token, prov_kind).await {
                Ok(_) => {
                    let _guard = lock_vault_sync();
                    if current_account_generation() != expected_generation {
                        return Ok(());
                    }
                    if let Err(err) = secrets.remove_named(&pend_key) {
                        crate::dlog!("[vault_sync] failed to clear pending_delete {pend_key}: {err}");
                    }
                }
                Err(VaultTransportError::Server { status, .. })
                    if status == reqwest::StatusCode::NOT_FOUND =>
                {
                    let _guard = lock_vault_sync();
                    if current_account_generation() != expected_generation {
                        return Ok(());
                    }
                    if let Err(err) = secrets.remove_named(&pend_key) {
                        crate::dlog!("[vault_sync] failed to clear pending_delete {pend_key}: {err}");
                    }
                }
                Err(err) => {
                    crate::dlog!("[vault_sync] pending delete retry failed for {prov_kind}: {err}");
                }
            }
        }
    }

    let resp = client.user_credentials(session_token).await?;

    // Если сервер вернул пустой список — НЕ очищаем существующие локальные секреты.
    // Защита от TOCTOU: на каждой итерации под мьютексом проверяем поколение сессии
    // непосредственно перед записью в глобальный SecretStore.
    for item in &resp.credentials {
        let _guard = lock_vault_sync();
        if current_account_generation() != expected_generation {
            return Ok(());
        }
        let pend_key = account_pending_delete_key(user_id, &item.provider_kind);
        let is_pending = secrets
            .get_named(&pend_key)
            .ok()
            .flatten()
            .is_some_and(|v| v == "1");
        if is_pending {
            crate::dlog!(
                "[vault_sync] skipping {} from server because pending_delete is active",
                item.provider_kind
            );
            continue;
        }
        apply_server_credential_to_local(user_id, item, secrets);
    }

    Ok(())
}

/// Сохраняет credentials с синхронизацией в серверный Vault.
///
/// Для Guest и Offline Profile сохраняет строго локально без сетевых запросов.
/// Для Vessel Account сохраняет локально и отправляет в облачный Vault.
pub async fn sync_save_credential(
    client: Option<&ServerClient>,
    session_token: Option<&str>,
    account_state: &AccountState,
    kind: CredentialKind,
    value: &str,
    secrets: &SecretStore,
) -> Result<Option<SaveUserCredentialResponse>, VaultTransportError> {
    // 1. Для Guest и Offline Profile — строго локальное сохранение
    let user_id = match account_state {
        AccountState::Authenticated { user_id, .. } => user_id,
        _ => {
            let _guard = lock_vault_sync();
            let _ = secrets.set(kind.secret_key(), value);
            return Ok(None);
        }
    };

    let (expected_generation, req, ver_key) = {
        let _guard = lock_vault_sync();
        let generation = current_account_generation();
        // 2. Сохраняем в активный runtime
        let _ = secrets.set(kind.secret_key(), value);

        // 3. Сохраняем в пространство имён аккаунта
        let ns_key = account_secret_key(user_id, kind.secret_key().name());
        let _ = secrets.set_named(&ns_key, value);

        // 4. Проверяем, поддерживается ли провайдер серверным хранилищем
        let Some(provider_kind) = provider_for_credential(kind) else {
            return Ok(None);
        };

        // Снимаем флаг отложенного удаления, так как пользователь явно сохранил новый ключ
        let _ = secrets.remove_named(&account_pending_delete_key(user_id, provider_kind));

        let payload = credential_payload_for_save(kind, value, secrets, Some(user_id));

        // Читаем текущую версию для оптимистического контроля
        let ver_key = account_version_key(user_id, provider_kind);
        let cached_version: Option<i64> = secrets
            .get_named(&ver_key)
            .ok()
            .flatten()
            .and_then(|s| s.parse().ok());

        let req = SaveUserCredentialRequest {
            provider_kind: provider_kind.to_string(),
            payload,
            expected_version: cached_version,
        };
        (generation, req, ver_key)
    };

    let Some(client) = client else {
        return Ok(None);
    };
    let Some(session_token) = session_token else {
        return Ok(None);
    };

    let res = client.user_credentials_save(session_token, &req).await?;

    // Обновляем версию в кэше только если поколение аккаунта не сменилось за время сетевого запроса
    {
        let _guard = lock_vault_sync();
        if current_account_generation() == expected_generation {
            let _ = secrets.set_named(&ver_key, &res.version.to_string());
        }
    }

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
    let user_id = match account_state {
        AccountState::Authenticated { user_id, .. } => user_id,
        _ => {
            // Для Guest и Offline Profile — удаление только локально
            let _guard = lock_vault_sync();
            let _ = secrets.remove(kind.secret_key());
            if kind == CredentialKind::SoundCloudOAuthToken
                || kind == CredentialKind::SoundCloudClientId
            {
                let _ = secrets.remove(SecretKey::SoundCloudClientId);
                let _ = secrets.remove(SecretKey::SoundCloudClientIdOverride);
                let _ = secrets.remove(SecretKey::SoundCloudOAuthToken);
            }
            return Ok(None);
        }
    };

    let (expected_generation, provider_kind, pend_key) = {
        let _guard = lock_vault_sync();
        let generation = current_account_generation();
        // Удаляем из активного runtime
        let _ = secrets.remove(kind.secret_key());

        // Удаляем из пространства имён аккаунта
        let ns_key = account_secret_key(user_id, kind.secret_key().name());
        let _ = secrets.remove_named(&ns_key);

        if kind == CredentialKind::SoundCloudOAuthToken
            || kind == CredentialKind::SoundCloudClientId
        {
            let _ = secrets.remove(SecretKey::SoundCloudOAuthToken);
            let _ = secrets.remove(SecretKey::SoundCloudClientIdOverride);
            let _ = secrets.remove(SecretKey::SoundCloudClientId);
            let ns_tok = account_secret_key(user_id, SecretKey::SoundCloudOAuthToken.name());
            let ns_cid = account_secret_key(user_id, SecretKey::SoundCloudClientIdOverride.name());
            let ns_pub = account_secret_key(user_id, SecretKey::SoundCloudClientId.name());
            let _ = secrets.remove_named(&ns_tok);
            let _ = secrets.remove_named(&ns_cid);
            let _ = secrets.remove_named(&ns_pub);
        }
        if kind == CredentialKind::YouTubeCookie || kind == CredentialKind::YouTubeOAuthRefresh {
            let _ = secrets.remove(SecretKey::YouTubeCookie);
            let _ = secrets.remove(SecretKey::YouTubeOAuthRefresh);
            let ns_cookie = account_secret_key(user_id, SecretKey::YouTubeCookie.name());
            let ns_refresh = account_secret_key(user_id, SecretKey::YouTubeOAuthRefresh.name());
            let _ = secrets.remove_named(&ns_cookie);
            let _ = secrets.remove_named(&ns_refresh);
        }

        let Some(provider_kind) = provider_for_credential(kind) else {
            return Ok(None);
        };

        let ver_key = account_version_key(user_id, provider_kind);
        let _ = secrets.remove_named(&ver_key);
        let pend_key = account_pending_delete_key(user_id, provider_kind);
        let _ = secrets.set_named(&pend_key, "1");
        (generation, provider_kind, pend_key)
    };

    let Some(client) = client else {
        return Ok(None);
    };
    let Some(session_token) = session_token else {
        return Ok(None);
    };

    match client
        .user_credentials_delete(session_token, provider_kind)
        .await
    {
        Ok(res) => {
            let _guard = lock_vault_sync();
            if current_account_generation() == expected_generation {
                let _ = secrets.remove_named(&pend_key);
            }
            Ok(Some(res))
        }
        Err(VaultTransportError::Server { status, .. })
            if status == reqwest::StatusCode::NOT_FOUND =>
        {
            let _guard = lock_vault_sync();
            if current_account_generation() == expected_generation {
                let _ = secrets.remove_named(&pend_key);
            }
            Ok(None)
        }
        Err(err) => Err(err),
    }
}
