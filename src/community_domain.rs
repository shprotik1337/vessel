//! Доменная логика совместных комнат и сообщества (вынесена из `apps/vessel-gui/src-tauri`, Спринт A4).
//!
//! Содержит санитизацию от локальных/`file://` треков (приватность + безопасность),
//! правила ролей ведущего/соведущего и расчёт сигнатуры очереди комнаты.

use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
};

use crate::{
    model::{ProviderKind, TrackRef},
    protocol::{
        CommunityOverviewResponse, CommunityUser, CommunityUserProfileResponse, RoomChatMessage,
        RoomDetail, RoomPlaybackState, RoomSummary, RoomWsServerMsg,
    },
};

/// Возвращает `true`, если трек является локальным файлом (никогда не должен передаваться в комнаты/телеметрию).
pub fn is_local_or_file_track(track: &TrackRef) -> bool {
    track.provider == ProviderKind::Local
        || track.web_url.scheme().eq_ignore_ascii_case("file")
        || track
            .artwork_url
            .as_ref()
            .is_some_and(|u| u.scheme().eq_ignore_ascii_case("file"))
        || track
            .album_url
            .as_ref()
            .is_some_and(|u| u.scheme().eq_ignore_ascii_case("file"))
}

pub fn sanitize_community_user(user: &mut CommunityUser) {
    if user
        .current_track
        .as_ref()
        .is_some_and(is_local_or_file_track)
    {
        user.current_track = None;
    }
}

pub fn sanitize_room_summary(summary: &mut RoomSummary) {
    sanitize_community_user(&mut summary.owner);
    for m in &mut summary.members_preview {
        sanitize_community_user(m);
    }
    if summary
        .current_track
        .as_ref()
        .is_some_and(is_local_or_file_track)
    {
        summary.current_track = None;
    }
}

pub fn sanitize_room_playback(pb: &mut RoomPlaybackState) {
    if pb.track.as_ref().is_some_and(is_local_or_file_track) {
        pb.track = None;
    }
    let orig_idx = pb.queue_index;
    let mut new_queue = Vec::with_capacity(pb.queue.len());
    let mut mapped_idx = None;
    for (idx, track) in pb.queue.drain(..).enumerate() {
        if is_local_or_file_track(&track) {
            continue;
        }
        if orig_idx == Some(idx) {
            mapped_idx = Some(new_queue.len());
        }
        new_queue.push(track);
    }
    pb.queue = new_queue;
    pb.queue_index = mapped_idx;
}

