//! Модуль клиентской синхронизации учетных данных провайдеров с серверным Vault (Этап 6.5.1.D).
//!
//! Обеспечивает:
//! - Строгое разделение Guest, Offline Profile и Vessel Account.
//! - Изоляцию локальных секретов в пространствах имён `vessel:account:{user_id}:*`.
//! - Защиту от гонок и отмену устаревших ответов после logout через `ACCOUNT_GENERATION`.
//! - Сохранение обратной совместимости с `SpotifyOAuthRefreshToken` (строго локально).
//! - Защиту от потери данных при конфликтах версий и пустых ответах сервера.

mod local;
mod sync;
#[cfg(test)]
mod tests;

pub use local::*;
pub use sync::*;

use std::sync::{
    Mutex, MutexGuard,
    atomic::{AtomicU64, Ordering},
};

use crate::credentials::CredentialKind;

/// Глобальный счётчик поколений сессии для защиты от гонок и поздних ответов сети.
static ACCOUNT_GENERATION: AtomicU64 = AtomicU64::new(1);

/// Процессный мьютекс для атомарной сериализации переходов состояния аккаунта,
/// очистки секретов и применения загруженных секретов из Vault (защита от TOCTOU).
static VAULT_SYNC_LOCK: Mutex<()> = Mutex::new(());

pub(super) fn lock_vault_sync() -> MutexGuard<'static, ()> {
    VAULT_SYNC_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Выполняет критическую секцию под процессным мьютексом синхронизации аккаунта
/// (используется для атомарной проверки `ACCOUNT_GENERATION` и записи токенов сессии).
pub(crate) fn with_vault_sync_lock<R>(f: impl FnOnce() -> R) -> R {
    let _guard = lock_vault_sync();
    f()
}

/// Инкрементирует счётчик поколений и возвращает новый идентификатор.
pub fn next_account_generation() -> u64 {
    let _guard = lock_vault_sync();
    ACCOUNT_GENERATION.fetch_add(1, Ordering::SeqCst) + 1
}

/// Возвращает текущий идентификатор поколения.
pub fn current_account_generation() -> u64 {
    ACCOUNT_GENERATION.load(Ordering::SeqCst)
}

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
