use std::{
    collections::HashSet,
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use futures_util::{SinkExt, StreamExt};
use tauri::{AppHandle, Emitter};
use tokio::sync::mpsc;
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream,
    tungstenite::{Message, client::IntoClientRequest, http::HeaderValue},
};

async fn dial_vessel_ws(
    base_url: &str,
    ws_path: &str,
    auth_token: &str,
    session_token: &str,
    _secrets: &SecretStore,
) -> Result<
    (
        WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>,
        tokio_tungstenite::tungstenite::handshake::client::Response,
    ),
    String,
> {
    let normalized = vessel_core::config::normalize_server_url(base_url);
    let parsed_base = url::Url::parse(normalized).map_err(|e| format!("invalid ws base: {e}"))?;
    let is_loopback = matches!(
        parsed_base.host_str(),
        Some("127.0.0.1" | "localhost" | "[::1]" | "::1")
    );
    let allow_debug_ws = cfg!(debug_assertions) && parsed_base.scheme() == "http" && is_loopback;
    if parsed_base.scheme() != "https" && !allow_debug_ws {
        return Err("для WebSocket сообщества требуется HTTPS/WSS".to_string());
    }
    let ws_base = normalized
        .replacen("https://", "wss://", 1)
        .replacen("http://", "ws://", 1);
    let ws_url = format!("{ws_base}{ws_path}");
    let mut req = ws_url
        .into_client_request()
        .map_err(|e| format!("invalid ws url: {e}"))?;
    if let Ok(v) = HeaderValue::from_str(&format!("Bearer {auth_token}")) {
        req.headers_mut().insert("Authorization", v);
    }
    if let Ok(v) = HeaderValue::from_str(session_token) {
        req.headers_mut().insert(USER_SESSION_HEADER, v);
    }
    let connect_timeout = if vessel_core::config::has_official_server_fallback() {
        Duration::from_secs(5)
    } else {
        Duration::from_secs(10)
    };
    // Строгая проверка TLS-сертификатов через встроенные корневые CA (webpki-roots).
    match tokio::time::timeout(
        connect_timeout,
        tokio_tungstenite::connect_async_tls_with_config(req, None, false, None),
    )
    .await
    {
        Ok(Ok(connected)) => Ok(connected),
        Ok(Err(e)) => Err(format!("{e}")),
        Err(_) => Err(format!("ws connect timeout after {}s", connect_timeout.as_secs())),
    }
}

async fn connect_vessel_ws(
    ws_path: &str,
    client: &ServerClient,
    session_token: &str,
    secrets: &SecretStore,
) -> Result<
    (
        WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>,
        tokio_tungstenite::tungstenite::handshake::client::Response,
    ),
    String,
> {
    let primary_base = client.base_url().to_string();
    let (resolved_bearer, resolved_session) = client
        .resolve_active_bearer(Some(session_token))
        .await
        .unwrap_or_else(|_| {
            (
                client.auth_token().to_string(),
                Some(session_token.to_string()),
            )
        });
    let active_session = resolved_session.as_deref().unwrap_or(session_token);
    match dial_vessel_ws(
        &primary_base,
        ws_path,
        &resolved_bearer,
        active_session,
        secrets,
    )
    .await
    {
        Ok(ok) => {
            if client.is_official() {
                vessel_core::config::mark_official_server_healthy(&primary_base);
            }
            Ok(ok)
        }
        Err(first_err) => {
            if client.is_official() {
                if let Some(fallback_base) =
                    vessel_core::config::failover_official_server_url(&primary_base).await
                {
                    if !fallback_base.eq_ignore_ascii_case(&primary_base) {
                        vessel_core::dlog!(
                            "[community-ws] failover retry: {} -> {} ({})",
                            primary_base,
                            fallback_base,
                            first_err
                        );
                        let res = dial_vessel_ws(
                            fallback_base,
                            ws_path,
                            &resolved_bearer,
                            active_session,
                            secrets,
                        )
                        .await;
                        if res.is_ok() {
                            vessel_core::config::mark_official_server_healthy(fallback_base);
                        }
                        return res;
                    }
                }
            }
            Err(first_err)
        }
    }
}
use vessel_core::{
    app::PlaybackStatus,
    model::TrackRef,
    protocol::{
        CommunityOverviewResponse, CommunityUser, CommunityUserProfileResponse, RoomDetail,
        RoomHostSyncRequest, RoomPlaybackState, RoomSummary, RoomWsClientMsg, RoomWsServerMsg,
        USER_SESSION_HEADER,
    },
    provider::remote::ServerClient,
    secrets::SecretStore,
    user::AccountState,
};

use crate::{GuiCore, commands};

fn sanitize_community_user(user: &mut CommunityUser) {
    if user
        .current_track
        .as_ref()
        .is_some_and(commands::common::is_local_or_file_track)
    {
        user.current_track = None;
    }
}

fn sanitize_room_summary(summary: &mut RoomSummary) {
    sanitize_community_user(&mut summary.owner);
    for m in &mut summary.members_preview {
        sanitize_community_user(m);
    }
    if summary
        .current_track
        .as_ref()
        .is_some_and(commands::common::is_local_or_file_track)
    {
        summary.current_track = None;
    }
}

fn sanitize_room_playback(pb: &mut RoomPlaybackState) {
    if pb
        .track
        .as_ref()
        .is_some_and(commands::common::is_local_or_file_track)
    {
        pb.track = None;
    }
    pb.queue
        .retain(|t| !commands::common::is_local_or_file_track(t));
}

pub fn sanitize_room_detail(room: &mut RoomDetail) {
    sanitize_room_summary(&mut room.summary);
    for m in &mut room.members {
        sanitize_community_user(&mut m.user);
    }
    sanitize_room_playback(&mut room.playback);
    room.suggestions
        .retain(|s| !commands::common::is_local_or_file_track(&s.track));
    for s in &mut room.suggestions {
        s.tracks
            .retain(|tr| !commands::common::is_local_or_file_track(tr));
    }
    for msg in &mut room.messages {
        if let Some(ref mut u) = msg.user {
            sanitize_community_user(u);
        }
        if msg
            .suggestion
            .as_ref()
            .is_some_and(|s| commands::common::is_local_or_file_track(&s.track))
        {
            msg.suggestion = None;
        }
    }
}

