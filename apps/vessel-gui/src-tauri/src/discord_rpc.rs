use std::{
    io::{Read, Write},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde_json::json;
use uuid::Uuid;
use vessel_core::{
    app::PlaybackStatus,
    config::{DiscordRpcSettings, DiscordStatusFormat},
    model::{ProviderKind, TrackRef},
};

const DEFAULT_CLIENT_ID: &str = "1575313641517883463"; // Registered as "Vessel"
const MAX_IMAGE_URL_LENGTH: usize = 256;
const IPC_IO_TIMEOUT: Duration = Duration::from_secs(2);

#[cfg(windows)]
type IpcStream = std::fs::File;

#[cfg(windows)]
mod win_pipe {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;
    use std::time::{Duration, Instant};

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn PeekNamedPipe(
            hNamedPipe: *mut c_void,
            lpBuffer: *mut c_void,
            nBufferSize: u32,
            lpBytesRead: *mut u32,
            lpTotalBytesAvail: *mut u32,
            lpBytesLeftThisMessage: *mut u32,
        ) -> i32;
    }

    pub fn check_alive(file: &std::fs::File) -> std::io::Result<()> {
        let mut avail: u32 = 0;
        let ok = unsafe {
            PeekNamedPipe(
                file.as_raw_handle(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut avail,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            Err(std::io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    /// Ждёт появления хотя бы `min_bytes` в Windows named pipe с ограниченным таймаутом,
    /// чтобы зависший канал не блокировал поток Discord RPC бесконечно.
    pub fn wait_readable(
        file: &std::fs::File,
        min_bytes: usize,
        timeout: Duration,
    ) -> std::io::Result<()> {
        let deadline = Instant::now() + timeout;
        loop {
            let mut avail: u32 = 0;
            let ok = unsafe {
                PeekNamedPipe(
                    file.as_raw_handle(),
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    &mut avail,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 {
                return Err(std::io::Error::last_os_error());
            }
            if (avail as usize) >= min_bytes {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "Discord IPC pipe read timed out",
                ));
            }
            std::thread::sleep(Duration::from_millis(15));
        }
    }
}

#[cfg(unix)]
type IpcStream = std::os::unix::net::UnixStream;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct RoomRpcInfo {
    pub id: String,
    pub title: String,
    pub is_private: bool,
    pub member_count: u32,
    pub max_members: u32,
}

pub struct DiscordRpc {
    client_id: String,
    stream: Option<IpcStream>,
    last_connect_attempt: Option<Instant>,
    last_activity_hash: u64,
    has_active_presence: bool,
    last_position_ms: u64,
    last_position_at: Instant,
}

impl Default for DiscordRpc {
    fn default() -> Self {
        Self::new(DEFAULT_CLIENT_ID)
    }
}

impl DiscordRpc {
    pub fn new(client_id: impl Into<String>) -> Self {
        Self {
            client_id: client_id.into(),
            stream: None,
            last_connect_attempt: None,
            last_activity_hash: 0,
            has_active_presence: false,
            last_position_ms: 0,
            last_position_at: Instant::now(),
        }
    }

    pub fn set_client_id(&mut self, client_id: Option<&str>) {
        let new_id = client_id
            .filter(|id| !id.trim().is_empty())
            .unwrap_or(DEFAULT_CLIENT_ID)
            .to_string();
        if self.client_id != new_id {
            self.client_id = new_id;
            self.disconnect();
        }
    }

    pub fn disconnect(&mut self) {
        if let Some(mut stream) = self.stream.take() {
            if self.has_active_presence {
                let _ = send_clear_activity(&mut stream);
            }
        }
        self.stream = None;
        self.has_active_presence = false;
        self.last_activity_hash = 0;
    }

    fn ensure_connected(&mut self) -> bool {
        if self.stream.is_some() {
            return true;
        }

        let now = Instant::now();
        if let Some(last) = self.last_connect_attempt {
            if now.duration_since(last) < Duration::from_secs(5) {
                return false;
            }
        }
        self.last_connect_attempt = Some(now);

        match connect_ipc(&self.client_id) {
            Ok(stream) => {
                vessel_core::dlog!("[discord-rpc] connected to Discord IPC pipe");
                self.stream = Some(stream);
                true
            }
            Err(_err) => false,
        }
    }

    fn clear_if_active(&mut self) {
        if self.has_active_presence {
            if self.ensure_connected() {
                if let Some(stream) = self.stream.as_mut() {
                    let _ = send_clear_activity(stream);
                }
            }
            self.has_active_presence = false;
            self.last_activity_hash = 0;
        }
    }

    pub fn update(
        &mut self,
        enabled: bool,
        settings: &DiscordRpcSettings,
        language: &str,
        status: PlaybackStatus,
        now_playing: Option<&TrackRef>,
        position_ms: u64,
        duration_ms: u64,
        room: Option<&RoomRpcInfo>,
    ) {
        if !enabled {
            self.clear_if_active();
            return;
        }

        let active_room = room.filter(|_| settings.show_room);
        let paused_hidden = status == PlaybackStatus::Paused && !settings.show_paused;
        if paused_hidden {
            self.clear_if_active();
            return;
        }

        let now = Instant::now();
        use std::hash::{Hash, Hasher};

        if status == PlaybackStatus::Stopped || now_playing.is_none() {
            let Some(room_info) = active_room else {
                self.clear_if_active();
                return;
            };

            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            2u8.hash(&mut hasher);
            settings.hash(&mut hasher);
            language.hash(&mut hasher);
            room_info.hash(&mut hasher);
            let hash = hasher.finish();

            if hash == self.last_activity_hash {
                return;
            }
            if !self.ensure_connected() {
                return;
            }

            self.last_activity_hash = hash;
            self.last_position_ms = 0;
            self.last_position_at = now;

            let activity = build_room_idle_activity(room_info, settings, language);
            let res = if let Some(stream) = self.stream.as_mut() {
                send_activity_json(stream, activity)
            } else {
                Ok(())
            };
            match res {
                Ok(()) => self.has_active_presence = true,
                Err(err) => {
                    vessel_core::dlog!("[discord-rpc] error sending room activity: {err}");
                    self.disconnect();
                }
            }
            return;
        }

        let track = now_playing.unwrap();

        let track_key = track.provider_key();
        let status_code = match status {
            PlaybackStatus::Playing => 1u8,
            PlaybackStatus::Paused => 2u8,
            _ => 0u8,
        };

        let elapsed_since_pos = now.duration_since(self.last_position_at).as_millis() as u64;
        let expected_pos = if status == PlaybackStatus::Playing {
            self.last_position_ms + elapsed_since_pos
        } else {
            self.last_position_ms
        };
        let is_seek = (position_ms as i64 - expected_pos as i64).abs() > 3500;

        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        1u8.hash(&mut hasher);
        track_key.hash(&mut hasher);
        status_code.hash(&mut hasher);
        settings.hash(&mut hasher);
        language.hash(&mut hasher);
        active_room.hash(&mut hasher);
        let hash = hasher.finish();

        if hash == self.last_activity_hash && !is_seek {
            return;
        }

        if !self.ensure_connected() {
            return;
        }

        self.last_activity_hash = hash;
        self.last_position_ms = position_ms;
        self.last_position_at = now;

        let activity = build_playback_activity(
            track,
            settings,
            language,
            status,
            position_ms,
            duration_ms,
            active_room,
        );
        let res = if let Some(stream) = self.stream.as_mut() {
            send_activity_json(stream, activity)
        } else {
            Ok(())
        };

        match res {
            Ok(()) => {
                self.has_active_presence = true;
            }
            Err(err) => {
                vessel_core::dlog!("[discord-rpc] error sending activity: {err}");
                self.disconnect();
            }
        }
    }
}

fn connect_ipc(client_id: &str) -> std::io::Result<IpcStream> {
    #[cfg(windows)]
    let mut stream = {
        use std::os::windows::fs::OpenOptionsExt;
        // SECURITY_SQOS_PRESENT (0x0010_0000) | SECURITY_ANONYMOUS (0x0000_0000):
        // запрещает серверу именованного канала олицетворение (impersonation) клиента.
        const SECURITY_SQOS_ANONYMOUS: u32 = 0x0010_0000;
        let mut found = None;
        for i in 0..10 {
            let path = format!(r"\\.\pipe\discord-ipc-{}", i);
            if let Ok(file) = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .custom_flags(SECURITY_SQOS_ANONYMOUS)
                .open(&path)
            {
                found = Some(file);
                break;
            }
        }
        found.ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::NotFound, "Discord IPC pipe not found")
        })?
    };

    #[cfg(unix)]
    let mut stream = {
        use std::os::unix::fs::{FileTypeExt, MetadataExt};
        let my_uid = std::fs::metadata("/proc/self").ok().map(|m| m.uid());
        let dirs = [
            std::env::var("XDG_RUNTIME_DIR").ok(),
            std::env::var("TMPDIR").ok(),
            std::env::var("TMP").ok(),
            std::env::var("TEMP").ok(),
            Some("/tmp".to_string()),
        ];
        let mut found = None;
        for dir in dirs.into_iter().flatten() {
            for i in 0..10 {
                let path = std::path::Path::new(&dir).join(format!("discord-ipc-{}", i));
                let Ok(meta) = std::fs::symlink_metadata(&path) else {
                    continue;
                };
                if meta.file_type().is_symlink() || !meta.file_type().is_socket() {
                    continue;
                }
                if let Some(uid) = my_uid {
                    if meta.uid() != uid {
                        continue;
                    }
                }
                if let Ok(s) = std::os::unix::net::UnixStream::connect(&path) {
                    let _ = s.set_read_timeout(Some(IPC_IO_TIMEOUT));
                    let _ = s.set_write_timeout(Some(IPC_IO_TIMEOUT));
                    found = Some(s);
                    break;
                }
            }
            if found.is_some() {
                break;
            }
        }
        found.ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::NotFound, "Discord IPC socket not found")
        })?
    };

    // Handshake: Opcode 0
    let handshake_payload = json!({
        "v": 1,
        "client_id": client_id
    })
    .to_string();

    write_frame(&mut stream, 0, handshake_payload.as_bytes())?;

    let (_op, _body) = read_frame(&mut stream)?;

    Ok(stream)
}

