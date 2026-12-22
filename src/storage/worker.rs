//! Единый фоновый FIFO-воркер для асинхронной записи состояния в локальный SQLite/конфиг
//! вместо разрозненных `std::thread::spawn` (Спринт A4 + B5).
//! Ограниченная очередь (`sync_channel`), защита от паник (`catch_unwind`) и `flush_persist_worker`.

use std::{
    sync::{OnceLock, mpsc},
    time::Duration,
};

const MAX_PERSIST_QUEUE_DEPTH: usize = 512;

type PersistJob = Box<dyn FnOnce() + Send + 'static>;

fn persist_tx() -> &'static mpsc::SyncSender<PersistJob> {
    static TX: OnceLock<mpsc::SyncSender<PersistJob>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel::<PersistJob>(MAX_PERSIST_QUEUE_DEPTH);
        let _ = std::thread::Builder::new()
            .name("vessel-persist".to_string())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    if let Err(payload) =
                        std::panic::catch_unwind(std::panic::AssertUnwindSafe(job))
                    {
                        let msg = payload
                            .downcast_ref::<&str>()
                            .copied()
                            .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
                            .unwrap_or("unknown panic");
                        crate::dlog!("[persist] job panicked (worker kept alive): {msg}");
                    }
                }
            });
        tx
    })
}

/// Ставит задачу записи в ограниченную FIFO-очередь persistence-воркера.
pub fn enqueue_persist_job(job: impl FnOnce() + Send + 'static) {
    match persist_tx().try_send(Box::new(job)) {
        Ok(()) => {}
        Err(mpsc::TrySendError::Full(job)) => {
            crate::dlog!("[persist] queue full ({MAX_PERSIST_QUEUE_DEPTH}), applying backpressure");
            let _ = persist_tx().send(job);
        }
        Err(mpsc::TrySendError::Disconnected(_)) => {
            crate::dlog!("[persist] worker channel disconnected");
        }
    }
}

/// Ставит задачу записи с проверкой поколения аккаунта (`ACCOUNT_GENERATION`) перед выполнением,
/// предотвращая утечку записи старого аккаунта в БД нового после logout/switch.
pub fn enqueue_account_scoped_persist_job(job: impl FnOnce() + Send + 'static) {
    let expected_gen = crate::session_guard::current_account_generation();
    enqueue_persist_job(move || {
        if crate::session_guard::current_account_generation() != expected_gen {
            return;
        }
        job();
    });
}

/// Ожидает завершения всех ранее поставленных в очередь persistence-задач (для корректного выхода
/// и синхронного барьера при смене аккаунта).
pub fn flush_persist_worker(timeout: Duration) -> bool {
    let (done_tx, done_rx) = mpsc::sync_channel::<()>(1);
    if persist_tx()
        .send(Box::new(move || {
            let _ = done_tx.send(());
        }))
        .is_err()
    {
        return false;
    }
    done_rx.recv_timeout(timeout).is_ok()
}

/// Выполняет задачу в той же единой FIFO-очереди `vessel-persist` и асинхронно возвращает результат.
/// Гарантирует строгий порядок относительно отложенных `save_playlist`/`save_queue` (исключает
/// воскрешение удалённых плейлистов из-за обгона между `spawn_blocking` и `vessel-persist`).
pub async fn run_persist_job_async<R, F>(job: F) -> anyhow::Result<R>
where
    F: FnOnce() -> R + Send + 'static,
    R: Send + 'static,
{
    let (res_tx, res_rx) = tokio::sync::oneshot::channel::<R>();
    enqueue_persist_job(move || {
        let out = job();
        let _ = res_tx.send(out);
    });
    res_rx
        .await
        .map_err(|_| anyhow::anyhow!("persist worker cancelled or panicked before completing job"))
}