pub fn sanitize_community_overview(overview: &mut CommunityOverviewResponse) {
    if let Some(ref mut me) = overview.me {
        sanitize_community_user(me);
    }
    for f in &mut overview.friends {
        sanitize_community_user(&mut f.user);
    }
    for r in &mut overview.incoming_requests {
        sanitize_community_user(&mut r.user);
    }
    for r in &mut overview.outgoing_requests {
        sanitize_community_user(&mut r.user);
    }
    if let Some(ref mut room) = overview.my_room {
        sanitize_room_detail(room);
    }
    for room in &mut overview.public_rooms {
        sanitize_room_summary(room);
    }
    for e in &mut overview.listeners.all_time {
        sanitize_community_user(&mut e.user);
    }
    for e in &mut overview.listeners.monthly {
        sanitize_community_user(&mut e.user);
    }
    if let Some(ref mut e) = overview.listeners.my_all_time {
        sanitize_community_user(&mut e.user);
    }
    if let Some(ref mut e) = overview.listeners.my_monthly {
        sanitize_community_user(&mut e.user);
    }
}

pub fn sanitize_community_user_profile(profile: &mut CommunityUserProfileResponse) {
    sanitize_community_user(&mut profile.user);
    profile
        .stats
        .top_tracks
        .retain(|item| !commands::common::is_local_or_file_track(&item.track));
    profile
        .stats
        .recent_tracks
        .retain(|item| !commands::common::is_local_or_file_track(&item.track));
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

pub fn is_room_controller_role(room: &RoomDetail, uid: &str) -> bool {
    room.summary.owner.id == uid
        || room
            .members
            .iter()
            .any(|m| m.user.id == uid && (m.role == "host" || m.role == "co_host"))
}

fn active_controller_uid<'a>(room: &'a RoomDetail) -> &'a str {
    room.playback
        .controller_user_id
        .as_deref()
        .unwrap_or(room.summary.owner.id.as_str())
}

#[derive(Default)]
struct CommunityRuntime {
    room: Option<RoomDetail>,
    my_user_id: Option<String>,
    generation: u64,
    ws_tx: Option<mpsc::UnboundedSender<RoomWsClientMsg>>,
    clock_offset_ms: i64,
    best_rtt_ms: Option<i64>,

    // Состояние синхронизации гостя / пассивного соведущего
    guest_target_track_key: Option<String>,
    guest_needs_initial_seek: bool,
    guest_last_seek_at: Option<Instant>,
    guest_last_seq: u64,

    // Состояние синхронизации ведущего / соведущего
    host_last_track_key: Option<String>,
    host_last_is_playing: bool,
    host_last_pos_ms: u64,
    host_last_check_ms: i64,
    host_last_heartbeat_at: Option<Instant>,
    host_last_queue_sig: Option<u64>,
    suppress_host_sync_until: Option<Instant>,

    // Защита от двойного добавления при локальном approve
    locally_approved_tracks: HashSet<String>,
}

pub struct CommunityManager {
    inner: Mutex<CommunityRuntime>,
}

impl CommunityManager {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(CommunityRuntime::default()),
        }
    }

    pub fn current_room(&self) -> Option<RoomDetail> {
        let inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        inner.room.clone()
    }

    pub fn current_room_rpc(&self) -> Option<crate::discord_rpc::RoomRpcInfo> {
        let inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        let room = inner.room.as_ref()?;
        let member_count = room
            .summary
            .member_count
            .max(room.members.len() as u32)
            .max(1);
        let max_members = room.summary.max_members.max(member_count);
        Some(crate::discord_rpc::RoomRpcInfo {
            id: room.summary.id.clone(),
            title: room.summary.title.clone(),
            is_private: room.summary.is_private,
            member_count,
            max_members,
        })
    }

    pub fn current_room_fallback_playback(
        &self,
    ) -> Option<(TrackRef, PlaybackStatus, u64, u64)> {
        let inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        let room = inner.room.as_ref()?;
        let can_control = inner
            .my_user_id
            .as_deref()
            .is_some_and(|uid| is_room_controller_role(room, uid));
        if can_control {
            return None;
        }
        let track = room
            .playback
            .track
            .clone()
            .filter(|t| !commands::common::is_local_or_file_track(t))?;
        let duration_ms = track.duration_ms.unwrap_or(0);
        let mut pos_ms = room.playback.anchor_pos_ms;
        if room.playback.is_playing && room.playback.anchor_server_ts_ms > 0 {
            let server_now = now_ms() + inner.clock_offset_ms;
            let elapsed = (server_now - room.playback.anchor_server_ts_ms).max(0) as u64;
            pos_ms = pos_ms.saturating_add(elapsed);
        }
        if duration_ms > 0 {
            pos_ms = pos_ms.min(duration_ms);
        }
        let status = if room.playback.is_playing {
            PlaybackStatus::Playing
        } else {
            PlaybackStatus::Paused
        };
        Some((track, status, pos_ms, duration_ms))
    }

    pub fn is_guest_in_room(&self) -> bool {
        let inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        match (&inner.room, &inner.my_user_id) {
            (Some(room), Some(uid)) => !is_room_controller_role(room, uid),
            _ => false,
        }
    }

    pub fn clock_offset_ms(&self) -> i64 {
        let inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        inner.clock_offset_ms
    }

    pub fn mark_locally_approved(&self, track_key: &str) {
        let mut inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        inner.locally_approved_tracks.insert(track_key.to_string());
    }

    pub fn update_room_snapshot(&self, mut room: RoomDetail, app: &AppHandle) {
        sanitize_room_detail(&mut room);
        let mut inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        if inner
            .room
            .as_ref()
            .is_some_and(|r| r.summary.id == room.summary.id)
        {
            inner.room = Some(room.clone());
            let _ = app.emit("vessel:room-updated", Some(room));
        }
    }

    pub fn clear_room(&self, app: Option<&AppHandle>) {
        let mut inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        inner.generation = inner.generation.saturating_add(1);
        inner.ws_tx = None;
        inner.room = None;
        inner.guest_target_track_key = None;
        inner.guest_needs_initial_seek = false;
        inner.guest_last_seek_at = None;
        inner.guest_last_seq = 0;
        inner.host_last_track_key = None;
        inner.host_last_heartbeat_at = None;
        inner.host_last_queue_sig = None;
        inner.suppress_host_sync_until = None;
        inner.locally_approved_tracks.clear();
        if let Some(app_handle) = app {
            let _ = app_handle.emit("vessel:room-updated", Option::<RoomDetail>::None);
        }
    }

    pub fn set_active_room(
        self: &Arc<Self>,
        mut room: RoomDetail,
        my_user_id: String,
        server_ts_ms: i64,
        app: &AppHandle,
        core: &Arc<Mutex<GuiCore>>,
    ) {
        sanitize_room_detail(&mut room);
        let room_id = room.summary.id.clone();
        let can_control = is_room_controller_role(&room, &my_user_id);
        let is_active_controller = active_controller_uid(&room) == my_user_id;
        let gen = {
            let mut inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
            let already_same = inner
                .room
                .as_ref()
                .is_some_and(|r| r.summary.id == room_id && inner.ws_tx.is_some());

            inner.room = Some(room.clone());
            inner.my_user_id = Some(my_user_id);
            if server_ts_ms > 0 && inner.best_rtt_ms.is_none() {
                inner.clock_offset_ms = server_ts_ms - now_ms();
            }

            if !is_active_controller {
                inner.guest_last_seq = room.playback.seq;
                if !already_same {
                    inner.guest_target_track_key = None;
                    inner.guest_needs_initial_seek = false;
                    inner.guest_last_seek_at = None;
                }
            }
            if can_control && !already_same {
                inner.host_last_track_key = room.playback.track.as_ref().map(|t| t.provider_key());
                inner.host_last_is_playing = room.playback.is_playing;
                inner.host_last_pos_ms = room.playback.anchor_pos_ms;
                inner.host_last_check_ms = now_ms();
                inner.host_last_heartbeat_at = Some(Instant::now());
                inner.host_last_queue_sig = None;
                inner.suppress_host_sync_until = if is_active_controller {
                    None
                } else {
                    Some(Instant::now() + Duration::from_millis(1400))
                };
            }

            if already_same {
                let _ = app.emit("vessel:room-updated", Some(room));
                return;
            }

            inner.generation = inner.generation.saturating_add(1);
            inner.ws_tx = None;
            inner.generation
        };

        let _ = app.emit("vessel:room-updated", Some(room));

        let mgr = Arc::clone(self);
        let app_c = app.clone();
        let core_c = Arc::clone(core);
        tokio::spawn(async move {
            run_room_ws_loop(mgr, gen, room_id, app_c, core_c).await;
        });
    }

    pub fn send_ws(&self, msg: RoomWsClientMsg) -> bool {
        let inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(ref tx) = inner.ws_tx {
            tx.send(msg).is_ok()
        } else {
            false
        }
    }
}