pub fn sanitize_room_detail(room: &mut RoomDetail) {
    sanitize_room_summary(&mut room.summary);
    for m in &mut room.members {
        sanitize_community_user(&mut m.user);
    }
    sanitize_room_playback(&mut room.playback);
    room.suggestions
        .retain(|s| !is_local_or_file_track(&s.track));
    for s in &mut room.suggestions {
        s.tracks.retain(|tr| !is_local_or_file_track(tr));
    }
    for msg in &mut room.messages {
        if let Some(ref mut u) = msg.user {
            sanitize_community_user(u);
        }
        if let Some(ref mut s) = msg.suggestion {
            if is_local_or_file_track(&s.track) {
                msg.suggestion = None;
            } else {
                s.tracks.retain(|tr| !is_local_or_file_track(tr));
            }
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
        .retain(|item| !is_local_or_file_track(&item.track));
    profile
        .stats
        .recent_tracks
        .retain(|item| !is_local_or_file_track(&item.track));
}

pub fn is_room_controller_role(room: &RoomDetail, uid: &str) -> bool {
    room.summary.owner.id == uid
        || room
            .members
            .iter()
            .any(|m| m.user.id == uid && (m.role == "host" || m.role == "co_host"))
}

pub fn active_controller_uid(room: &RoomDetail) -> &str {
    room.playback
        .controller_user_id
        .as_deref()
        .unwrap_or(room.summary.owner.id.as_str())
}

pub fn compute_queue_sig(queue: &[TrackRef], queue_index: Option<usize>) -> u64 {
    let mut hasher = DefaultHasher::new();
    queue_index.hash(&mut hasher);
    queue.len().hash(&mut hasher);
    for t in queue.iter().take(64) {
        t.provider_key().hash(&mut hasher);
    }
    hasher.finish()
}

/// Проверяет схему/хост базового URL для WebSocket-подключения сообщества (`https://` или loopback `http://` в debug).
pub fn validate_ws_base_url(base_url: &str, allow_debug_loopback: bool) -> Result<String, String> {
    let parsed_base = url::Url::parse(base_url).map_err(|e| format!("invalid ws base: {e}"))?;
    let is_loopback = matches!(
        parsed_base.host_str(),
        Some("127.0.0.1" | "localhost" | "[::1]" | "::1")
    );
    let allow_debug_ws = allow_debug_loopback && parsed_base.scheme() == "http" && is_loopback;
    if parsed_base.scheme() != "https" && !allow_debug_ws {
        return Err("для WebSocket сообщества требуется HTTPS/WSS".to_string());
    }
    Ok(base_url
        .replacen("https://", "wss://", 1)
        .replacen("http://", "ws://", 1))
}

/// Обновляет оценку `(best_rtt_ms, clock_offset_ms)` по ответу `Pong`.
pub fn update_clock_offset_rtt(
    best_rtt_ms: Option<i64>,
    clock_offset_ms: i64,
    client_ts_ms: i64,
    server_ts_ms: i64,
    received_ts_ms: i64,
) -> (Option<i64>, i64) {
    let rtt = (received_ts_ms - client_ts_ms).max(0);
    let est_offset = server_ts_ms - (client_ts_ms + rtt / 2);
    match best_rtt_ms {
        None => (Some(rtt), est_offset),
        Some(best) if rtt <= best + 25 => (Some(rtt.min(best)), est_offset),
        Some(best) => (Some(best), (clock_offset_ms * 3 + est_offset) / 4),
    }
}

/// Вычисляет ожидаемую позицию воспроизведения в комнате с учётом смещения часов сервера.
pub fn expected_room_pos_ms(
    playback: &RoomPlaybackState,
    clock_offset_ms: i64,
    local_now_ms: i64,
) -> u64 {
    if !playback.is_playing {
        return playback.anchor_pos_ms;
    }
    let server_now = local_now_ms.saturating_add(clock_offset_ms);
    let elapsed = (server_now - playback.anchor_server_ts_ms).max(0) as u64;
    let raw = playback.anchor_pos_ms.saturating_add(elapsed);
    if let Some(dur) = playback.track.as_ref().and_then(|t| t.duration_ms) {
        if dur > 0 {
            return raw.min(dur);
        }
    }
    raw
}

/// Сайд-эффекты чистого редьюсера WS-событий комнаты (эмиссия IPC и управление плеером).
#[derive(Default)]
pub struct RoomWsEffects {
    pub emit_room_updated: Option<Option<RoomDetail>>,
    pub emit_room_chat: Option<RoomChatMessage>,
    pub emit_room_error: Option<String>,
    pub sync_remote_playback: Option<(RoomPlaybackState, bool, bool)>,
    pub suppress_host_sync_ms: Option<u64>,
    pub became_controller_baseline: Option<RoomPlaybackState>,
    pub play_for_host: Option<(Vec<TrackRef>, bool)>,
    pub closed_room: Option<(String, String)>,
    pub kicked_from_room: Option<(String, String)>,
}

/// Чистый редьюсер входящего WS-события комнаты (без зависимостей на Tauri/Mutex/Tokio).
/// Обновляет `room`, `best_rtt_ms`, `clock_offset_ms`, `locally_approved_tracks` и возвращает
/// список эффектов для транспортного слоя (`src-tauri/src/community.rs`).
pub fn reduce_room_ws_event(
    room_slot: &mut Option<RoomDetail>,
    best_rtt_ms: &mut Option<i64>,
    clock_offset_ms: &mut i64,
    locally_approved_tracks: &mut std::collections::HashSet<String>,
    my_uid: Option<&str>,
    room_id: &str,
    now_ms: i64,
    ev: RoomWsServerMsg,
) -> RoomWsEffects {
    let mut fx = RoomWsEffects::default();
    let is_host = room_slot
        .as_ref()
        .zip(my_uid)
        .is_some_and(|(r, uid)| r.summary.owner.id == uid);
    let was_controller_role = room_slot
        .as_ref()
        .zip(my_uid)
        .is_some_and(|(r, uid)| is_room_controller_role(r, uid));

    match ev {
        RoomWsServerMsg::Pong {
            client_ts_ms,
            server_ts_ms,
        } => {
            let (best, offset) = update_clock_offset_rtt(
                *best_rtt_ms,
                *clock_offset_ms,
                client_ts_ms,
                server_ts_ms,
                now_ms,
            );
            *best_rtt_ms = best;
            *clock_offset_ms = offset;
        }
        RoomWsServerMsg::RoomSnapshot {
            mut room,
            server_ts_ms,
        } => {
            sanitize_room_detail(&mut room);
            if best_rtt_ms.is_none() && server_ts_ms > 0 {
                *clock_offset_ms = server_ts_ms - now_ms;
            }
            let new_can_control = my_uid.is_some_and(|uid| is_room_controller_role(&room, uid));
            let new_is_active_ctrl = my_uid.is_some_and(|uid| active_controller_uid(&room) == uid);
            let pb = room.playback.clone();
            fx.emit_room_updated = Some(Some(room.clone()));
            *room_slot = Some(room);
            if !new_is_active_ctrl {
                if new_can_control {
                    fx.suppress_host_sync_ms = Some(1600);
                }
                fx.sync_remote_playback = Some((pb, false, new_can_control));
            }
        }
        RoomWsServerMsg::PlaybackUpdated {
            mut playback,
            server_ts_ms,
            reason,
        } => {
            sanitize_room_playback(&mut playback);
            if best_rtt_ms.is_none() && server_ts_ms > 0 {
                *clock_offset_ms = server_ts_ms - now_ms;
            }
            let mut cur_can_control = was_controller_role;
            let mut is_my_update = is_host;
            if let Some(room) = room_slot.as_mut() {
                room.playback = playback.clone();
                room.summary.current_track = playback.track.clone();
                cur_can_control = my_uid.is_some_and(|uid| is_room_controller_role(room, uid));
                is_my_update = my_uid.is_some_and(|uid| active_controller_uid(room) == uid);
                fx.emit_room_updated = Some(Some(room.clone()));
            }
            if !is_my_update {
                if cur_can_control {
                    fx.suppress_host_sync_ms = Some(1600);
                }
                fx.sync_remote_playback = Some((playback, reason == "seek", cur_can_control));
            }
        }
        RoomWsServerMsg::MembersUpdated {
            mut members,
            member_count,
        } => {
            for m in &mut members {
                sanitize_community_user(&mut m.user);
            }
            if let Some(room) = room_slot.as_mut() {
                room.members = members.clone();
                room.summary.member_count = member_count;
                room.summary.members_preview = members.into_iter().take(3).map(|m| m.user).collect();
                let now_can_control = my_uid.is_some_and(|uid| is_room_controller_role(room, uid));
                if !was_controller_role && now_can_control {
                    let pb = room.playback.clone();
                    fx.became_controller_baseline = Some(pb.clone());
                    fx.suppress_host_sync_ms = Some(1400);
                    fx.sync_remote_playback = Some((pb, false, true));
                }
                fx.emit_room_updated = Some(Some(room.clone()));
            }
        }
        RoomWsServerMsg::ChatMessage { mut message } => {
            if let Some(ref mut u) = message.user {
                sanitize_community_user(u);
            }
            if let Some(ref mut s) = message.suggestion {
                if is_local_or_file_track(&s.track) {
                    message.suggestion = None;
                } else {
                    s.tracks.retain(|tr| !is_local_or_file_track(tr));
                }
            }
            if let Some(room) = room_slot.as_mut() {
                if !room.messages.iter().any(|m| m.id == message.id) {
                    room.messages.push(message.clone());
                    if room.messages.len() > 150 {
                        let drop_n = room.messages.len() - 150;
                        room.messages.drain(..drop_n);
                    }
                }
                fx.emit_room_updated = Some(Some(room.clone()));
            }
            fx.emit_room_chat = Some(message);
        }
        RoomWsServerMsg::SuggestionsUpdated { mut suggestions } => {
            suggestions.retain(|s| !is_local_or_file_track(&s.track));
            for s in &mut suggestions {
                s.tracks.retain(|tr| !is_local_or_file_track(tr));
            }
            if let Some(room) = room_slot.as_mut() {
                room.suggestions = suggestions.clone();
                for msg in room.messages.iter_mut() {
                    if let Some(ref mut s) = msg.suggestion {
                        if let Some(fresh) = suggestions.iter().find(|it| it.id == s.id) {
                            s.status = fresh.status.clone();
                        }
                    }
                }
                fx.emit_room_updated = Some(Some(room.clone()));
            }
        }
        RoomWsServerMsg::PlayApprovedTrack {
            track,
            tracks,
            play_immediately,
            approved_by_user_id,
        } => {
            let should_apply = match approved_by_user_id.as_deref() {
                Some(approver) => my_uid == Some(approver),
                None => is_host,
            };
            if should_apply {
                let key = track.provider_key();
                if !locally_approved_tracks.remove(&key) {
                    let approved: Vec<TrackRef> = if !tracks.is_empty() {
                        tracks
                            .into_iter()
                            .filter(|t| !is_local_or_file_track(t))
                            .collect()
                    } else if !is_local_or_file_track(&track) {
                        vec![track]
                    } else {
                        Vec::new()
                    };
                    if !approved.is_empty() {
                        fx.play_for_host = Some((approved, play_immediately));
                    }
                }
            }
        }
        RoomWsServerMsg::RoomClosed {
            room_id: closed_id,
            reason,
        } => {
            if closed_id == room_id {
                *room_slot = None;
                fx.closed_room = Some((closed_id, reason));
            }
        }
        RoomWsServerMsg::Kicked {
            room_id: kicked_id,
            reason,
        } => {
            if kicked_id == room_id {
                *room_slot = None;
                fx.kicked_from_room = Some((kicked_id, reason));
            }
        }
        RoomWsServerMsg::Error { detail } => {
            fx.emit_room_error = Some(detail);
        }
        RoomWsServerMsg::Unknown => {}
    }

    fx
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use crate::model::PlaybackCapability;

    fn sample_track(provider: ProviderKind, url_str: &str) -> TrackRef {
        TrackRef {
            provider,
            id: "t1".into(),
            title: "T".into(),
            artists: vec!["A".into()],
            duration_ms: Some(1000),
            artwork_url: None,
            web_url: url::Url::parse(url_str).unwrap(),
            capability: PlaybackCapability::Full,
            genres: Vec::new(),
            explicit: false,
            drm: false,
            isrc: None,
            origin: crate::model::TrackOrigin::Original,
            album_url: None,
            album_title: None,
            artist_ids: Vec::new(),
            play_count: None,
        }
    }

    #[test]
    fn local_and_file_tracks_are_stripped_from_community_user() {
        let mut user = CommunityUser {
            id: "u1".into(),
            username: "alice".into(),
            current_track: Some(sample_track(ProviderKind::Local, "file:///C:/music/a.mp3")),
            ..CommunityUser::default()
        };
        sanitize_community_user(&mut user);
        assert!(user.current_track.is_none());

        let mut remote_user = CommunityUser {
            id: "u2".into(),
            username: "bob".into(),
            current_track: Some(sample_track(
                ProviderKind::Deezer,
                "https://www.deezer.com/track/1",
            )),
            ..CommunityUser::default()
        };
        sanitize_community_user(&mut remote_user);
        assert!(remote_user.current_track.is_some());
    }

    #[test]
    fn b5_sanitize_room_playback_remaps_queue_index_and_strips_suggestion_tracks() {
        let local = sample_track(ProviderKind::Local, "file:///C:/music/a.mp3");
        let remote1 = sample_track(ProviderKind::Deezer, "https://www.deezer.com/track/1");
        let remote2 = sample_track(ProviderKind::Deezer, "https://www.deezer.com/track/2");

        let mut pb = RoomPlaybackState {
            track: Some(remote2.clone()),
            is_playing: true,
            anchor_pos_ms: 0,
            anchor_server_ts_ms: 0,
            seq: 1,
            queue: vec![local.clone(), remote1.clone(), remote2.clone()],
            queue_index: Some(2),
            controller_user_id: None,
        };
        sanitize_room_playback(&mut pb);
        assert_eq!(pb.queue.len(), 2);
        assert_eq!(
            pb.queue_index,
            Some(1),
            "queue_index must shift accurately when preceding local tracks are stripped"
        );

        let mut detail = RoomDetail {
            summary: RoomSummary {
                id: "r1".into(),
                code: "ABC123".into(),
                title: "Room".into(),
                owner: CommunityUser::default(),
                is_private: false,
                max_members: 5,
                member_count: 1,
                members_preview: Vec::new(),
                current_track: None,
                created_at_ms: 0,
            },
            members: Vec::new(),
            playback: pb,
            messages: vec![crate::protocol::RoomChatMessage {
                id: "m1".into(),
                room_id: "r1".into(),
                user: None,
                kind: "suggestion".into(),
                text: "album".into(),
                suggestion: Some(crate::protocol::RoomTrackSuggestion {
                    id: "s1".into(),
                    room_id: "r1".into(),
                    track: remote1.clone(),
                    tracks: vec![local.clone(), remote2.clone()],
                    collection_title: Some("Album".into()),
                    suggested_by: CommunityUser::default(),
                    status: "pending".into(),
                    created_at_ms: 0,
                }),
                created_at_ms: 0,
            }],
            suggestions: Vec::new(),
        };
        sanitize_room_detail(&mut detail);
        let msg_tracks = &detail.messages[0].suggestion.as_ref().unwrap().tracks;
        assert_eq!(msg_tracks.len(), 1);
        assert_eq!(msg_tracks[0].provider, ProviderKind::Deezer);
    }

    #[test]
    fn b6_reduce_room_ws_event_covers_chat_cap_cohost_and_close() {
        let host = CommunityUser {
            id: "host".into(),
            username: "host".into(),
            ..CommunityUser::default()
        };
        let guest = CommunityUser {
            id: "guest".into(),
            username: "guest".into(),
            ..CommunityUser::default()
        };
        let mut room_slot: Option<RoomDetail> = Some(RoomDetail {
            summary: RoomSummary {
                id: "r1".into(),
                code: "CODE".into(),
                title: "Test Room".into(),
                owner: host.clone(),
                is_private: false,
                max_members: 10,
                member_count: 2,
                members_preview: vec![host.clone(), guest.clone()],
                current_track: None,
                created_at_ms: 0,
            },
            members: vec![
                crate::protocol::RoomMemberInfo {
                    user: host.clone(),
                    role: "host".into(),
                    joined_at_ms: 0,
                },
                crate::protocol::RoomMemberInfo {
                    user: guest.clone(),
                    role: "guest".into(),
                    joined_at_ms: 0,
                },
            ],
            playback: RoomPlaybackState::default(),
            messages: Vec::new(),
            suggestions: Vec::new(),
        });
        let mut best_rtt = None;
        let mut clock_offset = 0i64;
        let mut locally_approved = HashSet::new();

        // 1. Chat dedup + local suggestion strip + 150-message cap
        let local = sample_track(ProviderKind::Local, "file:///C:/a.mp3");
        for idx in 0..155 {
            let msg = crate::protocol::RoomChatMessage {
                id: format!("m-{idx}"),
                room_id: "r1".into(),
                user: Some(guest.clone()),
                kind: "chat".into(),
                text: format!("hi {idx}"),
                suggestion: if idx == 0 {
                    Some(crate::protocol::RoomTrackSuggestion {
                        id: "s-local".into(),
                        room_id: "r1".into(),
                        track: local.clone(),
                        tracks: vec![local.clone()],
                        collection_title: None,
                        suggested_by: guest.clone(),
                        status: "pending".into(),
                        created_at_ms: 0,
                    })
                } else {
                    None
                },
                created_at_ms: idx,
            };
            let fx = reduce_room_ws_event(
                &mut room_slot,
                &mut best_rtt,
                &mut clock_offset,
                &mut locally_approved,
                Some("guest"),
                "r1",
                1000,
                RoomWsServerMsg::ChatMessage { message: msg },
            );
            if idx == 0 {
                assert!(fx.emit_room_chat.unwrap().suggestion.is_none());
            }
        }
        assert_eq!(room_slot.as_ref().unwrap().messages.len(), 150);
        // Duplicate message id is ignored in room.messages
        let dup_msg = room_slot.as_ref().unwrap().messages[0].clone();
        reduce_room_ws_event(
            &mut room_slot,
            &mut best_rtt,
            &mut clock_offset,
            &mut locally_approved,
            Some("guest"),
            "r1",
            1000,
            RoomWsServerMsg::ChatMessage { message: dup_msg },
        );
        assert_eq!(room_slot.as_ref().unwrap().messages.len(), 150);

        // 2. Promotion to co_host triggers baseline sync & suppression
        let fx_promote = reduce_room_ws_event(
            &mut room_slot,
            &mut best_rtt,
            &mut clock_offset,
            &mut locally_approved,
            Some("guest"),
            "r1",
            1000,
            RoomWsServerMsg::MembersUpdated {
                members: vec![
                    crate::protocol::RoomMemberInfo {
                        user: host.clone(),
                        role: "host".into(),
                        joined_at_ms: 0,
                    },
                    crate::protocol::RoomMemberInfo {
                        user: guest.clone(),
                        role: "co_host".into(),
                        joined_at_ms: 0,
                    },
                ],
                member_count: 2,
            },
        );
        assert!(fx_promote.became_controller_baseline.is_some());
        assert_eq!(fx_promote.suppress_host_sync_ms, Some(1400));
        assert!(fx_promote.sync_remote_playback.is_some());

        // 3. RoomClosed clears room_slot and returns closed_room effect
        let fx_close = reduce_room_ws_event(
            &mut room_slot,
            &mut best_rtt,
            &mut clock_offset,
            &mut locally_approved,
            Some("guest"),
            "r1",
            1000,
            RoomWsServerMsg::RoomClosed {
                room_id: "r1".into(),
                reason: "host_left".into(),
            },
        );
        assert!(room_slot.is_none());
        assert_eq!(
            fx_close.closed_room,
            Some(("r1".to_string(), "host_left".to_string()))
        );
    }

    #[test]
    fn c1_is_local_or_file_track_blocks_file_album_url() {
        let mut track = TrackRef {
            provider: crate::model::ProviderKind::Spotify,
            id: "sp1".into(),
            title: "Safe".into(),
            artists: vec!["Artist".into()],
            duration_ms: Some(180_000),
            artwork_url: None,
            web_url: url::Url::parse("https://open.spotify.com/track/sp1").unwrap(),
            capability: crate::model::PlaybackCapability::Full,
            genres: vec![],
            explicit: false,
            drm: false,
            isrc: None,
            origin: crate::model::TrackOrigin::Original,
            album_url: Some(url::Url::parse("https://open.spotify.com/album/alb1").unwrap()),
            album_title: None,
            artist_ids: Vec::new(),
            play_count: None,
        };
        assert!(!is_local_or_file_track(&track));

        track.album_url = Some(url::Url::parse("file:///C:/Users/secret/album").unwrap());
        assert!(is_local_or_file_track(&track));

        track.album_url = Some(url::Url::parse("file:///etc/passwd").unwrap());
        assert!(is_local_or_file_track(&track));
    }
}
