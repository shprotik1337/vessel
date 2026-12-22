use super::{VaultSyncGuard, account_secret_key, account_version_key, with_vault_sync_lock};
use crate::{
    credentials::CredentialKind,
    protocol::UserProviderCredentialItem,
    secrets::{SecretKey, SecretStore},
};

/// Формирует JSON payload для сохранения на сервере в зависимости от типа секрета.
pub fn credential_payload_for_save(
    kind: CredentialKind,
    value: &str,
    secrets: &SecretStore,
    user_id: Option<&str>,
) -> serde_json::Value {
    match kind {
        CredentialKind::SpotifySpDc => serde_json::json!({ "sp_dc": value }),
        CredentialKind::YandexToken => serde_json::json!({ "token": value }),
        CredentialKind::DeezerArl => serde_json::json!({ "arl": value }),
        CredentialKind::SoundCloudOAuthToken => {
            let client_id = user_id.and_then(|uid| {
                secrets
                    .get_named(&account_secret_key(
                        uid,
                        SecretKey::SoundCloudClientIdOverride.name(),
                    ))
                    .ok()
                    .flatten()
            });
            let mut map = serde_json::Map::new();
            map.insert(
                "oauth_token".to_string(),
                serde_json::Value::String(value.to_string()),
            );
            if let Some(cid) = client_id {
                map.insert("client_id".to_string(), serde_json::Value::String(cid));
            }
            serde_json::Value::Object(map)
        }
        CredentialKind::SoundCloudClientId => {
            let oauth_token = user_id.and_then(|uid| {
                secrets
                    .get_named(&account_secret_key(
                        uid,
                        SecretKey::SoundCloudOAuthToken.name(),
                    ))
                    .ok()
                    .flatten()
            });
            let mut map = serde_json::Map::new();
            map.insert(
                "client_id".to_string(),
                serde_json::Value::String(value.to_string()),
            );
            if let Some(tok) = oauth_token {
                map.insert("oauth_token".to_string(), serde_json::Value::String(tok));
            }
            serde_json::Value::Object(map)
        }
        CredentialKind::YouTubeCookie => {
            let oauth_refresh = user_id.and_then(|uid| {
                secrets
                    .get_named(&account_secret_key(
                        uid,
                        SecretKey::YouTubeOAuthRefresh.name(),
                    ))
                    .ok()
                    .flatten()
            });
            let mut map = serde_json::Map::new();
            map.insert(
                "cookie".to_string(),
                serde_json::Value::String(value.to_string()),
            );
            if let Some(r) = oauth_refresh {
                map.insert("oauth_refresh".to_string(), serde_json::Value::String(r));
            }
            serde_json::Value::Object(map)
        }
        CredentialKind::YouTubeOAuthRefresh => {
            let cookie = user_id.and_then(|uid| {
                secrets
                    .get_named(&account_secret_key(uid, SecretKey::YouTubeCookie.name()))
                    .ok()
                    .flatten()
            });
            let mut map = serde_json::Map::new();
            map.insert(
                "oauth_refresh".to_string(),
                serde_json::Value::String(value.to_string()),
            );
            if let Some(c) = cookie {
                map.insert("cookie".to_string(), serde_json::Value::String(c));
            }
            serde_json::Value::Object(map)
        }
        CredentialKind::SpotifyOAuthRefreshToken => serde_json::Value::Null,
    }
}

/// Проверяет, существует ли в локальном пространстве имён аккаунта сохранённый секрет для провайдера.
pub fn has_local_credential(user_id: &str, provider_kind: &str, secrets: &SecretStore) -> bool {
    match provider_kind {
        "spotify" => secrets
            .get_named(&account_secret_key(user_id, SecretKey::SpotifySpDc.name()))
            .ok()
            .flatten()
            .is_some(),
        "yandex_music" => secrets
            .get_named(&account_secret_key(user_id, SecretKey::YandexToken.name()))
            .ok()
            .flatten()
            .is_some(),
        "deezer" => secrets
            .get_named(&account_secret_key(user_id, SecretKey::DeezerArl.name()))
            .ok()
            .flatten()
            .is_some(),
        "soundcloud" => {
            secrets
                .get_named(&account_secret_key(
                    user_id,
                    SecretKey::SoundCloudOAuthToken.name(),
                ))
                .ok()
                .flatten()
                .is_some()
                || secrets
                    .get_named(&account_secret_key(
                        user_id,
                        SecretKey::SoundCloudClientIdOverride.name(),
                    ))
                    .ok()
                    .flatten()
                    .is_some()
        }
        _ => false,
    }
}