fn write_frame(stream: &mut IpcStream, opcode: u32, payload: &[u8]) -> std::io::Result<()> {
    #[cfg(windows)]
    win_pipe::check_alive(stream)?;
    let mut header = [0u8; 8];
    header[0..4].copy_from_slice(&opcode.to_le_bytes());
    header[4..8].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    stream.write_all(&header)?;
    stream.write_all(payload)?;
    stream.flush()?;
    Ok(())
}

fn read_exact_with_timeout(stream: &mut IpcStream, buf: &mut [u8]) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        let deadline = Instant::now() + IPC_IO_TIMEOUT;
        let mut offset = 0;
        while offset < buf.len() {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "Discord IPC pipe read timed out",
                ));
            }
            win_pipe::wait_readable(stream, 1, remaining)?;
            let n = stream.read(&mut buf[offset..])?;
            if n == 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "Discord IPC pipe closed",
                ));
            }
            offset += n;
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        stream.read_exact(buf)
    }
}

fn read_frame(stream: &mut IpcStream) -> std::io::Result<(u32, Vec<u8>)> {
    let mut header = [0u8; 8];
    read_exact_with_timeout(stream, &mut header)?;
    let opcode = u32::from_le_bytes(header[0..4].try_into().unwrap());
    const MAX_IPC_FRAME_BYTES: usize = 4 * 1024 * 1024;
    let length = u32::from_le_bytes(header[4..8].try_into().unwrap()) as usize;
    if length > MAX_IPC_FRAME_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("Discord IPC frame too large: {length} bytes"),
        ));
    }

    let mut body = vec![0u8; length];
    if length > 0 {
        read_exact_with_timeout(stream, &mut body)?;
    }
    Ok((opcode, body))
}