async fn run_room_ws_loop(
    mgr: Arc<CommunityManager>,
    gen: u64,
    room_id: String,
    app: AppHandle,
    core: Arc<Mutex<GuiCore>>,
) {
    let mut backoff_secs = 1u64;

    loop {
        {
            let inner = mgr.inner.lock().unwrap_or_else(|p| p.into_inner());
            if inner.generation != gen || inner.room.as_ref().map(|r| r.summary.id.as_str()) != Some(&room_id) {
                return;
            }
        }

        let secrets_file = {
            let core_g = core.lock().unwrap_or_else(|p| p.into_inner());
            core_g.paths.secrets_file.clone()
        };
        let secrets = SecretStore::new(secrets_file);
        let client = match commands::official_client_with_secrets(secrets.clone()).await {
            Ok(c) => c,
            Err(_) => {
                tokio::time::sleep(Duration::from_secs(backoff_secs)).await;
                backoff_secs = (backoff_secs * 2).min(8);
                continue;
            }
        };

        let Some(session_token) = client.session_token() else {
            return;
        };

        let encoded_room_id: String =
            url::form_urlencoded::byte_serialize(room_id.as_bytes()).collect();
        let connected = connect_vessel_ws(
            &format!("/api/v1/community/rooms/{encoded_room_id}/ws"),
            &client,
            &session_token,
            &secrets,
        )
        .await;
        let (ws_stream, _) = match connected {
            Ok(ok) => ok,
            Err(err) => {
                vessel_core::dlog!("[community-ws] connect failed: {err}");
                tokio::time::sleep(Duration::from_secs(backoff_secs)).await;
                backoff_secs = (backoff_secs * 2).min(8);
                continue;
            }
        };

        backoff_secs = 1;
        let (mut ws_sink, mut ws_source) = ws_stream.split();
        let (out_tx, mut out_rx) = mpsc::unbounded_channel::<RoomWsClientMsg>();

        {
            let mut inner = mgr.inner.lock().unwrap_or_else(|p| p.into_inner());
            if inner.generation != gen {
                return;
            }
            inner.ws_tx = Some(out_tx.clone());
        }

        // Стартовые замеры RTT / clock offset
        let _ = out_tx.send(RoomWsClientMsg::Ping {
            client_ts_ms: now_ms(),
        });

        let out_tx_ping = out_tx.clone();
        let ping_task = tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(10));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                interval.tick().await;
                if out_tx_ping
                    .send(RoomWsClientMsg::Ping {
                        client_ts_ms: now_ms(),
                    })
                    .is_err()
                {
                    break;
                }
            }
        });

        let writer_task = tokio::spawn(async move {
            while let Some(msg) = out_rx.recv().await {
                if let Ok(txt) = serde_json::to_string(&msg) {
                    if ws_sink.send(Message::Text(txt.into())).await.is_err() {
                        break;
                    }
                }
            }
        });

        let mut closed_by_server = false;
        while let Some(frame_res) = ws_source.next().await {
            let Ok(frame) = frame_res else {
                break;
            };
            match frame {
                Message::Text(txt) => {
                    let Ok(ev) = serde_json::from_str::<RoomWsServerMsg>(&txt) else {
                        continue;
                    };
                    if handle_ws_server_event(&mgr, gen, &room_id, ev, &app, &core) {
                        closed_by_server = true;
                        break;
                    }
                }
                Message::Close(_) => break,
                _ => {}
            }
        }

        ping_task.abort();
        writer_task.abort();

        {
            let mut inner = mgr.inner.lock().unwrap_or_else(|p| p.into_inner());
            if inner.generation == gen {
                inner.ws_tx = None;
            }
        }

        if closed_by_server {
            return;
        }
        tokio::time::sleep(Duration::from_secs(backoff_secs)).await;
        backoff_secs = (backoff_secs * 2).min(8);
    }
}

