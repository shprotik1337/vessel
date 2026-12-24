//! Глобальные горячие клавиши: работают, когда окно Vessel не в фокусе.
//!
//! Windows привязывает сочетание к потоку, который его запросил, и присылает
//! нажатия в очередь сообщений этого же потока. Поэтому у клавиш свой поток,
//! а команда передаёт ему готовый список. Нажатие уходит событием главному окну.

use tauri::Emitter;

/// Больше действий в интерфейсе нет: лишнее — ошибка вызывающего кода.
const MAX_BINDINGS: usize = 32;

pub use vessel_core::ipc::GlobalHotkey;

/// Код клавиши Windows для `KeyboardEvent.code`.
fn virtual_key(code: &str) -> Option<u32> {
    let single = |prefix: &str| -> Option<u32> {
        let rest = code.strip_prefix(prefix)?.as_bytes();
        (rest.len() == 1).then(|| u32::from(rest[0]))
    };
    if let Some(letter) = single("Key").filter(|key| (0x41..=0x5A).contains(key)) {
        return Some(letter);
    }
    if let Some(digit) = single("Digit").filter(|key| (0x30..=0x39).contains(key)) {
        return Some(digit);
    }
    if let Some(digit) = single("Numpad").filter(|key| (0x30..=0x39).contains(key)) {
        return Some(digit + 0x30);
    }
    if let Some(number) = code.strip_prefix('F').and_then(|n| n.parse::<u32>().ok()) {
        return (1..=24).contains(&number).then_some(0x6F + number);
    }
    Some(match code {
        "Backspace" => 0x08,
        "Space" => 0x20,
        "PageUp" => 0x21,
        "PageDown" => 0x22,
        "End" => 0x23,
        "Home" => 0x24,
        "ArrowLeft" => 0x25,
        "ArrowUp" => 0x26,
        "ArrowRight" => 0x27,
        "ArrowDown" => 0x28,
        "Insert" => 0x2D,
        "Delete" => 0x2E,
        "NumpadMultiply" => 0x6A,
        "NumpadAdd" => 0x6B,
        "NumpadSubtract" => 0x6D,
        "NumpadDecimal" => 0x6E,
        "NumpadDivide" => 0x6F,
        "MediaTrackNext" => 0xB0,
        "MediaTrackPrevious" => 0xB1,
        "MediaStop" => 0xB2,
        "MediaPlayPause" => 0xB3,
        "Semicolon" => 0xBA,
        "Equal" => 0xBB,
        "Comma" => 0xBC,
        "Minus" => 0xBD,
        "Period" => 0xBE,
        "Slash" => 0xBF,
        "Backquote" => 0xC0,
        "BracketLeft" => 0xDB,
        "Backslash" => 0xDC,
        "BracketRight" => 0xDD,
        "Quote" => 0xDE,
        "IntlBackslash" => 0xE2,
        _ => return None,
    })
}

/// Обычную клавишу без Ctrl или Alt занимать нельзя: она перестанет печатать во всей системе.
fn is_safe(hotkey: &GlobalHotkey, key: u32) -> bool {
    let function_key = (0x70..=0x87).contains(&key);
    let media_key = (0xB0..=0xB3).contains(&key);
    hotkey.ctrl || hotkey.alt || function_key || media_key
}

/// Заменяет все глобальные сочетания. Возвращает id тех, которые занять не удалось.
pub fn replace(app: &tauri::AppHandle, hotkeys: Vec<GlobalHotkey>) -> Result<Vec<String>, String> {
    let malformed = |hotkey: &GlobalHotkey| hotkey.id.len() > 32 || hotkey.code.len() > 24;
    if hotkeys.len() > MAX_BINDINGS || hotkeys.iter().any(malformed) {
        return Err("Неверный список горячих клавиш".to_string());
    }
    let app = app.clone();
    platform::replace(
        move |id| {
            let _ = app.emit_to("main", "global-hotkey", id);
        },
        hotkeys,
    )
}