fn send_clear_activity(stream: &mut IpcStream) -> std::io::Result<()> {
    let payload = json!({
        "cmd": "SET_ACTIVITY",
        "args": {
            "pid": std::process::id(),
            "activity": serde_json::Value::Null
        },
        "nonce": Uuid::new_v4().to_string()
    })
    .to_string();

    write_frame(stream, 1, payload.as_bytes())?;
    let _ = read_frame(stream);
    Ok(())
}

fn sanitize_discord_text(text: &str, max_chars: usize) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut result: String = trimmed.chars().take(max_chars).collect();
    if result.chars().count() == 1 {
        result.push(' ');
    }
    Some(result)
}

fn to_discord_image_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > MAX_IMAGE_URL_LENGTH
        || trimmed.chars().any(|c| c.is_control())
    {
        return None;
    }
    let parsed = url::Url::parse(trimmed).ok()?;
    let host_ok = parsed
        .host_str()
        .is_some_and(|h| !h.is_empty() && h.contains('.'));
    if parsed.scheme() == "https"
        && host_ok
        && parsed.username().is_empty()
        && parsed.password().is_none()
    {
        Some(parsed.to_string())
    } else {
        None
    }
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    if max_chars <= 1 {
        return trimmed.chars().take(max_chars).collect();
    }
    let mut out: String = trimmed.chars().take(max_chars - 1).collect();
    while out.ends_with(' ') {
        out.pop();
    }
    out.push('…');
    out
}