/// Возвращает `true`, если комната закрыта сервером.
fn handle_ws_server_event(
    mgr: &Arc<CommunityManager>,
    gen: u64,
    room_id: &str,
    ev: RoomWsServerMsg,
    app: &AppHandle,
    core: &Arc<Mutex<GuiCore>>,
) -> bool {
    let mut should_sync_remote: Option<(RoomPlaybackState, bool, bool)> = None;
    let mut play_for_host: Option<(Vec<TrackRef>, bool)> = None;
    let mut closed_payload: Option<(String, String)> = None;
    let mut kicked_payload: Option<(String, String)> = None;

    {
        let mut inner = mgr.inner.lock().unwrap_or_else(|p| p.into_inner());
        if inner.generation != gen {
            return true;
        }
        let my_uid_owned = inner.my_user_id.clone();
        let is_host = inner
            .room
            .as_ref()
            .zip(my_uid_owned.as_deref())
            .is_some_and(|(r, uid)| r.summary.owner.id == uid);
        let was_controller_role = inner
            .room
            .as_ref()
            .zip(my_uid_owned.as_deref())
            .is_some_and(|(r, uid)| is_room_controller_role(r, uid));

        match ev {
            RoomWsServerMsg::Pong {
                client_ts_ms,
                server_ts_ms,
            } => {
                let rtt = (now_ms() - client_ts_ms).max(0);
                let est_offset = server_ts_ms - (client_ts_ms + rtt / 2);
                match inner.best_rtt_ms {
                    None => {
                        inner.best_rtt_ms = Some(rtt);
                        inner.clock_offset_ms = est_offset;
                    }
                    Some(best) if rtt <= best + 25 => {
                        inner.best_rtt_ms = Some(rtt.min(best));
                        inner.clock_offset_ms = est_offset;
                    }
                    _ => {
                        // Плавная коррекция на случай дрейфа часов
                        inner.clock_offset_ms = (inner.clock_offset_ms * 3 + est_offset) / 4;
                    }
                }
            }
            RoomWsServerMsg::RoomSnapshot { mut room, server_ts_ms } => {
                sanitize_room_detail(&mut room);
                if inner.best_rtt_ms.is_none() && server_ts_ms > 0 {
                    inner.clock_offset_ms = server_ts_ms - now_ms();
                }
                let new_can_control = my_uid_owned
                    .as_deref()
                    .is_some_and(|uid| is_room_controller_role(&room, uid));
                let new_is_active_ctrl = my_uid_owned
                    .as_deref()
                    .is_some_and(|uid| active_controller_uid(&room) == uid);
                let pb = room.playback.clone();
                inner.room = Some(room.clone());
                let _ = app.emit("vessel:room-updated", Some(room));
                if !new_is_active_ctrl {
                    if new_can_control {
                        inner.suppress_host_sync_until =
                            Some(Instant::now() + Duration::from_millis(1600));
                    }
                    should_sync_remote = Some((pb, false, new_can_control));
                }
            }
            RoomWsServerMsg::PlaybackUpdated {
                mut playback,
                server_ts_ms,
                reason,
            } => {
                sanitize_room_playback(&mut playback);
                if inner.best_rtt_ms.is_none() && server_ts_ms > 0 {
                    inner.clock_offset_ms = server_ts_ms - now_ms();
                }
                let mut cur_can_control = was_controller_role;
                let mut is_my_update = is_host;
                if let Some(ref mut room) = inner.room {
                    room.playback = playback.clone();
                    room.summary.current_track = playback.track.clone();
                    cur_can_control = my_uid_owned
                        .as_deref()
                        .is_some_and(|uid| is_room_controller_role(room, uid));
                    is_my_update = my_uid_owned
                        .as_deref()
                        .is_some_and(|uid| active_controller_uid(room) == uid);
                    let snapshot = room.clone();
                    let _ = app.emit("vessel:room-updated", Some(snapshot));
                }
                if !is_my_update {
                    if cur_can_control {
                        inner.suppress_host_sync_until =
                            Some(Instant::now() + Duration::from_millis(1600));
                    }
                    should_sync_remote = Some((playback, reason == "seek", cur_can_control));
                }
            }
            RoomWsServerMsg::MembersUpdated {
                mut members,
                member_count,
            } => {
                for m in &mut members {
                    sanitize_community_user(&mut m.user);
                }
                let mut became_controller_pb: Option<RoomPlaybackState> = None;
                if let Some(ref mut room) = inner.room {
                    room.members = members.clone();
                    room.summary.member_count = member_count;
                    room.summary.members_preview =
                        members.into_iter().take(3).map(|m| m.user).collect();
                    let now_can_control = my_uid_owned
                        .as_deref()
                        .is_some_and(|uid| is_room_controller_role(room, uid));
                    if !was_controller_role && now_can_control {
                        became_controller_pb = Some(room.playback.clone());
                    }
                    let snapshot = room.clone();
                    let _ = app.emit("vessel:room-updated", Some(snapshot));
                }
                if let Some(pb) = became_controller_pb {
                    // Только что назначили соведущим: синхронизируем локальную очередь с комнатой и гасим эхо.
                    inner.host_last_track_key = pb.track.as_ref().map(|t| t.provider_key());
                    inner.host_last_is_playing = pb.is_playing;
                    inner.host_last_pos_ms = pb.anchor_pos_ms;
                    inner.host_last_check_ms = now_ms();
                    inner.host_last_queue_sig = Some(compute_queue_sig(&pb.queue, pb.queue_index));
                    inner.suppress_host_sync_until =
                        Some(Instant::now() + Duration::from_millis(1400));
                    should_sync_remote = Some((pb, false, true));
                }
            }
            RoomWsServerMsg::ChatMessage { mut message } => {
                if let Some(ref mut u) = message.user {
                    sanitize_community_user(u);
                }
                if message
                    .suggestion
                    .as_ref()
                    .is_some_and(|s| commands::common::is_local_or_file_track(&s.track))
                {
                    message.suggestion = None;
                }
                if let Some(ref mut room) = inner.room {
                    if !room.messages.iter().any(|m| m.id == message.id) {
                        room.messages.push(message.clone());
                        if room.messages.len() > 150 {
                            let drop_n = room.messages.len() - 150;
                            room.messages.drain(..drop_n);
                        }
                    }
                    let snapshot = room.clone();
                    let _ = app.emit("vessel:room-updated", Some(snapshot));
                }
                let _ = app.emit("vessel:room-chat", message);
            }
            RoomWsServerMsg::SuggestionsUpdated { mut suggestions } => {
                suggestions.retain(|s| !commands::common::is_local_or_file_track(&s.track));
                if let Some(ref mut room) = inner.room {
                    room.suggestions = suggestions.clone();
                    for msg in room.messages.iter_mut() {
                        if let Some(ref mut s) = msg.suggestion {
                            if let Some(fresh) = suggestions.iter().find(|it| it.id == s.id) {
                                s.status = fresh.status.clone();
                            }
                        }
                    }
                    let snapshot = room.clone();
                    let _ = app.emit("vessel:room-updated", Some(snapshot));
                }
            }
            RoomWsServerMsg::PlayApprovedTrack {
                track,
                tracks,
                play_immediately,
                approved_by_user_id,
            } => {
                let should_apply = match approved_by_user_id.as_deref() {
                    Some(approver) => my_uid_owned.as_deref() == Some(approver),
                    None => is_host,
                };
                if should_apply {
                    let key = track.provider_key();
                    if !inner.locally_approved_tracks.remove(&key) {
                        let approved: Vec<TrackRef> = if !tracks.is_empty() {
                            tracks
                                .into_iter()
                                .filter(|t| !commands::common::is_local_or_file_track(t))
                                .collect()
                        } else if !commands::common::is_local_or_file_track(&track) {
                            vec![track]
                        } else {
                            Vec::new()
                        };
                        if !approved.is_empty() {
                            play_for_host = Some((approved, play_immediately));
                        }
                    }
                }
            }
            RoomWsServerMsg::RoomClosed {
                room_id: closed_id,
                reason,
            } => {
                if closed_id == room_id {
                    inner.generation = inner.generation.saturating_add(1);
                    inner.ws_tx = None;
                    inner.room = None;
                    inner.guest_target_track_key = None;
                    inner.guest_needs_initial_seek = false;
                    closed_payload = Some((closed_id, reason));
                }
            }
            RoomWsServerMsg::Kicked {
                room_id: kicked_id,
                reason,
            } => {
                if kicked_id == room_id {
                    inner.generation = inner.generation.saturating_add(1);
                    inner.ws_tx = None;
                    inner.room = None;
                    inner.guest_target_track_key = None;
                    inner.guest_needs_initial_seek = false;
                    kicked_payload = Some((kicked_id, reason));
                }
            }
            RoomWsServerMsg::Error { detail } => {
                let _ = app.emit("vessel:room-error", detail);
            }
        }
    }

    if let Some((closed_id, reason)) = closed_payload {
        let _ = app.emit("vessel:room-updated", Option::<RoomDetail>::None);
        let _ = app.emit(
            "vessel:room-closed",
            serde_json::json!({ "room_id": closed_id, "reason": reason }),
        );
        return true;
    }

    if let Some((kicked_id, reason)) = kicked_payload {
        {
            let mut core_g = core.lock().unwrap_or_else(|p| p.into_inner());
            core_g.app.control_stop();
        }
        let _ = app.emit("vessel:room-updated", Option::<RoomDetail>::None);
        let _ = app.emit(
            "vessel:room-kicked",
            serde_json::json!({ "room_id": kicked_id, "reason": reason }),
        );
        return true;
    }

    if let Some((approved_tracks, play_immediately)) = play_for_host {
        let mut core_g = core.lock().unwrap_or_else(|p| p.into_inner());
        if play_immediately {
            core_g.app.gui_play_tracks(approved_tracks, 0);
        } else if core_g.app.queue_index.is_some() {
            for tr in approved_tracks.into_iter().rev() {
                core_g.app.gui_play_next(tr);
            }
        } else {
            for tr in approved_tracks {
                core_g.app.gui_add_to_queue(tr);
            }
        }
    }

    if let Some((playback, force_seek, sync_queue)) = should_sync_remote {
        apply_guest_playback_step(mgr, core, &playback, force_seek, sync_queue);
    }

    false
}

