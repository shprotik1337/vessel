use std::{
    collections::HashSet,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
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
    let ws_base = vessel_core::community_domain::validate_ws_base_url(
        normalized,
        cfg!(debug_assertions),
    )?;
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
    community_domain::{active_controller_uid, compute_queue_sig},
    model::TrackRef,
    protocol::{
        RoomDetail, RoomHostSyncRequest, RoomPlaybackState, RoomWsClientMsg, RoomWsServerMsg,
        USER_SESSION_HEADER,
    },
    remote::ServerClient,
    secrets::SecretStore,
    user::AccountState,
};

pub use vessel_core::community_domain::{
    is_room_controller_role, sanitize_community_overview, sanitize_community_user_profile,
    sanitize_room_detail,
};

use crate::{GuiCore, commands};

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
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

    // Последний известный хэш прав из HTTP-фоллбека presence/heartbeat
    last_entitlements_hash: Option<String>,
}

pub struct CommunityManager {
    inner: Mutex<CommunityRuntime>,
    auth_epoch_tx: tokio::sync::watch::Sender<u64>,
    room_notify: Arc<tokio::sync::Notify>,
    events_ws_connected: AtomicBool,
    presence_tx: tokio::sync::watch::Sender<Option<TrackRef>>,
}

impl CommunityManager {
    pub fn new() -> Self {
        let (auth_epoch_tx, _) = tokio::sync::watch::channel(0u64);
        let (presence_tx, _) = tokio::sync::watch::channel(None);
        Self {
            inner: Mutex::new(CommunityRuntime::default()),
            auth_epoch_tx,
            room_notify: Arc::new(tokio::sync::Notify::new()),
            events_ws_connected: AtomicBool::new(false),
            presence_tx,
        }
    }

    pub fn is_events_ws_connected(&self) -> bool {
        self.events_ws_connected.load(Ordering::Acquire)
    }

    pub fn set_events_ws_connected(&self, connected: bool) {
        self.events_ws_connected.store(connected, Ordering::Release);
    }

    pub fn subscribe_presence_track(&self) -> tokio::sync::watch::Receiver<Option<TrackRef>> {
        self.presence_tx.subscribe()
    }

    pub fn set_presence_track(&self, track: Option<TrackRef>) {
        let _ = self.presence_tx.send(track);
    }

    pub fn has_active_room(&self) -> bool {
        let inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        inner.room.is_some()
    }

    pub fn subscribe_auth_epoch(&self) -> tokio::sync::watch::Receiver<u64> {
        self.auth_epoch_tx.subscribe()
    }

    pub fn notify_auth_changed(&self) {
        let next = self.auth_epoch_tx.borrow().wrapping_add(1);
        let _ = self.auth_epoch_tx.send(next);
    }

