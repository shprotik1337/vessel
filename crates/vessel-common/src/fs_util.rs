//! Базовые файловые и платформенные примитивы без зависимостей от доменных слоёв.

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

#[cfg(unix)]
pub fn unix_o_nofollow_flag() -> i32 {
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
        all(
            target_os = "linux",
            any(
                target_arch = "x86_64",
                target_arch = "x86",
                target_arch = "aarch64",
                target_arch = "arm"
            )
        ),
        target_os = "macos"
    )))]
    {
        0
    }
}

#[cfg(windows)]
pub fn replace_file_atomic(src: &Path, dst: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
    const MOVEFILE_WRITE_THROUGH: u32 = 0x8;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileExW(
            lp_existing_file_name: *const u16,
            lp_new_file_name: *const u16,
            dw_flags: u32,
        ) -> i32;
    }
    let mut src_w: Vec<u16> = src.as_os_str().encode_wide().collect();
    src_w.push(0);
    let mut dst_w: Vec<u16> = dst.as_os_str().encode_wide().collect();
    dst_w.push(0);
    let ok = unsafe {
        MoveFileExW(
            src_w.as_ptr(),
            dst_w.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok != 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(not(windows))]
pub fn replace_file_atomic(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::rename(src, dst)
}

pub fn is_windows_reserved_device_name(stem: &str) -> bool {
    let base = stem
        .split('.')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_uppercase();
    matches!(
        base.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// Проверяет, что `file://` URL указывает строго на локальный путь без удалённого хоста/UNC-шары
/// (предотвращает SMB/NTLM-утечки при открытии/копировании `file://evil/share/...`).
pub fn validate_safe_local_file_url(url: &url::Url) -> Result<PathBuf> {
    if url.scheme() != "file" {
        bail!("ожидалась схема file://");
    }
    if let Some(host) = url.host_str() {
        if !host.is_empty() && !host.eq_ignore_ascii_case("localhost") {
            bail!("удалённые и сетевые file:// адреса (UNC/SMB) запрещены");
        }
    }
    let path = url
        .to_file_path()
        .map_err(|_| anyhow::anyhow!("повреждённый локальный путь"))?;
    let raw = path.to_string_lossy();
    if raw.starts_with(r"\\")
        || raw.starts_with("//")
        || raw.starts_with(r"\/")
        || raw.starts_with(r"/\")
    {
        bail!("UNC и сетевые пути запрещены");
    }
    for comp in path.components() {
        if let std::path::Component::Prefix(prefix) = comp {
            if matches!(
                prefix.kind(),
                std::path::Prefix::UNC(..)
                    | std::path::Prefix::VerbatimUNC(..)
                    | std::path::Prefix::DeviceNS(..)
            ) {
                bail!("UNC и device-пути запрещены");
            }
        }
    }
    Ok(path)
}