fn expected_room_pos_ms(playback: &RoomPlaybackState, clock_offset_ms: i64) -> u64 {
    if !playback.is_playing {
        return playback.anchor_pos_ms;
    }
    let server_now = now_ms() + clock_offset_ms;
    let elapsed = (server_now - playback.anchor_server_ts_ms).max(0) as u64;
    let raw = playback.anchor_pos_ms.saturating_add(elapsed);
    if let Some(dur) = playback.track.as_ref().and_then(|t| t.duration_ms) {
        if dur > 0 {
            return raw.min(dur);
        }
    }
    raw
}

fn sync_host_baseline_from_core(
    mgr: &Arc<CommunityManager>,
    core: &Arc<Mutex<GuiCore>>,
    suppress_ms: u64,
) {
    let (track_key, is_playing, pos_ms, queue_sig) = {
        let core_g = core.lock().unwrap_or_else(|p| p.into_inner());
        let tk = core_g
            .app
            .now_playing
            .as_ref()
            .filter(|t| !commands::common::is_local_or_file_track(t))
            .map(|t| t.provider_key());
        let playing = matches!(
            core_g.app.player.status,
            PlaybackStatus::Playing | PlaybackStatus::Buffering
        );
        let qsig = compute_queue_sig(&core_g.app.queue, core_g.app.queue_index);
        (tk, playing, core_g.app.player.position_ms, qsig)
    };
    let mut inner = mgr.inner.lock().unwrap_or_else(|p| p.into_inner());
    inner.host_last_track_key = track_key;
    inner.host_last_is_playing = is_playing;
    inner.host_last_pos_ms = pos_ms;
    inner.host_last_check_ms = now_ms();
    inner.host_last_queue_sig = Some(queue_sig);
    if suppress_ms > 0 {
        let until = Instant::now() + Duration::from_millis(suppress_ms);
        inner.suppress_host_sync_until = match inner.suppress_host_sync_until {
            Some(prev) if prev > until => Some(prev),
            _ => Some(until),
        };
    }
}

