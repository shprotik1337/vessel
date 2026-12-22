//! Модуль клиентской синхронизации учетных данных провайдеров с серверным Vault (Этап 6.5.1.D / Спринт D1).
//!
//! Обеспечивает:
//! - Строгое разделение Guest, Offline Profile и Vessel Account.
//! - Изоляцию локальных секретов в пространствах имён `vessel:account:{user_id}:*`.
//! - Защиту от гонок и отмену устаревших ответов после logout через `ACCOUNT_GENERATION` и per-provider `op_seq`.
//! - Сохранение офлайн-правок (`pending_save`) и удалений (`pending_delete`).
//! - Сохранение обратной совместимости с `SpotifyOAuthRefreshToken` (строго локально).
//! - Защиту от потери данных при конфликтах версий и пустых ответах сервера.

mod local;
#[cfg(feature = "desktop-client")]
mod sync;
#[cfg(all(test, feature = "desktop-client"))]
mod tests;

pub use local::*;
#[cfg(feature = "desktop-client")]
pub use sync::*;

use crate::credentials::CredentialKind;

pub use crate::session_guard::{
    VaultSyncGuard, current_account_generation, next_account_generation,
    next_account_generation_locked, with_vault_sync_blocking, with_vault_sync_lock,
};

/// Формирует ключ пространства имён конкретного аккаунта: `vessel:account:{user_id}:{key_name}`.
pub fn account_secret_key(user_id: &str, key_name: &str) -> String {
    format!("vessel:account:{user_id}:{key_name}")
}

/// Формирует ключ кэша версии для конкретного аккаунта: `vessel:account:{user_id}:version:{provider_kind}`.
pub fn account_version_key(user_id: &str, provider_kind: &str) -> String {
    format!("vessel:account:{user_id}:version:{provider_kind}")
}

/// Формирует ключ отложенного удаления из облачного Vault (чтобы удалённый оффлайн/при сбое токен не скачался обратно).
pub fn account_pending_delete_key(user_id: &str, provider_kind: &str) -> String {
    format!("vessel:account:{user_id}:pending_delete:{provider_kind}")
}

/// Формирует ключ отложенного сохранения в облачный Vault (чтобы сохранённый оффлайн/при 5xx токен
/// дослался при следующем входе и не был молча перезаписан старой серверной версией).
pub fn account_pending_save_key(user_id: &str, provider_kind: &str) -> String {
    format!("vessel:account:{user_id}:pending_save:{provider_kind}")
}

/// Сопоставляет `CredentialKind` с `provider_kind` серверного Vault.
///
/// Возвращает `None` для чисто локальных секретов, не подлежащих отправке на сервер
/// (например, `SpotifyOAuthRefreshToken`).
pub fn provider_for_credential(kind: CredentialKind) -> Option<&'static str> {
    match kind {
        CredentialKind::SpotifySpDc => Some("spotify"),
        CredentialKind::YandexToken => Some("yandex_music"),
        CredentialKind::DeezerArl => Some("deezer"),
        CredentialKind::SoundCloudOAuthToken | CredentialKind::SoundCloudClientId => {
            Some("soundcloud")
        }
        // YouTube Music работает полностью анонимно без аккаунта (Kopuz/potoken).
        // Локальные cookies остаются только на устройстве и не синхронизируются в Vault.
        CredentialKind::YouTubeCookie | CredentialKind::YouTubeOAuthRefresh => None,
        // SpotifyOAuthRefreshToken — чисто локальный секрет согласно разделу 8 спецификации.
        CredentialKind::SpotifyOAuthRefreshToken => None,
    }
}