#[cfg(windows)]
mod platform {
    use super::{is_safe, virtual_key, GlobalHotkey};
    use std::ffi::c_void;
    use std::ptr::null_mut;
    use std::sync::mpsc::{channel, Receiver, Sender};
    use std::sync::{Mutex, OnceLock};
    use std::time::Duration;

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct Message {
        hwnd: *mut c_void,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        point: Point,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn RegisterHotKey(hwnd: *mut c_void, id: i32, modifiers: u32, key: u32) -> i32;
        fn UnregisterHotKey(hwnd: *mut c_void, id: i32) -> i32;
        fn GetMessageW(message: *mut Message, hwnd: *mut c_void, min: u32, max: u32) -> i32;
        fn PeekMessageW(
            message: *mut Message,
            hwnd: *mut c_void,
            min: u32,
            max: u32,
            remove: u32,
        ) -> i32;
        fn PostThreadMessageW(thread: u32, message: u32, w_param: usize, l_param: isize) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThreadId() -> u32;
    }

    const WM_HOTKEY: u32 = 0x0312;
    const WM_APP: u32 = 0x8000;
    const MOD_ALT: u32 = 0x1;
    const MOD_CONTROL: u32 = 0x2;
    const MOD_SHIFT: u32 = 0x4;
    const MOD_NOREPEAT: u32 = 0x4000;
    const REPLY_TIMEOUT: Duration = Duration::from_secs(2);

    struct Job {
        hotkeys: Vec<GlobalHotkey>,
        reply: Sender<Vec<String>>,
    }

    struct Worker {
        thread: u32,
        jobs: Sender<Job>,
    }

    static WORKER: OnceLock<Mutex<Option<Worker>>> = OnceLock::new();

    pub fn replace(
        on_press: impl Fn(&str) + Send + 'static,
        hotkeys: Vec<GlobalHotkey>,
    ) -> Result<Vec<String>, String> {
        let unavailable = || "Глобальные клавиши сейчас недоступны".to_string();
        let mut slot = WORKER
            .get_or_init(|| Mutex::new(None))
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if slot.is_none() {
            if hotkeys.is_empty() {
                return Ok(Vec::new());
            }
            *slot = Some(spawn(on_press).ok_or_else(unavailable)?);
        }
        let (reply, answer) = channel();
        let sent = slot.as_ref().is_some_and(|worker| {
            worker.jobs.send(Job { hotkeys, reply }).is_ok()
                && unsafe { PostThreadMessageW(worker.thread, WM_APP, 0, 0) } != 0
        });
        if !sent {
            *slot = None;
            return Err(unavailable());
        }
        answer
            .recv_timeout(REPLY_TIMEOUT)
            .map_err(|_| unavailable())
    }

    fn spawn(on_press: impl Fn(&str) + Send + 'static) -> Option<Worker> {
        let (jobs, inbox) = channel();
        let (ready, started) = channel();
        std::thread::Builder::new()
            .name("global-hotkeys".to_string())
            .spawn(move || {
                let mut message = empty_message();
                // Первое обращение создаёт очередь сообщений потока: до него писать в неё некуда
                unsafe { PeekMessageW(&mut message, null_mut(), WM_APP, WM_APP, 0) };
                if ready.send(unsafe { GetCurrentThreadId() }).is_ok() {
                    run(&on_press, &inbox);
                }
            })
            .ok()?;
        let thread = started.recv_timeout(REPLY_TIMEOUT).ok()?;
        Some(Worker { thread, jobs })
    }

    fn run(on_press: &impl Fn(&str), inbox: &Receiver<Job>) {
        let mut active: Vec<(i32, String)> = Vec::new();
        let mut message = empty_message();
        while unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } > 0 {
            match message.message {
                WM_HOTKEY => {
                    if let Some((_, id)) =
                        active.iter().find(|(n, _)| *n as usize == message.w_param)
                    {
                        on_press(id);
                    }
                }
                WM_APP => {
                    while let Ok(job) = inbox.try_recv() {
                        for (number, _) in active.drain(..) {
                            unsafe { UnregisterHotKey(null_mut(), number) };
                        }
                        let mut busy = Vec::new();
                        for (number, hotkey) in (1..).zip(job.hotkeys) {
                            if register(number, &hotkey) {
                                active.push((number, hotkey.id));
                            } else {
                                busy.push(hotkey.id);
                            }
                        }
                        let _ = job.reply.send(busy);
                    }
                }
                _ => {}
            }
        }
    }

    fn register(number: i32, hotkey: &GlobalHotkey) -> bool {
        let Some(key) = virtual_key(&hotkey.code).filter(|key| is_safe(hotkey, *key)) else {
            return false;
        };
        let mut modifiers = 0;
        if hotkey.ctrl {
            modifiers |= MOD_CONTROL;
        }
        if hotkey.alt {
            modifiers |= MOD_ALT;
        }
        if hotkey.shift {
            modifiers |= MOD_SHIFT;
        }
        if !hotkey.repeat {
            modifiers |= MOD_NOREPEAT;
        }
        unsafe { RegisterHotKey(null_mut(), number, modifiers, key) != 0 }
    }

    fn empty_message() -> Message {
        Message {
            hwnd: null_mut(),
            message: 0,
            w_param: 0,
            l_param: 0,
            time: 0,
            point: Point { x: 0, y: 0 },
        }
    }
}