fn apply_guest_playback_step(
    mgr: &Arc<CommunityManager>,
    core: &Arc<Mutex<GuiCore>>,
    playback: &RoomPlaybackState,
    force_seek: bool,
    sync_queue: bool,
) {
    let offset_ms = mgr.clock_offset_ms();
    let expected_pos = expected_room_pos_ms(playback, offset_ms);
    let room_track_key = playback.track.as_ref().map(|t| t.provider_key());

    let (local_track_key, local_status, local_pos_ms, local_queue_sig) = {
        let core_g = core.lock().unwrap_or_else(|p| p.into_inner());
        (
            core_g.app.now_playing.as_ref().map(|t| t.provider_key()),
            core_g.app.player.status,
            core_g.app.player.position_ms,
            compute_queue_sig(&core_g.app.queue, core_g.app.queue_index),
        )
    };

    let (need_track_switch, needs_initial_seek, last_seek_at) = {
        let mut inner = mgr.inner.lock().unwrap_or_else(|p| p.into_inner());
        let switch = inner.guest_target_track_key != room_track_key
            || (room_track_key.is_some() && local_track_key != room_track_key);
        if switch {
            inner.guest_target_track_key = room_track_key.clone();
            inner.guest_needs_initial_seek = room_track_key.is_some();
            inner.guest_last_seek_at = None;
        }
        inner.guest_last_seq = playback.seq;
        (
            switch,
            inner.guest_needs_initial_seek,
            inner.guest_last_seek_at,
        )
    };

    let safe_remote_queue: Vec<TrackRef> = if sync_queue && !playback.queue.is_empty() {
        playback
            .queue
            .iter()
            .filter(|t| !commands::common::is_local_or_file_track(t))
            .cloned()
            .collect()
    } else {
        Vec::new()
    };

    if need_track_switch {
        {
            let mut core_g = core.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(track) = playback
                .track
                .clone()
                .filter(|t| !commands::common::is_local_or_file_track(t))
            {
                if !safe_remote_queue.is_empty() {
                    let target_key = track.provider_key();
                    let target_idx = playback
                        .queue_index
                        .filter(|&i| {
                            safe_remote_queue
                                .get(i)
                                .is_some_and(|t| t.provider_key() == target_key)
                        })
                        .or_else(|| {
                            safe_remote_queue
                                .iter()
                                .position(|t| t.provider_key() == target_key)
                        });
                    if let Some(idx) = target_idx {
                        core_g.app.gui_play_tracks(safe_remote_queue, idx);
                    } else {
                        core_g.app.gui_play_tracks(vec![track], 0);
                    }
                } else {
                    core_g.app.gui_play_tracks(vec![track], 0);
                }
            } else {
                core_g.app.control_stop();
                if sync_queue {
                    core_g.app.queue = safe_remote_queue;
                    core_g.app.queue_index = None;
                }
            }
        }
        if sync_queue {
            sync_host_baseline_from_core(mgr, core, 1600);
        }
        return;
    }

    // Если трек тот же, но другой ведущий/соведущий изменил очередь — зеркалим очередь без перезапуска трека
    if sync_queue && !safe_remote_queue.is_empty() {
        let remote_idx = playback
            .queue_index
            .map(|i| i.min(safe_remote_queue.len() - 1));
        let remote_q_sig = compute_queue_sig(&safe_remote_queue, remote_idx);
        if remote_q_sig != local_queue_sig {
            {
                let mut core_g = core.lock().unwrap_or_else(|p| p.into_inner());
                core_g.app.queue = safe_remote_queue;
                core_g.app.queue_index = remote_idx;
            }
            sync_host_baseline_from_core(mgr, core, 1200);
        }
    }

    if room_track_key.is_none() {
        return;
    }

    // Пока новый трек ещё резолвится/буферизуется — ждём перехода в Playing
    if matches!(local_status, PlaybackStatus::Buffering | PlaybackStatus::Stopped) {
        return;
    }

    if needs_initial_seek {
        if local_status == PlaybackStatus::Playing {
            let fresh_expected = expected_room_pos_ms(playback, offset_ms);
            {
                let mut core_g = core.lock().unwrap_or_else(|p| p.into_inner());
                if !playback.is_playing {
                    let _ = core_g.app.control_pause();
                    if playback.anchor_pos_ms > 350 {
                        core_g.app.gui_seek_to(playback.anchor_pos_ms);
                    }
                } else if fresh_expected > 350 {
                    core_g.app.gui_seek_to(fresh_expected);
                }
            }
            {
                let mut inner = mgr.inner.lock().unwrap_or_else(|p| p.into_inner());
                inner.guest_needs_initial_seek = false;
                inner.guest_last_seek_at = Some(Instant::now());
            }
            if sync_queue {
                sync_host_baseline_from_core(mgr, core, 1400);
            }
            return;
        } else if local_status == PlaybackStatus::Paused && !playback.is_playing {
            if playback.anchor_pos_ms > 350 && local_pos_ms.abs_diff(playback.anchor_pos_ms) > 400 {
                let mut core_g = core.lock().unwrap_or_else(|p| p.into_inner());
                core_g.app.gui_seek_to(playback.anchor_pos_ms);
            }
            {
                let mut inner = mgr.inner.lock().unwrap_or_else(|p| p.into_inner());
                inner.guest_needs_initial_seek = false;
                inner.guest_last_seek_at = Some(Instant::now());
            }
            if sync_queue {
                sync_host_baseline_from_core(mgr, core, 1400);
            }
            return;
        }
    }

    // Синхронизация Play / Pause
    if playback.is_playing && local_status == PlaybackStatus::Paused {
        let fresh_expected = expected_room_pos_ms(playback, offset_ms);
        {
            let mut core_g = core.lock().unwrap_or_else(|p| p.into_inner());
            let _ = core_g.app.control_resume();
            if local_pos_ms.abs_diff(fresh_expected) > 650 {
                core_g.app.gui_seek_to(fresh_expected);
            }
        }
        {
            let mut inner = mgr.inner.lock().unwrap_or_else(|p| p.into_inner());
            inner.guest_last_seek_at = Some(Instant::now());
        }
        if sync_queue {
            sync_host_baseline_from_core(mgr, core, 1400);
        }
        return;
    }

    if !playback.is_playing && local_status == PlaybackStatus::Playing {
        {
            let mut core_g = core.lock().unwrap_or_else(|p| p.into_inner());
            let _ = core_g.app.control_pause();
            if local_pos_ms.abs_diff(playback.anchor_pos_ms) > 500 {
                core_g.app.gui_seek_to(playback.anchor_pos_ms);
            }
        }
        if sync_queue {
            sync_host_baseline_from_core(mgr, core, 1400);
        }
        return;
    }

    // Синхронизация перемотки и дрейфа
    if playback.is_playing && local_status == PlaybackStatus::Playing {
        let cooldown_ok = last_seek_at
            .map(|t| t.elapsed() >= Duration::from_millis(2600))
            .unwrap_or(true);
        let drift = local_pos_ms.abs_diff(expected_pos);
        if (force_seek && drift > 450) || (cooldown_ok && drift > 850) {
            {
                let mut core_g = core.lock().unwrap_or_else(|p| p.into_inner());
                core_g.app.gui_seek_to(expected_pos);
            }
            {
                let mut inner = mgr.inner.lock().unwrap_or_else(|p| p.into_inner());
                inner.guest_last_seek_at = Some(Instant::now());
            }
            if sync_queue {
                sync_host_baseline_from_core(mgr, core, 1400);
            }
        }
    }
}