/// Проверяет, совпадает ли локальное значение секрета с серверным payload.
pub fn local_credential_matches_server(
    user_id: &str,
    item: &UserProviderCredentialItem,
    secrets: &SecretStore,
) -> bool {
    match item.provider_kind.as_str() {
        "spotify" => {
            let ns_key = account_secret_key(user_id, SecretKey::SpotifySpDc.name());
            let local = secrets.get_named(&ns_key).ok().flatten();
            let server = item
                .payload
                .get("sp_dc")
                .and_then(|v| v.as_str())
                .or_else(|| item.payload.as_str());
            local.as_deref() == server
        }
        "yandex_music" => {
            let ns_key = account_secret_key(user_id, SecretKey::YandexToken.name());
            let local = secrets.get_named(&ns_key).ok().flatten();
            let server = item
                .payload
                .get("token")
                .and_then(|v| v.as_str())
                .or_else(|| item.payload.as_str());
            local.as_deref() == server
        }
        "deezer" => {
            let ns_key = account_secret_key(user_id, SecretKey::DeezerArl.name());
            let local = secrets.get_named(&ns_key).ok().flatten();
            let server = item
                .payload
                .get("arl")
                .and_then(|v| v.as_str())
                .or_else(|| item.payload.as_str());
            local.as_deref() == server
        }
        "soundcloud" => {
            let ns_tok = account_secret_key(user_id, SecretKey::SoundCloudOAuthToken.name());
            let local_tok = secrets.get_named(&ns_tok).ok().flatten();
            let server_tok = item.payload.get("oauth_token").and_then(|v| v.as_str());
            let ns_cid =
                account_secret_key(user_id, SecretKey::SoundCloudClientIdOverride.name());
            let local_cid = secrets.get_named(&ns_cid).ok().flatten();
            let server_cid = item.payload.get("client_id").and_then(|v| v.as_str());
            local_tok.as_deref() == server_tok && local_cid.as_deref() == server_cid
        }
        _ => true,
    }
}