    /// Немедленно очищает комнату и разрывает все активные community WebSocket-соединения.
    pub fn notify_logout(&self, app: Option<&AppHandle>) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
            inner.last_entitlements_hash = None;
        }
        self.clear_room(app);
        self.notify_auth_changed();
    }

    /// Фиксирует хэш `X-Vessel-Entitlements-Hash` из HTTP-heartbeat.
    /// Возвращает `true`, если хэш сменился относительно предыдущего (нужен refresh прав).
    pub fn record_entitlements_hash(&self, hash: String) -> bool {
        let mut inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        let changed = inner
            .last_entitlements_hash
            .as_deref()
            .is_some_and(|prev| prev != hash);
        inner.last_entitlements_hash = Some(hash);
        changed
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
        let updated = {
            let mut inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
            if inner
                .room
                .as_ref()
                .is_some_and(|r| r.summary.id == room.summary.id)
            {
                inner.room = Some(room.clone());
                true
            } else {
                false
            }
        };
        if updated {
            let _ = app.emit_to("main", "vessel:room-updated", Some(room));
        }
    }

    pub fn clear_room(&self, app: Option<&AppHandle>) {
        {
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
        }
        if let Some(app_handle) = app {
            let _ = app_handle.emit_to("main", "vessel:room-updated", Option::<RoomDetail>::None);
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
        let room_gen = {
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
                None
            } else {
                inner.generation = inner.generation.saturating_add(1);
                inner.ws_tx = None;
                Some(inner.generation)
            }
        };

        let _ = app.emit_to("main", "vessel:room-updated", Some(room));
        self.room_notify.notify_one();

        let Some(room_gen) = room_gen else {
            return;
        };

        let mgr = Arc::clone(self);
        let app_c = app.clone();
        let core_c = Arc::clone(core);
        tokio::spawn(async move {
            run_room_ws_loop(mgr, room_gen, room_id, app_c, core_c).await;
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
    room_gen: u64,
    room_id: String,
    app: AppHandle,
    core: Arc<Mutex<GuiCore>>,
) {
    let mut backoff_secs = 1u64;
    let mut shutdown_rx = crate::session_sync::background_shutdown_tx().subscribe();
    let mut auth_rx = mgr.subscribe_auth_epoch();

    loop {
        if *shutdown_rx.borrow() {
            return;
        }
        {
            let inner = mgr.inner.lock().unwrap_or_else(|p| p.into_inner());
            if inner.generation != room_gen || inner.room.as_ref().map(|r| r.summary.id.as_str()) != Some(&room_id) {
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
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_secs(backoff_secs)) => {}
                    _ = shutdown_rx.changed() => return,
                    _ = auth_rx.changed() => return,
                }
                backoff_secs = (backoff_secs * 2).min(8);
                continue;
            }
        };

        let Some(session_token) = client.session_token() else {
            // Сессия отозвана/отсутствует — сбрасываем локальную комнату, чтобы не оставлять
            // вечный лок гостя комнаты (`is_guest_in_room()`) после forced 401.
            mgr.clear_room(Some(&app));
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
                let err_low = err.to_ascii_lowercase();
                if err_low.contains("403") || err_low.contains("404") || err_low.contains("forbidden") || err_low.contains("not found") {
                    vessel_core::dlog!("[community-ws] room closed or access denied, clearing local room state");
                    mgr.clear_room(Some(&app));
                    return;
                }
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_secs(backoff_secs)) => {}
                    _ = shutdown_rx.changed() => return,
                    _ = auth_rx.changed() => return,
                }
                backoff_secs = (backoff_secs * 2).min(8);
                continue;
            }
        };

        backoff_secs = 1;
        let (mut ws_sink, mut ws_source) = ws_stream.split();
        let (out_tx, mut out_rx) = mpsc::unbounded_channel::<RoomWsClientMsg>();

        {
            let mut inner = mgr.inner.lock().unwrap_or_else(|p| p.into_inner());
            if inner.generation != room_gen {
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
        let mut terminated_locally = false;
        loop {
            let next_frame = tokio::select! {
                frame = ws_source.next() => frame,
                _ = shutdown_rx.changed() => {
                    terminated_locally = true;
                    break;
                }
                _ = auth_rx.changed() => {
                    terminated_locally = true;
                    break;
                }
            };
            let Some(frame_res) = next_frame else {
                break;
            };
            let Ok(frame) = frame_res else {
                break;
            };
            match frame {
                Message::Text(txt) => {
                    let Ok(ev) = serde_json::from_str::<RoomWsServerMsg>(&txt) else {
                        continue;
                    };
                    if handle_ws_server_event(&mgr, room_gen, &room_id, ev, &app, &core) {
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
            if inner.generation == room_gen {
                inner.ws_tx = None;
            }
        }

        if closed_by_server || terminated_locally {
            return;
        }
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(backoff_secs)) => {}
            _ = shutdown_rx.changed() => return,
            _ = auth_rx.changed() => return,
        }
        backoff_secs = (backoff_secs * 2).min(8);
    }
}

/// Возвращает `true`, если комната закрыта сервером.
fn handle_ws_server_event(
    mgr: &Arc<CommunityManager>,
    room_gen: u64,
    room_id: &str,
    ev: RoomWsServerMsg,
    app: &AppHandle,
    core: &Arc<Mutex<GuiCore>>,
) -> bool {
    let fx = {
        let mut inner = mgr.inner.lock().unwrap_or_else(|p| p.into_inner());
        if inner.generation != room_gen {
            return true;
        }
        let my_uid_owned = inner.my_user_id.clone();
        let inner_ref = &mut *inner;
        let fx = vessel_core::community_domain::reduce_room_ws_event(
            &mut inner_ref.room,
            &mut inner_ref.best_rtt_ms,
            &mut inner_ref.clock_offset_ms,
            &mut inner_ref.locally_approved_tracks,
            my_uid_owned.as_deref(),
            room_id,
            now_ms(),
            ev,
        );
        if let Some(suppress_ms) = fx.suppress_host_sync_ms {
            inner_ref.suppress_host_sync_until =
                Some(Instant::now() + Duration::from_millis(suppress_ms));
        }
        if let Some(ref pb) = fx.became_controller_baseline {
            inner_ref.host_last_track_key = pb.track.as_ref().map(|t| t.provider_key());
            inner_ref.host_last_is_playing = pb.is_playing;
            inner_ref.host_last_pos_ms = pb.anchor_pos_ms;
            inner_ref.host_last_check_ms = now_ms();
            inner_ref.host_last_queue_sig = Some(compute_queue_sig(&pb.queue, pb.queue_index));
        }
        if fx.closed_room.is_some() || fx.kicked_from_room.is_some() {
            inner_ref.generation = inner_ref.generation.saturating_add(1);
            inner_ref.ws_tx = None;
            inner_ref.guest_target_track_key = None;
            inner_ref.guest_needs_initial_seek = false;
        }
        fx
    };

    // Все IPC-эмиссии выполняются строго ПОСЛЕ освобождения `mgr.inner` мьютекса.
    if let Some(room_opt) = fx.emit_room_updated {
        let _ = app.emit_to("main", "vessel:room-updated", room_opt);
    }
    if let Some(msg) = fx.emit_room_chat {
        let _ = app.emit_to("main", "vessel:room-chat", msg);
    }
    if let Some(detail) = fx.emit_room_error {
        let _ = app.emit_to("main", "vessel:room-error", detail);
    }

    let should_sync_remote = fx.sync_remote_playback;
    let play_for_host = fx.play_for_host;
    let closed_payload = fx.closed_room;
    let kicked_payload = fx.kicked_from_room;

    if let Some((closed_id, reason)) = closed_payload {
        let _ = app.emit_to("main", "vessel:room-updated", Option::<RoomDetail>::None);
        let _ = app.emit_to(
            "main",
            "vessel:room-closed",
            serde_json::json!({ "room_id": closed_id, "reason": reason }),
        );
        return true;
    }

    if let Some((kicked_id, reason)) = kicked_payload {
        {
            let mut core_g = crate::commands::common::lock_arc(core);
            core_g.app.control_stop();
        }
        let _ = app.emit_to("main", "vessel:room-updated", Option::<RoomDetail>::None);
        let _ = app.emit_to(
            "main",
            "vessel:room-kicked",
            serde_json::json!({ "room_id": kicked_id, "reason": reason }),
        );
        return true;
    }

    if let Some((approved_tracks, play_immediately)) = play_for_host {
        let mut core_g = crate::commands::common::lock_arc(core);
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
    vessel_core::community_domain::expected_room_pos_ms(playback, clock_offset_ms, now_ms())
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
            let mut core_g = crate::commands::common::lock_arc(core);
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
                let mut core_g = crate::commands::common::lock_arc(core);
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
                let mut core_g = crate::commands::common::lock_arc(core);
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
                let mut core_g = crate::commands::common::lock_arc(core);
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
            let mut core_g = crate::commands::common::lock_arc(core);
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
            let mut core_g = crate::commands::common::lock_arc(core);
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
                let mut core_g = crate::commands::common::lock_arc(core);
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

async fn run_community_events_ws_loop(
    core: Arc<Mutex<GuiCore>>,
    mgr: Arc<CommunityManager>,
    app: AppHandle,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
) {
    let mut backoff_secs = 1u64;
    let mut auth_rx = mgr.subscribe_auth_epoch();
    loop {
        if *shutdown_rx.borrow() {
            return;
        }
        let (is_auth, secrets_file) = {
            let core_g = core.lock().unwrap_or_else(|p| p.into_inner());
            let authed = matches!(core_g.account_state, AccountState::Authenticated { .. })
                && !core_g.server_offline;
            (authed, core_g.paths.secrets_file.clone())
        };
        if !is_auth {
            backoff_secs = 1;
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(2)) => {}
                _ = shutdown_rx.changed() => return,
                _ = auth_rx.changed() => {}
            }
            continue;
        }
        let secrets = SecretStore::new(secrets_file);
        let client = match commands::official_client_with_secrets(secrets.clone()).await {
            Ok(c) => c,
            Err(_) => {
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_secs(backoff_secs)) => {}
                    _ = shutdown_rx.changed() => return,
                    _ = auth_rx.changed() => {}
                }
                backoff_secs = (backoff_secs * 2).min(10);
                continue;
            }
        };
        let Some(session_token) = client.session_token() else {
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(2)) => {}
                _ = shutdown_rx.changed() => return,
                _ = auth_rx.changed() => {}
            }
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
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_secs(backoff_secs)) => {}
                    _ = shutdown_rx.changed() => return,
                    _ = auth_rx.changed() => {}
                }
                backoff_secs = (backoff_secs * 2).min(10);
                continue;
            }
        };

        backoff_secs = 1;
        mgr.set_events_ws_connected(true);
        let (mut ws_sink, mut ws_source) = ws_stream.split();
        let mut presence_rx = mgr.subscribe_presence_track();
        let ping_task = tokio::spawn(async move {
            // Сразу отправляем актуальный трек при подключении WS.
            let initial_track = presence_rx.borrow_and_update().clone();
            if let Ok(payload) = serde_json::to_string(&serde_json::json!({
                "type": "presence",
                "track": initial_track,
            })) {
                if ws_sink.send(Message::Text(payload.into())).await.is_err() {
                    return;
                }
            }
            let mut interval = tokio::time::interval(Duration::from_secs(25));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            interval.tick().await;
            loop {
                tokio::select! {
                    _ = interval.tick() => {
                        if ws_sink.send(Message::Text("{}".into())).await.is_err() {
                            break;
                        }
                    }
                    changed = presence_rx.changed() => {
                        if changed.is_err() {
                            break;
                        }
                        let current_track = presence_rx.borrow_and_update().clone();
                        let Ok(payload) = serde_json::to_string(&serde_json::json!({
                            "type": "presence",
                            "track": current_track,
                        })) else {
                            continue;
                        };
                        if ws_sink.send(Message::Text(payload.into())).await.is_err() {
                            break;
                        }
                    }
                }
            }
        });

        let mut auth_dropped = false;
        loop {
            let next_frame = tokio::select! {
                frame = ws_source.next() => frame,
                _ = shutdown_rx.changed() => {
                    mgr.set_events_ws_connected(false);
                    ping_task.abort();
                    return;
                }
                _ = auth_rx.changed() => {
                    auth_dropped = true;
                    break;
                }
            };
            let Some(frame_res) = next_frame else {
                break;
            };
            let Ok(frame) = frame_res else {
                break;
            };
            match frame {
                Message::Text(txt) => {
                    if let Ok(msg) =
                        serde_json::from_str::<vessel_core::protocol::CommunityWsServerMsg>(&txt)
                    {
                        match msg {
                            vessel_core::protocol::CommunityWsServerMsg::CommunityUpdated {
                                kind,
                            } => {
                                if let Some(raw_ver) = kind.strip_prefix("app_update:") {
                                    let ver = raw_ver.trim();
                                    if !ver.is_empty()
                                        && ver.len() <= 32
                                        && ver.bytes().all(|b| {
                                            b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b'_'
                                        })
                                    {
                                        let _ = app.emit_to(
                                            "main",
                                            "vessel:app-update-available",
                                            ver.to_string(),
                                        );
                                    }
                                    continue;
                                }
                                let normalized = if kind.trim().is_empty() {
                                    "refresh".to_string()
                                } else {
                                    kind
                                };
                                let _ = app.emit_to("main", "vessel:community-updated", normalized);
                            }
                            vessel_core::protocol::CommunityWsServerMsg::EntitlementsUpdated {
                                entitlements,
                            } => {
                                let _ = app.emit_to(
                                    "main",
                                    "vessel:entitlements-updated",
                                    entitlements,
                                );
                            }
                            vessel_core::protocol::CommunityWsServerMsg::Unknown => {}
                        }
                    }
                }
                Message::Close(_) => break,
                _ => {}
            }
        }
        mgr.set_events_ws_connected(false);
        ping_task.abort();
        if auth_dropped {
            backoff_secs = 1;
            continue;
        }
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(backoff_secs)) => {}
            _ = shutdown_rx.changed() => return,
            _ = auth_rx.changed() => { backoff_secs = 1; continue; }
        }
        backoff_secs = (backoff_secs * 2).min(10);
    }
}