fn compute_queue_sig(queue: &[TrackRef], queue_index: Option<usize>) -> u64 {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    let mut hasher = DefaultHasher::new();
    queue.len().hash(&mut hasher);
    queue_index.hash(&mut hasher);
    for tr in queue {
        tr.provider.as_str().hash(&mut hasher);
        tr.id.hash(&mut hasher);
    }
    hasher.finish()
}

async fn run_community_events_ws_loop(core: Arc<Mutex<GuiCore>>, app: AppHandle) {
    let mut backoff_secs = 1u64;
    loop {
        let (is_auth, secrets_file) = {
            let core_g = core.lock().unwrap_or_else(|p| p.into_inner());
            let authed = matches!(core_g.account_state, AccountState::Authenticated { .. })
                && !core_g.server_offline;
            (authed, core_g.paths.secrets_file.clone())
        };
        if !is_auth {
            tokio::time::sleep(Duration::from_secs(2)).await;
            backoff_secs = 1;
            continue;
        }
        let secrets = SecretStore::new(secrets_file);
        let client = match commands::official_client_with_secrets(secrets.clone()).await {
            Ok(c) => c,
            Err(_) => {
                tokio::time::sleep(Duration::from_secs(backoff_secs)).await;
                backoff_secs = (backoff_secs * 2).min(10);
                continue;
            }
        };
        let Some(session_token) = client.session_token() else {
            tokio::time::sleep(Duration::from_secs(2)).await;
            continue;
        };

        let (ws_stream, _) = match connect_vessel_ws(
            "/api/v1/community/ws",
            &client,
            &session_token,
            &secrets,
        )
        .await
        {
            Ok(ok) => ok,
            Err(err) => {
                vessel_core::dlog!("[community-events-ws] connect failed: {err}");
                tokio::time::sleep(Duration::from_secs(backoff_secs)).await;
                backoff_secs = (backoff_secs * 2).min(10);
                continue;
            }
        };

        backoff_secs = 1;
        let (mut ws_sink, mut ws_source) = ws_stream.split();
        let ping_task = tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(20));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                interval.tick().await;
                if ws_sink.send(Message::Text("{}".into())).await.is_err() {
                    break;
                }
            }
        });

        while let Some(frame_res) = ws_source.next().await {
            let Ok(frame) = frame_res else {
                break;
            };
            match frame {
                Message::Text(txt) => {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&txt) {
                        let kind = val
                            .get("kind")
                            .and_then(|k| k.as_str())
                            .unwrap_or("refresh")
                            .to_string();
                        let _ = app.emit("vessel:community-updated", kind);
                    }
                }
                Message::Close(_) => break,
                _ => {}
            }
        }
        ping_task.abort();
        tokio::time::sleep(Duration::from_secs(backoff_secs)).await;
        backoff_secs = (backoff_secs * 2).min(10);
    }
}