fn format_room_heading(room: &RoomRpcInfo, is_ru: bool) -> String {
    if room.is_private {
        if is_ru {
            "В закрытой комнате".to_string()
        } else {
            "In a private room".to_string()
        }
    } else {
        let clean_title = truncate_chars(&room.title, 32);
        if clean_title.is_empty() {
            if is_ru {
                "В комнате".to_string()
            } else {
                "In a room".to_string()
            }
        } else if is_ru {
            format!("В комнате «{clean_title}»")
        } else {
            format!("In room \"{clean_title}\"")
        }
    }
}

fn format_room_label(room: &RoomRpcInfo, is_ru: bool) -> String {
    let heading = format_room_heading(room, is_ru);
    format!("{heading} ({}/{})", room.member_count, room.max_members)
}

fn append_room_to_state(base: &str, room_label: &str) -> String {
    let sep = " · ";
    let room_len = room_label.chars().count();
    let sep_len = sep.chars().count();
    let budget = 128usize.saturating_sub(room_len + sep_len);
    if budget < 4 {
        return truncate_chars(room_label, 128);
    }
    let trimmed_base = truncate_chars(base, budget);
    if trimmed_base.is_empty() {
        room_label.to_string()
    } else {
        format!("{trimmed_base}{sep}{room_label}")
    }
}

fn send_activity_json(stream: &mut IpcStream, activity: serde_json::Value) -> std::io::Result<()> {
    let payload = json!({
        "cmd": "SET_ACTIVITY",
        "args": {
            "pid": std::process::id(),
            "activity": activity
        },
        "nonce": Uuid::new_v4().to_string()
    })
    .to_string();

    write_frame(stream, 1, payload.as_bytes())?;
    let _ = read_frame(stream);
    Ok(())
}

fn build_room_idle_activity(
    room: &RoomRpcInfo,
    settings: &DiscordRpcSettings,
    language: &str,
) -> serde_json::Value {
    let is_ru = language != "en";
    let details_raw = format_room_heading(room, is_ru);
    let state_raw = if is_ru {
        format!("Ожидание трека ({}/{})", room.member_count, room.max_members)
    } else {
        format!("Waiting for a track ({}/{})", room.member_count, room.max_members)
    };

    let mut activity = json!({
        "type": 2, // Listening
        "name": "Vessel",
        "status_display_type": 0u8,
        "details": sanitize_discord_text(&details_raw, 128).unwrap_or_else(|| "Vessel".to_string()),
        "state": sanitize_discord_text(&state_raw, 128).unwrap_or_else(|| "Vessel".to_string()),
    });

    if settings.show_artwork {
        if let Some(img) = to_discord_image_url(&settings.custom_artwork_url) {
            activity["assets"] = json!({ "large_image": img });
        }
    }

    if settings.show_download_button {
        let label = if is_ru { "Скачать Vessel" } else { "Download Vessel" };
        activity["buttons"] = json!([
            {
                "label": label,
                "url": "https://vesselmusic.fun"
            }
        ]);
    }

    activity
}

