//! Примитивы синхронизации переходов аккаунта (`ACCOUNT_GENERATION` и `VAULT_SYNC_LOCK`).
//! Выделены в отдельный нижний слой для разрыва цикла `provider/remote ↔ vault_sync` (ADR-0018).
//!
//! Type-State инвариант (Спринт D1):
//! Глобальный мьютекс владеет `VaultSyncState` и выдаёт токен `&mut VaultSyncGuard<'_>`.
//! Любая внутренняя функция, вызываемая внутри критической секции (`*_locked`), принимает
//! `&mut VaultSyncGuard<'_>` и физически не может захватить `VAULT_SYNC_LOCK` повторно —
//! self-deadlock исключён на уровне типов компилятора.

use std::{
    collections::HashMap,
    sync::{
        Mutex, MutexGuard, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
};

/// Глобальный счётчик поколений сессии для защиты от гонок и поздних ответов сети.
static ACCOUNT_GENERATION: AtomicU64 = AtomicU64::new(1);

/// Защищённое мьютексом состояние координации переходов аккаунта и Vault-мутаций.
#[derive(Default)]
struct VaultSyncState {
    /// Монотонный счётчик операций по паре `(user_id, provider_kind)` для защиты от ABA/reordering
    /// между параллельными `PUT`/`DELETE` внутри одного `ACCOUNT_GENERATION`.
    provider_ops: HashMap<(String, String), u64>,
}

/// Процессный мьютекс для атомарной сериализации переходов состояния аккаунта,
/// очистки секретов и применения загруженных секретов из Vault (защита от TOCTOU).
static VAULT_SYNC_LOCK: OnceLock<Mutex<VaultSyncState>> = OnceLock::new();

fn vault_sync_mutex() -> &'static Mutex<VaultSyncState> {
    VAULT_SYNC_LOCK.get_or_init(|| Mutex::new(VaultSyncState::default()))
}

/// Токен-доказательство удержания `VAULT_SYNC_LOCK` текущим потоком.
/// Передаётся по `&mut VaultSyncGuard<'_>` во все `*_locked`-функции, исключая повторный lock.
pub struct VaultSyncGuard<'a> {
    state: MutexGuard<'a, VaultSyncState>,
}

impl VaultSyncGuard<'_> {
    /// Текущий идентификатор поколения аккаунта.
    pub fn current_generation(&self) -> u64 {
        ACCOUNT_GENERATION.load(Ordering::SeqCst)
    }

    /// Атомарно продвигает поколение аккаунта, не захватывая `VAULT_SYNC_LOCK` повторно.
    pub fn next_generation(&mut self) -> u64 {
        ACCOUNT_GENERATION.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// Выделяет новый монотонный sequence number для мутации `(user_id, provider_kind)`.
    pub fn next_provider_op(&mut self, user_id: &str, provider_kind: &str) -> u64 {
        let entry = self
            .state
            .provider_ops
            .entry((user_id.to_string(), provider_kind.to_string()))
            .or_insert(0);
        *entry = entry.saturating_add(1);
        *entry
    }

    /// Возвращает последний выданный sequence number для `(user_id, provider_kind)`.
    pub fn current_provider_op(&self, user_id: &str, provider_kind: &str) -> u64 {
        self.state
            .provider_ops
            .get(&(user_id.to_string(), provider_kind.to_string()))
            .copied()
            .unwrap_or(0)
    }

    /// Сбрасывает счётчики операций для аккаунта при очистке его локальных секретов.
    pub fn reset_provider_ops(&mut self, user_id: &str) {
        self.state.provider_ops.retain(|(uid, _), _| uid != user_id);
    }
}

pub(crate) fn lock_vault_sync() -> VaultSyncGuard<'static> {
    let state = vault_sync_mutex()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    VaultSyncGuard { state }
}

/// Выполняет критическую секцию под процессным мьютексом синхронизации аккаунта,
/// передавая токен `&mut VaultSyncGuard<'_>` для безопасных вложенных `*_locked`-вызовов.
pub fn with_vault_sync_lock<R>(f: impl FnOnce(&mut VaultSyncGuard<'_>) -> R) -> R {
    let mut guard = lock_vault_sync();
    f(&mut guard)
}

/// Async-безопасная обёртка вокруг `VAULT_SYNC_LOCK`: переносит захват мьютекса и файловый I/O
/// `SecretStore`/DPAPI на blocking-пул Tokio, не блокируя async-воркеры (Спринт A4/D1).
pub async fn with_vault_sync_blocking<R, F>(f: F) -> R
where
    F: FnOnce(&mut VaultSyncGuard<'_>) -> R + Send + 'static,
    R: Send + 'static,
{
    tokio::task::spawn_blocking(move || with_vault_sync_lock(f))
        .await
        .expect("vault sync blocking task panicked")
}

/// Инкрементирует счётчик поколений и возвращает новый идентификатор.
pub fn next_account_generation() -> u64 {
    with_vault_sync_lock(|guard| guard.next_generation())
}

/// Инкрементирует счётчик поколений при уже удержанном `VaultSyncGuard`.
pub fn next_account_generation_locked(guard: &mut VaultSyncGuard<'_>) -> u64 {
    guard.next_generation()
}

/// Возвращает текущий идентификатор поколения.
pub fn current_account_generation() -> u64 {
    ACCOUNT_GENERATION.load(Ordering::SeqCst)
}
