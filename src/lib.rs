#[cfg(feature = "desktop-client")]
pub mod action;
#[cfg(feature = "desktop-client")]
pub mod app;
#[cfg(feature = "desktop-client")]
pub mod artist_resolver;
pub mod audio;
#[cfg(feature = "desktop-client")]
pub mod catalog_domain;
#[cfg(feature = "desktop-client")]
pub mod community_domain;
pub mod config;
#[cfg(feature = "desktop-client")]
pub mod credentials;
#[cfg(feature = "desktop-client")]
pub mod effect;
#[cfg(feature = "desktop-client")]
pub mod endpoints;
pub use vessel_common::{fs_util, http_util, ssrf};
#[cfg(feature = "desktop-client")]
pub mod session_guard;
#[cfg(feature = "desktop-client")]
pub mod session_hydration;

#[cfg(unix)]
pub(crate) use fs_util::unix_o_nofollow_flag;
pub use vessel_protocol::{ipc, model, protocol};
#[cfg(feature = "desktop-client")]
pub mod media;
pub use vessel_common::provider;
#[cfg(feature = "desktop-client")]
pub mod recommendation;
#[cfg(feature = "desktop-client")]
pub mod remote;
#[cfg(feature = "desktop-client")]
pub mod runtime;
#[cfg(feature = "desktop-client")]
pub mod secrets;
#[cfg(feature = "desktop-client")]
pub mod storage;
#[cfg(feature = "desktop-client")]
pub mod updater;
#[cfg(feature = "desktop-client")]
pub mod user;
pub mod util;
#[cfg(feature = "desktop-client")]
pub mod vault_sync;
#[cfg(feature = "desktop-client")]
pub mod wave;

pub const APP_NAME: &str = "vessel";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(feature = "desktop-client")]
const MAX_LOG_FILE_BYTES: u64 = 5 * 1024 * 1024;

#[macro_export]
macro_rules! dlog {
    ($($arg:tt)*) => {{
        $crate::log_message(&format!($($arg)*));
    }};
}

pub fn sanitize_log_line(msg: &str) -> String {
    msg.chars()
        .map(|c| match c {
            '\r' | '\n' => ' ',
            c if c.is_control() && c != '\t' => '?',
            c => c,
        })
        .collect()
}

#[cfg(feature = "desktop-client")]
fn open_safe_log_file(path: &std::path::Path) -> Option<std::fs::File> {
    if let Some(parent) = path.parent() {
        if std::fs::symlink_metadata(parent).is_ok_and(|m| m.file_type().is_symlink()) {
            return None;
        }
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() || !meta.is_file() {
            return None;
        }
        if meta.len() > MAX_LOG_FILE_BYTES {
            let backup = path.with_extension("log.old");
            if !std::fs::symlink_metadata(&backup).is_ok_and(|m| m.file_type().is_symlink()) {
                let _ = crate::fs_util::replace_file_atomic(path, &backup);
            }
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .custom_flags(crate::unix_o_nofollow_flag())
            .open(path)
            .ok()
    }
    #[cfg(not(unix))]
    {
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .ok()
    }
}

pub fn log_message(msg: &str) {
    let clean = sanitize_log_line(msg);
    if debug_logging_enabled() {
        eprintln!("{clean}");
    }
    #[cfg(feature = "desktop-client")]
    {
        use std::io::Write;
        use std::sync::{OnceLock, mpsc};

        static LOG_TX: OnceLock<mpsc::SyncSender<String>> = OnceLock::new();
        let tx = LOG_TX.get_or_init(|| {
            // Привязываем `vessel-common::dlog!` к тому же неблокирующему приёмнику.
            vessel_common::set_log_sink(log_message);
            let (tx, rx) = mpsc::sync_channel::<String>(1024);
            let _ = std::thread::Builder::new()
                .name("vessel-log".to_string())
                .spawn(move || {
                    let path = crate::config::AppPaths::discover()
                        .map(|p| p.data_dir.join("vessel.log"))
                        .unwrap_or_else(|_| std::env::temp_dir().join("vessel.log"));
                    let mut file_opt = open_safe_log_file(&path);
                    let mut lines_since_stat: u32 = 0;
                    while let Ok(line) = rx.recv() {
                        lines_since_stat = lines_since_stat.wrapping_add(1);
                        if lines_since_stat % 64 == 0
                            && let Some(ref file) = file_opt
                            && let Ok(meta) = file.metadata()
                            && meta.len() > MAX_LOG_FILE_BYTES
                        {
                            drop(file_opt.take());
                            file_opt = open_safe_log_file(&path);
                        }
                        if let Some(ref mut file) = file_opt {
                            let _ = writeln!(file, "{line}");
                        }
                    }
                });
            tx
        });
        let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f");
        // Неблокирующий `try_send`: переполнение буфера отбрасывает строку вместо фриза аудио/UI/Tokio.
        let _ = tx.try_send(format!("[{now}] {clean}"));
    }
}

/// Включён ли диагностический вывод в stderr (VESSEL_DEBUG=1).
pub fn debug_logging_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        matches!(
            std::env::var("VESSEL_DEBUG").ok().as_deref(),
            Some("1") | Some("true") | Some("on")
        )
    })
}