fn build_playback_activity(
    track: &TrackRef,
    settings: &DiscordRpcSettings,
    language: &str,
    status: PlaybackStatus,
    position_ms: u64,
    duration_ms: u64,
    room: Option<&RoomRpcInfo>,
) -> serde_json::Value {
    let (platform_name, platform_icon) = match track.provider {
        ProviderKind::Spotify => (
            "Spotify",
            "https://cdn.rcd.gg/PreMiD/websites/S/Spotify/assets/logo.png",
        ),
        ProviderKind::YouTubeMusic => (
            "YouTube Music",
            "https://cdn.rcd.gg/PreMiD/websites/Y/YouTube%20Music/assets/logo.png",
        ),
        ProviderKind::SoundCloud => (
            "SoundCloud",
            "https://cdn.rcd.gg/PreMiD/websites/S/SoundCloud/assets/logo.png",
        ),
        ProviderKind::Deezer => (
            "Deezer",
            "https://cdn.rcd.gg/PreMiD/websites/D/Deezer/assets/logo.png",
        ),
        ProviderKind::YandexMusic => (
            "Yandex Music",
            "https://yastatic-net.ru/s3/music-frontend-static/music/v4.1780.1/apple-touch-icon.png",
        ),
        ProviderKind::VkMusic => (
            "VK Music",
            "https://cdn.rcd.gg/PreMiD/websites/V/VK/assets/logo.png",
        ),
        ProviderKind::Local => (
            "Локальный файл",
            "https://cdn.rcd.gg/PreMiD/websites/S/SoundCloud/assets/logo.png",
        ),
    };

    let is_ru = language != "en";
    let is_paused = status == PlaybackStatus::Paused;
    let paused_suffix = if is_paused {
        if is_ru { " (Пауза)" } else { " (Paused)" }
    } else {
        ""
    };

    let title = track.title.trim();
    let title = if title.is_empty() { "Unknown Track" } else { title };
    let artists_raw = track.display_artist();
    let artists = if artists_raw.trim().is_empty() {
        "Unknown Artist"
    } else {
        artists_raw.trim()
    };

    let (activity_name, status_display_type, details_raw, mut state_raw) = match settings.status_format {
        DiscordStatusFormat::Title => (
            title.to_string(),
            2u8, // DETAILS -> "Слушает <Название трека>"
            format!("{title}{paused_suffix}"),
            artists.to_string(),
        ),
        DiscordStatusFormat::ArtistTitle => {
            let combined = format!("{artists} — {title}");
            (
                combined.clone(),
                1u8, // STATE -> "Слушает <Исполнитель — Трек>"
                title.to_string(),
                format!("{combined}{paused_suffix}"),
            )
        }
        DiscordStatusFormat::TitleArtist => {
            let combined = format!("{title} — {artists}");
            (
                combined.clone(),
                2u8, // DETAILS -> "Слушает <Трек — Исполнитель>"
                format!("{combined}{paused_suffix}"),
                artists.to_string(),
            )
        }
        DiscordStatusFormat::Artist => (
            artists.to_string(),
            1u8, // STATE -> "Слушает <Исполнитель>"
            title.to_string(),
            format!("{artists}{paused_suffix}"),
        ),
        DiscordStatusFormat::App => (
            "Vessel".to_string(),
            0u8, // NAME -> "Слушает Vessel"
            title.to_string(),
            format!("{artists}{paused_suffix}"),
        ),
    };

    if let Some(room_info) = room {
        let room_label = format_room_label(room_info, is_ru);
        state_raw = if settings.status_format == DiscordStatusFormat::TitleArtist {
            room_label
        } else {
            append_room_to_state(&state_raw, &room_label)
        };
    }

    let mut activity = json!({
        "type": 2, // Listening
        "name": sanitize_discord_text(&activity_name, 128).unwrap_or_else(|| "Vessel".to_string()),
        "status_display_type": status_display_type,
        "details": sanitize_discord_text(&details_raw, 128).unwrap_or_else(|| "Vessel".to_string()),
        "state": sanitize_discord_text(&state_raw, 128).unwrap_or_else(|| "Vessel".to_string()),
    });

    let mut assets = serde_json::Map::new();
    if settings.show_artwork {
        let large_image = to_discord_image_url(&settings.custom_artwork_url).or_else(|| {
            track
                .artwork_url
                .as_ref()
                .and_then(|u| to_discord_image_url(u.as_str()))
        });
        if let Some(img) = large_image {
            assets.insert("large_image".to_string(), json!(img));
        }
    }

    if settings.show_small_icon {
        assets.insert("small_image".to_string(), json!(platform_icon));
        assets.insert(
            "small_text".to_string(),
            json!(format!("{platform_name}{paused_suffix}")),
        );
    }

    if !assets.is_empty() {
        activity["assets"] = serde_json::Value::Object(assets);
    }

    if settings.show_time && status == PlaybackStatus::Playing && duration_ms > 0 {
        let now_sec = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let pos_sec = position_ms / 1000;
        let dur_sec = duration_ms / 1000;
        let start_sec = now_sec.saturating_sub(pos_sec);
        let end_sec = start_sec + dur_sec;

        activity["timestamps"] = json!({
            "start": start_sec,
            "end": end_sec
        });
    }

    let mut buttons: Vec<serde_json::Value> = Vec::new();
    // Кнопка «Открыть в Vessel» (для комнаты -> /r/CODE, для онлайн-трека -> /t/provider/id).
    if let Some(ref r) = room
        && !r.is_private
        && !r.id.trim().is_empty()
    {
        let label = if is_ru { "Зайти в комнату" } else { "Join Room" };
        buttons.push(json!({
            "label": label,
            "url": format!("https://vesselmusic.fun/r/{}", r.id.trim())
        }));
    } else if track.provider != ProviderKind::Local && !track.id.trim().is_empty() {
        let prov_seg = track.provider.api_segment();
        let clean_id = track.id.trim();
        if clean_id.len() <= 128
            && clean_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b':'))
        {
            let label = if is_ru { "Открыть в Vessel" } else { "Listen in Vessel" };
            buttons.push(json!({
                "label": label,
                "url": format!("https://vesselmusic.fun/t/{prov_seg}/{clean_id}")
            }));
        }
    }
    if settings.show_download_button && buttons.len() < 2 {
        let label = if is_ru { "Скачать Vessel" } else { "Download Vessel" };
        buttons.push(json!({
            "label": label,
            "url": "https://vesselmusic.fun"
        }));
    }
    if !buttons.is_empty() {
        activity["buttons"] = serde_json::Value::Array(buttons);
    }

    activity
}

