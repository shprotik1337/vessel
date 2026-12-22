//! Общий нижний слой примитивов Vessel (`vessel-common`):
//! SSRF-резолвер, безопасные файловые операции, ограниченный HTTP-reader,
//! трейт `MusicProvider`, `ProviderRuntimeConfig` и подключаемый логгер `dlog!`.
//!
//! Этот крейт намеренно не зависит от `vessel-core`, `rusqlite`, `cpal`, `symphonia`,
//! `keyring` или `deno_core`, чтобы разрывать связность между `vessel-providers` и `vessel-core`.

pub mod audio_error;
pub mod config;
pub mod fs_util;
pub mod hls;
pub mod http_util;
pub mod provider;
pub mod ssrf;

pub use vessel_protocol::{model, protocol};

use std::sync::OnceLock;

type LogSink = fn(&str);

static LOG_SINK: OnceLock<LogSink> = OnceLock::new();

/// Регистрирует глобальный приёмник диагностических логов `dlog!` (например, неблокирующий
/// файловый логгер `vessel-core` на десктопе). Повторный вызов игнорируется.
pub fn set_log_sink(sink: LogSink) {
    let _ = LOG_SINK.set(sink);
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

pub fn log_message(msg: &str) {
    if let Some(sink) = LOG_SINK.get() {
        sink(msg);
    }
}

#[macro_export]
macro_rules! dlog {
    ($($arg:tt)*) => {{
        $crate::log_message(&format!($($arg)*));
    }};
}
