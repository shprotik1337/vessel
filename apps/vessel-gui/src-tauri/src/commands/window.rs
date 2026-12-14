use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static LAST_MAXIMIZE_TOGGLE_MS: AtomicU64 = AtomicU64::new(0);

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn within_maximize_guard(ms: u64) -> bool {
    let last = LAST_MAXIMIZE_TOGGLE_MS.load(Ordering::Relaxed);
    last != 0 && now_epoch_ms().saturating_sub(last) < ms
}

/// Свернуть окно
#[tauri::command]
pub fn window_minimize(window: tauri::Window) -> Result<(), String> {
    if within_maximize_guard(280) {
        return Ok(());
    }
    window.minimize().map_err(|e| e.to_string())
}

/// Переключить разворачивание окна на весь экран
#[tauri::command]
pub fn window_toggle_maximize(window: tauri::Window) -> Result<(), String> {
    let now = now_epoch_ms();
    let prev = LAST_MAXIMIZE_TOGGLE_MS.load(Ordering::Relaxed);
    if prev != 0 && now.saturating_sub(prev) < 160 {
        return Ok(());
    }
    LAST_MAXIMIZE_TOGGLE_MS.store(now, Ordering::Relaxed);

    let _ = window.unminimize();
    let is_max = window.is_maximized().unwrap_or(false);
    if is_max {
        window.unmaximize().map_err(|e| e.to_string())?;
    } else {
        window.maximize().map_err(|e| e.to_string())?;
    }
    let _ = window.show();
    let _ = window.set_focus();
    Ok(())
}

/// Проверить, развернуто ли окно
#[tauri::command]
pub fn window_is_maximized(window: tauri::Window) -> Result<bool, String> {
    window.is_maximized().map_err(|e| e.to_string())
}

/// Закрыть окно (свернуть в системный трей)
#[tauri::command]
pub fn window_close(window: tauri::Window) -> Result<(), String> {
    if within_maximize_guard(280) {
        return Ok(());
    }
    window.hide().map_err(|e| e.to_string())
}

/// Начать перемещение окна (drag)
#[tauri::command]
pub fn window_start_dragging(window: tauri::Window) -> Result<(), String> {
    window.start_dragging().map_err(|e| e.to_string())
}

/// Установить масштаб отображения Webview
#[tauri::command]
pub fn window_set_zoom(window: tauri::WebviewWindow, scale: f64) -> Result<(), String> {
    if !scale.is_finite() {
        return Err("Некорректный масштаб окна".to_string());
    }
    let clamped = scale.clamp(0.5, 2.0);
    window.set_zoom(clamped).map_err(|e| e.to_string())
}