pub struct RpcMessage {
    pub client_id: Option<String>,
    pub enabled: bool,
    pub settings: DiscordRpcSettings,
    pub language: String,
    pub status: PlaybackStatus,
    pub now_playing: Option<TrackRef>,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub room: Option<RoomRpcInfo>,
}

#[derive(Clone)]
pub struct DiscordRpcHandle {
    tx: std::sync::mpsc::SyncSender<RpcMessage>,
}

impl Default for DiscordRpcHandle {
    fn default() -> Self {
        Self::spawn()
    }
}

impl DiscordRpcHandle {
    pub fn spawn() -> Self {
        let (tx, rx) = std::sync::mpsc::sync_channel::<RpcMessage>(1);
        std::thread::Builder::new()
            .name("discord-rpc-worker".to_string())
            .spawn(move || {
                let mut rpc = DiscordRpc::default();
                while let Ok(msg) = rx.recv() {
                    let mut latest = msg;
                    while let Ok(newer) = rx.try_recv() {
                        latest = newer;
                    }
                    rpc.set_client_id(latest.client_id.as_deref());
                    rpc.update(
                        latest.enabled,
                        &latest.settings,
                        &latest.language,
                        latest.status,
                        latest.now_playing.as_ref(),
                        latest.position_ms,
                        latest.duration_ms,
                        latest.room.as_ref(),
                    );
                }
                rpc.disconnect();
            })
            .expect("spawn discord-rpc-worker thread");

        Self { tx }
    }