/// Применяет серверную запись credentials к локальному хранилищу пользователя.
///
/// Политика разрешения конфликтов:
/// 1. Если `local_version > server_version`: локальная версия новее, серверная запись отбрасывается.
/// 2. Если `local_version == server_version`, но содержимое отличается: фиксируется конфликт, локальные данные не затираются молча.
/// 3. Если локальная версия отсутствует, но есть локальный ключ другого содержимого: фиксируется конфликт.
/// 4. При отсутствии конфликта (`server_version > local_version` или чистая инициализация) серверные данные применяются.
pub fn apply_server_credential_to_local(
    user_id: &str,
    item: &UserProviderCredentialItem,
    secrets: &SecretStore,
) {
    // Разрешаем только провайдеры, поддерживающие двустороннюю синхронизацию/удаление в Vault.
    // `youtube_music` — строго локальный секрет (не синхронизируется и не удаляется через Vault).
    if !matches!(
        item.provider_kind.as_str(),
        "spotify" | "yandex_music" | "deezer" | "soundcloud"
    ) {
        crate::dlog!(
            "[vault_sync] ignoring local-only or unsupported provider '{}' from server vault",
            item.provider_kind
        );
        return;
    }

    let ver_key = account_version_key(user_id, &item.provider_kind);
    let cached_version: Option<i64> = secrets
        .get_named(&ver_key)
        .ok()
        .flatten()
        .and_then(|s| s.parse().ok());

    if let Some(local_ver) = cached_version {
        if local_ver > item.version {
            crate::dlog!(
                "[vault_sync] local version ({}) > server version ({}) for {}, skipping overwrite",
                local_ver,
                item.version,
                item.provider_kind
            );
            return;
        }
        if local_ver == item.version && !local_credential_matches_server(user_id, item, secrets) {
            crate::dlog!(
                "[vault_sync] version match ({}) but divergent content for {}, preserving local",
                local_ver,
                item.provider_kind
            );
            return;
        }
    } else if has_local_credential(user_id, &item.provider_kind, secrets)
        && !local_credential_matches_server(user_id, item, secrets)
    {
        crate::dlog!(
            "[vault_sync] unversioned local credential differs from server for {}, preserving local",
            item.provider_kind
        );
        return;
    }

    let _ = secrets.set_named(&ver_key, &item.version.to_string());

    match item.provider_kind.as_str() {
        "spotify" => {
            let sp_dc = item
                .payload
                .get("sp_dc")
                .and_then(|v| v.as_str())
                .or_else(|| item.payload.as_str());
            if let Some(cookie) = sp_dc {
                let ns_key = account_secret_key(user_id, SecretKey::SpotifySpDc.name());
                let _ = secrets.set_named(&ns_key, cookie);
                let _ = secrets.set(SecretKey::SpotifySpDc, cookie);
            }
        }
        "yandex_music" => {
            let token = item
                .payload
                .get("token")
                .and_then(|v| v.as_str())
                .or_else(|| item.payload.as_str());
            if let Some(t) = token {
                let ns_key = account_secret_key(user_id, SecretKey::YandexToken.name());
                let _ = secrets.set_named(&ns_key, t);
                let _ = secrets.set(SecretKey::YandexToken, t);
            }
        }
        "deezer" => {
            let arl = item
                .payload
                .get("arl")
                .and_then(|v| v.as_str())
                .or_else(|| item.payload.as_str());
            if let Some(a) = arl {
                let ns_key = account_secret_key(user_id, SecretKey::DeezerArl.name());
                let _ = secrets.set_named(&ns_key, a);
                let _ = secrets.set(SecretKey::DeezerArl, a);
            }
        }
        "soundcloud" => {
            let server_tok = item
                .payload
                .get("oauth_token")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let server_cid = item
                .payload
                .get("client_id")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());

            let ns_tok = account_secret_key(user_id, SecretKey::SoundCloudOAuthToken.name());
            if let Some(tok) = server_tok {
                let _ = secrets.set_named(&ns_tok, tok);
                let _ = secrets.set(SecretKey::SoundCloudOAuthToken, tok);
            } else {
                let _ = secrets.remove_named(&ns_tok);
                let _ = secrets.remove(SecretKey::SoundCloudOAuthToken);
            }

            let ns_cid =
                account_secret_key(user_id, SecretKey::SoundCloudClientIdOverride.name());
            if let Some(cid) = server_cid {
                let _ = secrets.set_named(&ns_cid, cid);
                let _ = secrets.set(SecretKey::SoundCloudClientIdOverride, cid);
            } else {
                let _ = secrets.remove_named(&ns_cid);
                let _ = secrets.remove(SecretKey::SoundCloudClientIdOverride);
            }
        }
        _ => {}
    }
}

/// Собирает актуальный JSON payload для повторной отправки отложенного сохранения (`pending_save`)
/// из локального хранилища аккаунта.
pub fn local_payload_for_provider(
    user_id: &str,
    provider_kind: &str,
    secrets: &SecretStore,
) -> Option<serde_json::Value> {
    match provider_kind {
        "spotify" => {
            let val = secrets
                .get_named(&account_secret_key(user_id, SecretKey::SpotifySpDc.name()))
                .ok()
                .flatten()?;
            Some(serde_json::json!({ "sp_dc": val }))
        }
        "yandex_music" => {
            let val = secrets
                .get_named(&account_secret_key(user_id, SecretKey::YandexToken.name()))
                .ok()
                .flatten()?;
            Some(serde_json::json!({ "token": val }))
        }
        "deezer" => {
            let val = secrets
                .get_named(&account_secret_key(user_id, SecretKey::DeezerArl.name()))
                .ok()
                .flatten()?;
            Some(serde_json::json!({ "arl": val }))
        }
        "soundcloud" => {
            let tok = secrets
                .get_named(&account_secret_key(
                    user_id,
                    SecretKey::SoundCloudOAuthToken.name(),
                ))
                .ok()
                .flatten();
            let cid = secrets
                .get_named(&account_secret_key(
                    user_id,
                    SecretKey::SoundCloudClientIdOverride.name(),
                ))
                .ok()
                .flatten();
            if tok.is_none() && cid.is_none() {
                return None;
            }
            let mut map = serde_json::Map::new();
            if let Some(t) = tok {
                map.insert("oauth_token".to_string(), serde_json::Value::String(t));
            }
            if let Some(c) = cid {
                map.insert("client_id".to_string(), serde_json::Value::String(c));
            }
            Some(serde_json::Value::Object(map))
        }
        _ => None,
    }
}