pub async fn run_community_background_loop(
    core: Arc<Mutex<GuiCore>>,
    mgr: Arc<CommunityManager>,
    app: AppHandle,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
) {
    let core_ev = Arc::clone(&core);
    let mgr_ev = Arc::clone(&mgr);
    let app_ev = app.clone();
    let shutdown_ev = shutdown_rx.clone();
    tokio::spawn(async move {
        run_community_events_ws_loop(core_ev, mgr_ev, app_ev, shutdown_ev).await;
    });

    let mut last_presence_at: Option<Instant> = None;
    let mut last_presence_state: Option<String> = None;

    loop {
        if *shutdown_rx.borrow() {
            return;
        }
        // 150ms high-frequency sync нужен ТОЛЬКО при активной комнате.
        // Вне комнаты спим 2с (с мгновенным пробуждением при входе в комнату или shutdown)
        // и не хэшируем очередь `compute_queue_sig` впустую.
        let in_room = mgr.has_active_room();
        if in_room {
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_millis(150)) => {}
                _ = shutdown_rx.changed() => return,
            }
        } else {
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(2)) => {}
                _ = mgr.room_notify.notified() => {}
                _ = shutdown_rx.changed() => return,
            }
        }
        if *shutdown_rx.borrow() {
            return;
        }

        let room_opt = mgr.current_room();
        let need_queue_sig = room_opt.is_some();

        let (start_gen, is_auth, my_uid, now_track, is_playing, pos_ms, secrets_file, queue_sig) = {
            let core_g = core.lock().unwrap_or_else(|p| p.into_inner());
            let start_gen = vessel_core::vault_sync::current_account_generation();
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
            let sig = if need_queue_sig {
                compute_queue_sig(&core_g.app.queue, core_g.app.queue_index)
            } else {
                0
            };
            (
                start_gen,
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
                            let safe_idx = core_g
                                .app
                                .now_playing
                                .as_ref()
                                .filter(|t| !commands::common::is_local_or_file_track(t))
                                .and_then(|cur| {
                                    let cur_key = cur.provider_key();
                                    safe_queue.iter().position(|t| t.provider_key() == cur_key)
                                })
                                .or_else(|| {
                                    core_g.app.queue_index.and_then(|idx| {
                                        if safe_queue.is_empty() {
                                            None
                                        } else {
                                            Some(idx.min(safe_queue.len() - 1))
                                        }
                                    })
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
                                let client = client.with_account_generation(start_gen);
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

        // Presence присутствия для вкладки «Друзья»: при живом /community/ws шлём строго по событию
        // через WebSocket (0 лишних HTTP-запросов), а HTTP-heartbeat используем только как фоллбек раз в 55с.
        let cur_presence_key = if is_playing {
            now_track.as_ref().map(|t| t.provider_key())
        } else {
            None
        };
        let track_switched_for_presence = last_presence_state != cur_presence_key;
        if track_switched_for_presence {
            last_presence_state = cur_presence_key;
            let track_for_ws = if is_playing { now_track.clone() } else { None };
            mgr.set_presence_track(track_for_ws);
        }
        if !mgr.is_events_ws_connected() {
            let presence_due = last_presence_at
                .map(|at| at.elapsed() >= Duration::from_secs(55))
                .unwrap_or(true);
            if track_switched_for_presence || presence_due {
                last_presence_at = Some(Instant::now());
                let secrets_path = secrets_file;
                let track_for_presence = if is_playing { now_track } else { None };
                let mgr_hb = Arc::clone(&mgr);
                let app_hb = app.clone();
                tokio::spawn(async move {
                    if vessel_core::vault_sync::current_account_generation() != start_gen {
                        return;
                    }
                    let secrets = SecretStore::new(secrets_path);
                    if let Ok(client) = commands::official_client_with_secrets(secrets).await {
                        let client = client.with_account_generation(start_gen);
                        if let Ok(Some(hash)) =
                            client.community_presence_heartbeat(track_for_presence).await
                            && vessel_core::vault_sync::current_account_generation() == start_gen
                            && mgr_hb.record_entitlements_hash(hash)
                        {
                            let _ = app_hb.emit_to("main", "vessel:entitlements-invalidated", ());
                        }
                    }
                });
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