/// X11: перехват через XGrabKey. Под Wayland приложению это недоступно (XWayland видел бы
/// нажатия только в своих окнах), поэтому все сочетания честно возвращаются как незанятые.
#[cfg(target_os = "linux")]
mod platform {
    use super::{is_safe, virtual_key, GlobalHotkey};
    use global_hotkey::hotkey::{Code, HotKey, Modifiers};
    use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
    use std::sync::{Arc, Mutex, OnceLock, PoisonError};

    type Bindings = Arc<Mutex<Vec<(HotKey, String, bool)>>>;

    struct State {
        manager: GlobalHotKeyManager,
        active: Bindings,
    }

    static STATE: OnceLock<Mutex<Option<State>>> = OnceLock::new();

    fn is_wayland() -> bool {
        std::env::var_os("WAYLAND_DISPLAY").is_some()
            || std::env::var("XDG_SESSION_TYPE").is_ok_and(|kind| kind == "wayland")
    }

    pub(super) fn parse(hotkey: &GlobalHotkey) -> Option<HotKey> {
        virtual_key(&hotkey.code).filter(|key| is_safe(hotkey, *key))?;
        // Имена `Code` совпадают с `KeyboardEvent.code`.
        let code: Code = hotkey.code.parse().ok()?;
        let mut modifiers = Modifiers::empty();
        modifiers.set(Modifiers::CONTROL, hotkey.ctrl);
        modifiers.set(Modifiers::ALT, hotkey.alt);
        modifiers.set(Modifiers::SHIFT, hotkey.shift);
        Some(HotKey::new(Some(modifiers), code))
    }

    fn start(on_press: impl Fn(&str) + Send + 'static) -> Option<State> {
        let manager = GlobalHotKeyManager::new().ok()?;
        let active: Bindings = Arc::default();
        let listening = Arc::clone(&active);
        std::thread::Builder::new()
            .name("global-hotkeys".to_string())
            .spawn(move || {
                let mut held = std::collections::HashSet::new();
                while let Ok(event) = GlobalHotKeyEvent::receiver().recv() {
                    if event.state == HotKeyState::Released {
                        held.remove(&event.id);
                        continue;
                    }
                    let first = held.insert(event.id);
                    let pressed = listening
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .iter()
                        .find(|(key, _, repeat)| key.id() == event.id && (first || *repeat))
                        .map(|(_, id, _)| id.clone());
                    if let Some(id) = pressed {
                        on_press(&id);
                    }
                }
            })
            .ok()?;
        Some(State { manager, active })
    }