    pub fn send_update(&self, msg: RpcMessage) {
        let _ = self.tx.try_send(msg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_track(title: &str, artist: &str) -> TrackRef {
        serde_json::from_value(json!({
            "provider": "spotify",
            "id": "track-1",
            "title": title,
            "artists": [artist],
            "duration_ms": 180_000,
            "artwork_url": null,
            "web_url": "https://open.spotify.com/track/1"
        }))
        .expect("valid TrackRef json")
    }

    #[test]
    fn playback_activity_includes_public_room_and_track() {
        let track = sample_track("Бременские Музыканты", "ima");
        let room = RoomRpcInfo {
            id: "room-1".to_string(),
            title: "asf".to_string(),
            is_private: false,
            member_count: 2,
            max_members: 5,
        };
        let settings = DiscordRpcSettings::default();
        let activity = build_playback_activity(
            &track,
            &settings,
            "ru",
            PlaybackStatus::Playing,
            10_000,
            180_000,
            Some(&room),
        );
        assert_eq!(activity["details"], "Бременские Музыканты");
        assert_eq!(activity["state"], "ima · В комнате «asf» (2/5)");
    }

    #[test]
    fn playback_activity_hides_private_room_title() {
        let track = sample_track("Track", "Artist");
        let room = RoomRpcInfo {
            id: "room-2".to_string(),
            title: "SecretParty".to_string(),
            is_private: true,
            member_count: 3,
            max_members: 4,
        };
        let settings = DiscordRpcSettings::default();
        let activity = build_playback_activity(
            &track,
            &settings,
            "ru",
            PlaybackStatus::Playing,
            0,
            180_000,
            Some(&room),
        );
        let state = activity["state"].as_str().unwrap();
        assert!(!state.contains("SecretParty"));
        assert_eq!(state, "Artist · В закрытой комнате (3/4)");
    }

    #[test]
    fn title_artist_format_uses_room_label_directly_in_state() {
        let track = sample_track("Track", "Artist");
        let room = RoomRpcInfo {
            id: "room-3".to_string(),
            title: "Chill".to_string(),
            is_private: false,
            member_count: 2,
            max_members: 2,
        };
        let settings = DiscordRpcSettings {
            status_format: DiscordStatusFormat::TitleArtist,
            ..DiscordRpcSettings::default()
        };
        let activity = build_playback_activity(
            &track,
            &settings,
            "en",
            PlaybackStatus::Playing,
            0,
            180_000,
            Some(&room),
        );
        assert_eq!(activity["details"], "Track — Artist");
        assert_eq!(activity["state"], "In room \"Chill\" (2/2)");
    }

    #[test]
    fn long_artist_keeps_room_member_count_intact() {
        let long_artist = "A".repeat(120);
        let room_label = "В комнате «Вечерний чилл» (4/5)";
        let combined = append_room_to_state(&long_artist, room_label);
        assert!(combined.chars().count() <= 128);
        assert!(combined.ends_with(room_label));
    }

    #[test]
    fn room_idle_activity_shows_waiting_state() {
        let room = RoomRpcInfo {
            id: "room-4".to_string(),
            title: "Lounge".to_string(),
            is_private: false,
            member_count: 1,
            max_members: 5,
        };
        let settings = DiscordRpcSettings::default();
        let activity = build_room_idle_activity(&room, &settings, "ru");
        assert_eq!(activity["details"], "В комнате «Lounge»");
        assert_eq!(activity["state"], "Ожидание трека (1/5)");
    }
}