/// Очищает локальные секреты конкретного аккаунта при выходе (logout) одной пакетной операцией,
/// требуя уже удержанный `VaultSyncGuard` (исключает self-deadlock на уровне типов).
///
/// Удаляет:
/// - Записи в пространстве `vessel:account:{user_id}:*` и метаданные версий/флагов
/// - Активные секреты рантайма (включая `SpotifyOAuthRefreshToken`), предотвращая их утечку
///   к следующему пользователю или гостю.
///
/// НЕ удаляет:
/// - Серверные credentials (они сохраняются в облачном Vault).
/// - Секреты других пользователей или гостя.
pub fn clear_account_local_secrets_locked(
    guard: &mut VaultSyncGuard<'_>,
    user_id: &str,
    secrets: &SecretStore,
) {
    guard.reset_provider_ops(user_id);
    let providers = [
        "spotify",
        "yandex_music",
        "deezer",
        "soundcloud",
        "youtube_music",
    ];
    let account_keys = [
        SecretKey::SpotifySpDc.name(),
        SecretKey::SpotifyOAuthRefreshToken.name(),
        SecretKey::YandexToken.name(),
        SecretKey::DeezerArl.name(),
        SecretKey::SoundCloudOAuthToken.name(),
        SecretKey::SoundCloudClientIdOverride.name(),
        SecretKey::SoundCloudClientId.name(),
        SecretKey::YouTubeCookie.name(),
        SecretKey::YouTubeOAuthRefresh.name(),
    ];

    let mut keys_to_remove: Vec<String> = Vec::with_capacity(40);
    for sub in account_keys {
        keys_to_remove.push(account_secret_key(user_id, sub));
    }
    for prov in providers {
        for sub in [
            format!("version:{prov}"),
            format!("pending_delete:{prov}"),
            format!("pending_save:{prov}"),
            format!("conflict:{prov}"),
        ] {
            keys_to_remove.push(account_secret_key(user_id, &sub));
        }
    }
    let runtime_keys = [
        SecretKey::SpotifySpDc,
        SecretKey::SpotifyOAuthRefreshToken,
        SecretKey::YandexToken,
        SecretKey::DeezerArl,
        SecretKey::SoundCloudOAuthToken,
        SecretKey::SoundCloudClientIdOverride,
        SecretKey::SoundCloudClientId,
        SecretKey::YouTubeCookie,
        SecretKey::YouTubeOAuthRefresh,
    ];
    for key in runtime_keys {
        keys_to_remove.push(key.name().to_string());
    }

    let ops: Vec<(&str, Option<&str>)> = keys_to_remove
        .iter()
        .map(|k| (k.as_str(), None))
        .collect();
    if let Err(err) = secrets.update_batch(&ops) {
        crate::dlog!("[vault_sync] failed to batch-clear local secrets for {user_id}: {err:#}");
    }
}

/// Очищает только активные runtime-секреты провайдеров (используется при переходе Гость -> Vessel Account,
/// чтобы гостевые куки/токены не утекли в облачный аккаунт).
pub fn clear_runtime_provider_secrets_locked(
    _guard: &mut VaultSyncGuard<'_>,
    secrets: &SecretStore,
) {
    let runtime_keys = [
        SecretKey::SpotifySpDc,
        SecretKey::SpotifyOAuthRefreshToken,
        SecretKey::YandexToken,
        SecretKey::DeezerArl,
        SecretKey::SoundCloudOAuthToken,
        SecretKey::SoundCloudClientIdOverride,
        SecretKey::SoundCloudClientId,
        SecretKey::YouTubeCookie,
        SecretKey::YouTubeOAuthRefresh,
    ];
    let ops: Vec<(&str, Option<&str>)> = runtime_keys
        .iter()
        .map(|k| (k.name(), None))
        .collect();
    if let Err(err) = secrets.update_batch(&ops) {
        crate::dlog!("[vault_sync] failed to batch-clear runtime guest provider secrets: {err:#}");
    }
}

/// Удобная внешняя обёртка: захватывает `VAULT_SYNC_LOCK` и вызывает `clear_account_local_secrets_locked`.
/// Внутри `with_vault_sync_lock` / `with_vault_sync_blocking` использовать строго `clear_account_local_secrets_locked`!
pub fn clear_account_local_secrets(user_id: &str, secrets: &SecretStore) {
    with_vault_sync_lock(|guard| clear_account_local_secrets_locked(guard, user_id, secrets));
}