    pub fn replace(
        on_press: impl Fn(&str) + Send + 'static,
        hotkeys: Vec<GlobalHotkey>,
    ) -> Result<Vec<String>, String> {
        let all_busy =
            |hotkeys: Vec<GlobalHotkey>| Ok(hotkeys.into_iter().map(|hotkey| hotkey.id).collect());
        if is_wayland() {
            return all_busy(hotkeys);
        }
        let mut slot = STATE
            .get_or_init(|| Mutex::new(None))
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if slot.is_none() {
            if hotkeys.is_empty() {
                return Ok(Vec::new());
            }
            *slot = start(on_press);
        }
        let Some(state) = slot.as_ref() else {
            return all_busy(hotkeys);
        };
        let mut active = state.active.lock().unwrap_or_else(PoisonError::into_inner);
        for (key, _, _) in active.drain(..) {
            let _ = state.manager.unregister(key);
        }
        let mut busy = Vec::new();
        for hotkey in hotkeys {
            match parse(&hotkey).filter(|key| state.manager.register(*key).is_ok()) {
                Some(key) => active.push((key, hotkey.id, hotkey.repeat)),
                None => busy.push(hotkey.id),
            }
        }
        Ok(busy)
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod platform {
    use super::GlobalHotkey;

    pub fn replace(
        _: impl Fn(&str) + Send + 'static,
        hotkeys: Vec<GlobalHotkey>,
    ) -> Result<Vec<String>, String> {
        Ok(hotkeys.into_iter().map(|hotkey| hotkey.id).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hotkey(code: &str, ctrl: bool) -> GlobalHotkey {
        GlobalHotkey {
            id: "toggle".to_string(),
            ctrl,
            alt: false,
            shift: true,
            code: code.to_string(),
            repeat: false,
        }
    }

    #[test]
    fn known_codes_map_to_windows_keys() {
        assert_eq!(virtual_key("KeyP"), Some(0x50));
        assert_eq!(virtual_key("Digit0"), Some(0x30));
        assert_eq!(virtual_key("Numpad5"), Some(0x65));
        assert_eq!(virtual_key("F1"), Some(0x70));
        assert_eq!(virtual_key("F24"), Some(0x87));
        assert_eq!(virtual_key("ArrowRight"), Some(0x27));
        assert_eq!(virtual_key("MediaPlayPause"), Some(0xB3));
    }

    #[test]
    fn unknown_codes_are_rejected() {
        for code in [
            "", "F0", "F25", "F+1x", "Key", "Keyp", "KeyPP", "Digit", "Escape", "Enter", "MetaLeft",
        ] {
            assert_eq!(virtual_key(code), None, "{code}");
        }
    }

    #[test]
    fn plain_typing_keys_are_never_taken() {
        let safe =
            |code: &str, ctrl: bool| is_safe(&hotkey(code, ctrl), virtual_key(code).unwrap());
        assert!(!safe("Space", false));
        assert!(!safe("KeyA", false));
        assert!(safe("KeyA", true));
        assert!(safe("F9", false));
        assert!(safe("MediaTrackNext", false));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn keyboard_event_codes_parse_on_linux() {
        for code in [
            "KeyP", "Digit0", "Numpad5", "F1", "F24", "ArrowRight", "Space", "Comma",
            "Backquote", "BracketLeft", "NumpadAdd", "MediaPlayPause", "MediaTrackNext",
            "MediaTrackPrevious", "MediaStop",
        ] {
            assert!(platform::parse(&hotkey(code, true)).is_some(), "{code}");
        }
        assert!(platform::parse(&hotkey("KeyA", false)).is_none());
    }

    /// Нажимает настоящие клавиши, поэтому запускается только вручную:
    /// `cargo test -p vessel real_key_press -- --ignored`.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn real_key_press_reaches_the_handler() {
        use std::time::Duration;

        #[link(name = "user32")]
        unsafe extern "system" {
            fn keybd_event(key: u8, scan: u8, flags: u32, extra: usize);
        }
        const CTRL_SHIFT_F22: [u8; 3] = [0x11, 0x10, 0x85];
        let press = || unsafe {
            CTRL_SHIFT_F22
                .iter()
                .for_each(|key| keybd_event(*key, 0, 0, 0));
            CTRL_SHIFT_F22
                .iter()
                .rev()
                .for_each(|key| keybd_event(*key, 0, 2, 0));
        };
        let (sender, pressed) = std::sync::mpsc::channel();
        let bind = |hotkeys| {
            let sender = sender.clone();
            platform::replace(move |id| drop(sender.send(id.to_string())), hotkeys)
        };

        assert_eq!(
            bind(vec![hotkey("F22", true), hotkey("KeyA", false)]),
            Ok(vec!["toggle".to_string()])
        );
        press();
        assert_eq!(
            pressed.recv_timeout(Duration::from_secs(2)).as_deref(),
            Ok("toggle")
        );

        assert_eq!(bind(Vec::new()), Ok(Vec::new()));
        press();
        assert!(pressed.recv_timeout(Duration::from_millis(500)).is_err());
    }
}