pub async fn run_community_background_loop(
    core: Arc<Mutex<GuiCore>>,
    mgr: Arc<CommunityManager>,
    app: AppHandle,
) {
    let core_ev = Arc::clone(&core);
    let app_ev = app.clone();
    tokio::spawn(async move {
        run_community_events_ws_loop(core_ev, app_ev).await;
    });

    let mut sync_tick = tokio::time::interval(Duration::from_millis(150));
    sync_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    let mut last_presence_at = Instant::now() - Duration::from_secs(60);
    let mut last_presence_state: Option<String> = None;

    loop {
        sync_tick.tick().await;

        let (is_auth, my_uid, now_track, is_playing, pos_ms, secrets_file, queue_sig) = {
            let core_g = core.lock().unwrap_or_else(|p| p.into_inner());
            let (is_auth, uid) = match &core_g.account_state {
                AccountState::Authenticated { user_id, .. } if !core_g.server_offline => {
                    (true, Some(user_id.clone()))
                }
                _ => (false, None),
            };
            let track = core_g
                .app
                .now_playing
                .clone()
                .filter(|t| !commands::common::is_local_or_file_track(t));
            let playing = matches!(
                core_g.app.player.status,
                PlaybackStatus::Playing | PlaybackStatus::Buffering
            );
            let sig = compute_queue_sig(&core_g.app.queue, core_g.app.queue_index);
            (
                is_auth,
                uid,
                track,
                playing,
                core_g.app.player.position_ms,
                core_g.paths.secrets_file.clone(),
                sig,
            )
        };

        if !is_auth {
            continue;
        }

        // Проверяем состояние активной комнаты
        let room_opt = mgr.current_room();
        if let (Some(room), Some(uid)) = (room_opt, my_uid) {
            if is_room_controller_role(&room, &uid) {
                let is_active_controller = active_controller_uid(&room) == uid;
                let cur_key = now_track.as_ref().map(|t| t.provider_key());

                // Если другой ведущий/соведущий только что переключил трек и мы ещё завершаем буферизацию/начальный seek —
                // доводим синхронизацию до конца, если пользователь сам не переключил на другой трек.
                let finishing_remote_switch = if !is_active_controller {
                    let inner = mgr.inner.lock().unwrap_or_else(|p| p.into_inner());
                    inner.guest_needs_initial_seek && inner.guest_target_track_key == cur_key
                } else {
                    false
                };

                if finishing_remote_switch {
                    apply_guest_playback_step(&mgr, &core, &room.playback, false, true);
                } else {
                    // Ведущий / соведущий: отслеживаем смену трека, паузу, seek, изменение очереди и шлём в комнату.
                    // Heartbeat отправляет только текущий активный контроллер (`controller_user_id`).
                    let now = now_ms();
                    let (sync_reason, send_queue): (Option<String>, bool) = {
                        let mut inner = mgr.inner.lock().unwrap_or_else(|p| p.into_inner());
                        let suppressed = inner
                            .suppress_host_sync_until
                            .is_some_and(|until| Instant::now() < until);
                        if suppressed {
                            inner.host_last_track_key = cur_key;
                            inner.host_last_is_playing = is_playing;
                            inner.host_last_pos_ms = pos_ms;
                            inner.host_last_check_ms = now;
                            inner.host_last_queue_sig = Some(queue_sig);
                            (None, false)
                        } else {
                            let track_changed = inner.host_last_track_key != cur_key;
                            let play_changed = inner.host_last_is_playing != is_playing;
                            let queue_changed = inner.host_last_queue_sig != Some(queue_sig);
                            let dt = (now - inner.host_last_check_ms).max(0) as u64;
                            let predicted_pos = if inner.host_last_is_playing {
                                inner.host_last_pos_ms.saturating_add(dt)
                            } else {
                                inner.host_last_pos_ms
                            };
                            let jumped = !track_changed
                                && !play_changed
                                && pos_ms.abs_diff(predicted_pos) > 950;
                            let heartbeat_due = is_active_controller
                                && inner
                                    .host_last_heartbeat_at
                                    .map(|t| t.elapsed() >= Duration::from_secs(7))
                                    .unwrap_or(true);

                            let reason = if track_changed {
                                Some("track_change".to_string())
                            } else if queue_changed {
                                Some("queue_change".to_string())
                            } else if play_changed {
                                Some("play_pause".to_string())
                            } else if jumped {
                                Some("seek".to_string())
                            } else if heartbeat_due && is_playing {
                                Some("heartbeat".to_string())
                            } else {
                                None
                            };

                            let should_send_q =
                                reason.is_some() && (queue_changed || track_changed);
                            if reason.is_some() {
                                inner.host_last_track_key = cur_key;
                                inner.host_last_is_playing = is_playing;
                                inner.host_last_pos_ms = pos_ms;
                                inner.host_last_check_ms = now;
                                inner.host_last_heartbeat_at = Some(Instant::now());
                                inner.guest_needs_initial_seek = false;
                                if should_send_q {
                                    inner.host_last_queue_sig = Some(queue_sig);
                                }
                            } else {
                                inner.host_last_pos_ms = pos_ms;
                                inner.host_last_check_ms = now;
                            }
                            (reason, should_send_q)
                        }
                    };

                    if let Some(reason) = sync_reason {
                        let (queue_payload, queue_idx_payload) = if send_queue {
                            let core_g = core.lock().unwrap_or_else(|p| p.into_inner());
                            let safe_queue: Vec<TrackRef> = core_g
                                .app
                                .queue
                                .iter()
                                .filter(|t| !commands::common::is_local_or_file_track(t))
                                .cloned()
                                .collect();
                            let safe_idx = core_g.app.queue_index.and_then(|idx| {
                                if safe_queue.is_empty() {
                                    None
                                } else {
                                    Some(idx.min(safe_queue.len() - 1))
                                }
                            });
                            (Some(safe_queue), safe_idx)
                        } else {
                            (None, None)
                        };
                        let sent_ws = mgr.send_ws(RoomWsClientMsg::HostSync {
                            track: now_track.clone(),
                            is_playing,
                            position_ms: pos_ms,
                            reason: reason.clone(),
                            queue: queue_payload.clone(),
                            queue_index: queue_idx_payload,
                        });
                        if !sent_ws {
                            let secrets = SecretStore::new(secrets_file.clone());
                            if let Ok(client) = commands::official_client_with_secrets(secrets).await
                            {
                                let _ = client
                                    .community_room_host_sync(
                                        &room.summary.id,
                                        &RoomHostSyncRequest {
                                            track: now_track.clone(),
                                            is_playing,
                                            position_ms: pos_ms,
                                            reason,
                                            queue: queue_payload,
                                            queue_index: queue_idx_payload,
                                        },
                                    )
                                    .await;
                            }
                        }
                    }
                }
            } else {
                // Гость: поддерживаем синхронность локального плеера с якорем комнаты
                apply_guest_playback_step(&mgr, &core, &room.playback, false, false);
            }
        }

        // Фоновый heartbeat присутствия для вкладки «Друзья» (показывает кто что слушает)
        let cur_presence_key = if is_playing {
            now_track.as_ref().map(|t| t.provider_key())
        } else {
            None
        };
        let track_switched_for_presence = last_presence_state != cur_presence_key;
        if track_switched_for_presence || last_presence_at.elapsed() >= Duration::from_secs(8) {
            last_presence_state = cur_presence_key;
            last_presence_at = Instant::now();
            let secrets = SecretStore::new(secrets_file);
            if let Ok(client) = commands::official_client_with_secrets(secrets).await {
                let track_for_presence = if is_playing { now_track } else { None };
                let _ = client.community_presence_heartbeat(track_for_presence).await;
            }
        }
    }
}

pub async fn client_with_secrets_from_core(
    core: &Arc<Mutex<GuiCore>>,
) -> Result<(ServerClient, Option<String>), String> {
    let (secrets_file, my_user_id) = {
        let core_g = core.lock().unwrap_or_else(|p| p.into_inner());
        let uid = match &core_g.account_state {
            AccountState::Authenticated { user_id, .. } => Some(user_id.clone()),
            _ => None,
        };
        (core_g.paths.secrets_file.clone(), uid)
    };
    let secrets = SecretStore::new(secrets_file);
    let client = commands::official_client_with_secrets(secrets).await?;
    Ok((client, my_user_id))
}
