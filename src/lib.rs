pub mod action;
pub mod app;
pub mod audio;
pub mod config;
pub mod credentials;
pub mod effect;
pub mod importer;
pub mod http_util;
#[cfg(feature = "server-providers")]
pub mod lyrics;

#[cfg(unix)]
pub(crate) fn unix_o_nofollow_flag() -> i32 {
    #[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "x86")))]
    {
        0x20000
    }
    #[cfg(all(target_os = "linux", any(target_arch = "aarch64", target_arch = "arm")))]
    {
        0x8000
    }
    #[cfg(target_os = "macos")]
    {
        0x0100
    }
    #[cfg(not(any(
        all(target_os = "linux", any(target_arch = "x86_64", target_arch = "x86", target_arch = "aarch64", target_arch = "arm")),
        target_os = "macos"
    )))]
    {
        0
    }
}
pub mod model;
pub mod onboarding;
pub mod protocol;
pub mod provider;
pub mod recommendation;
pub mod runtime;
pub mod secrets;
pub mod storage;
pub mod updater;
pub mod user;
pub mod util;
pub mod vault_sync;
pub mod wave;

pub const APP_NAME: &str = "vessel";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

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
                let _ = std::fs::rename(path, backup);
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
    use std::io::Write;
    static LOG_FILE: std::sync::OnceLock<
        std::sync::Mutex<Option<(std::path::PathBuf, std::fs::File)>>,
    > = std::sync::OnceLock::new();
    let file_lock = LOG_FILE.get_or_init(|| {
        #[cfg(feature = "desktop-client")]
        let path = crate::config::AppPaths::discover()
            .map(|p| p.data_dir.join("vessel.log"))
            .unwrap_or_else(|_| std::env::temp_dir().join("vessel.log"));
        #[cfg(not(feature = "desktop-client"))]
        let path = std::env::temp_dir().join("vessel.log");
        let file = open_safe_log_file(&path).map(|f| (path, f));
        std::sync::Mutex::new(file)
    });

    if let Ok(mut guard) = file_lock.lock() {
        if let Some((path, file)) = guard.as_mut() {
            if let Ok(meta) = file.metadata()
                && meta.len() > MAX_LOG_FILE_BYTES
            {
                let path_clone = path.clone();
                *guard = None;
                if let Some(reopened) = open_safe_log_file(&path_clone) {
                    *guard = Some((path_clone, reopened));
                }
            }
        }
        if let Some((_, file)) = guard.as_mut() {
            let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f");
            let _ = writeln!(file, "[{now}] {clean}");
        }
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
