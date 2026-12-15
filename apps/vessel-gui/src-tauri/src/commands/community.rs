use std::sync::Arc;

use tauri::{AppHandle, State};
use vessel_core::{
    app::PlaybackStatus,
    model::TrackRef,
    protocol::{
        CommunityOverviewResponse, CommunityUserProfileResponse, CommunityUsersSearchResponse,
        CreateRoomRequest, JoinRoomRequest, RoomChatMessage, RoomDetail, RoomResponse,
        RoomTrackSuggestion, RoomUpdateSettingsRequest, RoomWsClientMsg, SendFriendRequestBody,
    },
};

use super::common::{is_local_or_file_track, lock, CoreState};
use crate::community::{
    CommunityManager, client_with_secrets_from_core, is_room_controller_role,
    sanitize_community_overview, sanitize_community_user_profile, sanitize_room_detail,
};

pub type CommunityState<'a> = State<'a, Arc<CommunityManager>>;

#[tauri::command]
pub async fn community_overview(
    app: AppHandle,
    core: CoreState<'_>,
    community: CommunityState<'_>,
) -> Result<CommunityOverviewResponse, String> {
    let core_arc = Arc::clone(&*core);
    let mgr_arc = Arc::clone(&*community);
    let (client, my_uid) = client_with_secrets_from_core(&core_arc).await?;
    let mut overview = client
        .community_overview()
        .await
        .map_err(|e| e.to_string())?;
    sanitize_community_overview(&mut overview);

    if let (Some(my_room), Some(uid)) = (&overview.my_room, my_uid) {
        mgr_arc.set_active_room(
            my_room.clone(),
            uid,
            crate::community::now_ms(),
            &app,
            &core_arc,
        );
    } else if overview.my_room.is_none() && mgr_arc.current_room().is_some() {
        mgr_arc.clear_room(Some(&app));
    }

    Ok(overview)
}

#[tauri::command]
pub async fn community_friends_search(
    core: CoreState<'_>,
    query: String,
) -> Result<CommunityUsersSearchResponse, String> {
    let (client, _) = client_with_secrets_from_core(&core).await?;
    client
        .community_friends_search(&query)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn community_friends_request(
    core: CoreState<'_>,
    username: Option<String>,
    user_id: Option<String>,
) -> Result<String, String> {
    let (client, _) = client_with_secrets_from_core(&core).await?;
    client
        .community_friends_request(&SendFriendRequestBody { username, user_id })
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn community_friends_accept(
    core: CoreState<'_>,
    user_id: String,
) -> Result<(), String> {
    let (client, _) = client_with_secrets_from_core(&core).await?;
    client
        .community_friends_accept(&user_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn community_friends_remove(
    core: CoreState<'_>,
    user_id: String,
) -> Result<(), String> {
    let (client, _) = client_with_secrets_from_core(&core).await?;
    client
        .community_friends_remove(&user_id)
        .await
        .map_err(|e| e.to_string())
}

#[derive(serde::Serialize)]
pub struct RoomCurrentState {
    pub room: Option<RoomDetail>,
    pub clock_offset_ms: i64,
}

#[tauri::command]
pub async fn community_room_current(
    community: CommunityState<'_>,
) -> Result<RoomCurrentState, String> {
    Ok(RoomCurrentState {
        room: community.current_room(),
        clock_offset_ms: community.clock_offset_ms(),
    })
}

#[tauri::command]
pub async fn community_room_create(
    app: AppHandle,
    core: CoreState<'_>,
    community: CommunityState<'_>,
    title: String,
    max_members: u32,
    is_private: bool,
) -> Result<RoomResponse, String> {
    let core_arc = Arc::clone(&*core);
    let mgr_arc = Arc::clone(&*community);
    let (initial_track, initial_is_playing, initial_pos_ms) = {
        let core_g = lock(&core);
        let tr = core_g
            .app
            .now_playing
            .clone()
            .filter(|t| !is_local_or_file_track(t));
        let playing = matches!(
            core_g.app.player.status,
            PlaybackStatus::Playing | PlaybackStatus::Buffering
        );
        (tr, playing, core_g.app.player.position_ms)
    };

    let (client, my_uid) = client_with_secrets_from_core(&core_arc).await?;
    let uid = my_uid.ok_or_else(|| "Войдите в аккаунт Vessel, чтобы создать комнату".to_string())?;
    let mut resp = client
        .community_room_create(&CreateRoomRequest {
            title,
            max_members: max_members.clamp(2, 5),
            is_private,
            initial_track,
            initial_is_playing,
            initial_pos_ms,
        })
        .await
        .map_err(|e| e.to_string())?;
    sanitize_room_detail(&mut resp.room);

    mgr_arc.set_active_room(
        resp.room.clone(),
        uid,
        resp.server_ts_ms,
        &app,
        &core_arc,
    );
    Ok(resp)
}

#[tauri::command]
pub async fn community_room_join(
    app: AppHandle,
    core: CoreState<'_>,
    community: CommunityState<'_>,
    code: Option<String>,
    room_id: Option<String>,
) -> Result<RoomResponse, String> {
    let core_arc = Arc::clone(&*core);
    let mgr_arc = Arc::clone(&*community);
    let (client, my_uid) = client_with_secrets_from_core(&core_arc).await?;
    let uid = my_uid.ok_or_else(|| "Войдите в аккаунт Vessel, чтобы войти в комнату".to_string())?;
    let mut resp = client
        .community_room_join(&JoinRoomRequest { code, room_id })
        .await
        .map_err(|e| e.to_string())?;
    sanitize_room_detail(&mut resp.room);

    mgr_arc.set_active_room(
        resp.room.clone(),
        uid,
        resp.server_ts_ms,
        &app,
        &core_arc,
    );
    Ok(resp)
}

#[tauri::command]
pub async fn community_room_leave(
    app: AppHandle,
    core: CoreState<'_>,
    community: CommunityState<'_>,
    room_id: String,
) -> Result<(), String> {
    let core_arc = Arc::clone(&*core);
    let mgr_arc = Arc::clone(&*community);
    let is_guest = {
        let room_opt = mgr_arc.current_room();
        let uid = {
            let core_g = lock(&core);
            match &core_g.account_state {
                vessel_core::user::AccountState::Authenticated { user_id, .. } => Some(user_id.clone()),
                _ => None,
            }
        };
        room_opt
            .zip(uid)
            .is_some_and(|(r, id)| r.summary.id == room_id && r.summary.owner.id != id)
    };

    mgr_arc.clear_room(Some(&app));
    if is_guest {
        let mut core_g = lock(&core);
        core_g.app.control_stop();
    }

    let (client, _) = client_with_secrets_from_core(&core_arc).await?;
    client
        .community_room_leave(&room_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn community_room_close(
    app: AppHandle,
    core: CoreState<'_>,
    community: CommunityState<'_>,
    room_id: String,
) -> Result<(), String> {
    let core_arc = Arc::clone(&*core);
    let mgr_arc = Arc::clone(&*community);
    mgr_arc.clear_room(Some(&app));

    let (client, _) = client_with_secrets_from_core(&core_arc).await?;
    client
        .community_room_close(&room_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn community_room_chat(
    core: CoreState<'_>,
    community: CommunityState<'_>,
    room_id: String,
    text: String,
) -> Result<(), String> {
    if community.send_ws(RoomWsClientMsg::ChatSend { text: text.clone() }) {
        return Ok(());
    }
    let (client, _) = client_with_secrets_from_core(&core).await?;
    let _: RoomChatMessage = client
        .community_room_chat(&room_id, &text)
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn community_room_suggest(
    core: CoreState<'_>,
    community: CommunityState<'_>,
    room_id: String,
    track: TrackRef,
    tracks: Option<Vec<TrackRef>>,
    collection_title: Option<String>,
) -> Result<(), String> {
    let clean_tracks: Vec<TrackRef> = tracks
        .unwrap_or_default()
        .into_iter()
        .filter(|tr| !is_local_or_file_track(tr))
        .take(50)
        .collect();
    if is_local_or_file_track(&track) && clean_tracks.is_empty() {
        return Err("Локальные файлы с диска нельзя предложить в комнату".to_string());
    }
    let primary_track = if is_local_or_file_track(&track) {
        clean_tracks
            .first()
            .cloned()
            .ok_or_else(|| "Локальные файлы с диска нельзя предложить в комнату".to_string())?
    } else {
        track
    };
    let clean_title = collection_title
        .map(|s| s.trim().chars().take(120).collect::<String>())
        .filter(|s| !s.is_empty());

    if community.send_ws(RoomWsClientMsg::SuggestTrack {
        track: primary_track.clone(),
        tracks: clean_tracks.clone(),
        collection_title: clean_title.clone(),
    }) {
        return Ok(());
    }
    let (client, _) = client_with_secrets_from_core(&core).await?;
    let _: RoomTrackSuggestion = client
        .community_room_suggest(&room_id, &primary_track, &clean_tracks, clean_title.as_deref())
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn community_room_decide_suggestion(
    core: CoreState<'_>,
    community: CommunityState<'_>,
    room_id: String,
    suggestion_id: String,
    approve: bool,
    play_immediately: bool,
) -> Result<(), String> {
    let mgr_arc = Arc::clone(&*community);
    let my_uid = {
        let core_g = lock(&core);
        match &core_g.account_state {
            vessel_core::user::AccountState::Authenticated { user_id, .. } => {
                Some(user_id.clone())
            }
            _ => None,
        }
    };
    let active_room = mgr_arc.current_room();
    let can_control = active_room
        .as_ref()
        .zip(my_uid.as_deref())
        .is_some_and(|(r, uid)| r.summary.id == room_id && is_room_controller_role(r, uid));
    if !can_control {
        return Err(
            "Только создатель и соведущие комнаты могут одобрять или отклонять предложения"
                .to_string(),
        );
    }

    // Если одобряем — находим трек в текущем снэпшоте комнаты и сразу ставим в очередь ведущего
    if approve {
        if let Some(room) = active_room {
            if let Some(item) = room.suggestions.iter().find(|s| s.id == suggestion_id) {
                if item.status == "pending" {
                    if is_local_or_file_track(&item.track) {
                        return Err(
                            "Локальные файлы не допускаются в предложениях комнаты".to_string(),
                        );
                    }
                    let approved_tracks: Vec<TrackRef> = if !item.tracks.is_empty() {
                        item.tracks
                            .iter()
                            .filter(|t| !is_local_or_file_track(t))
                            .cloned()
                            .collect()
                    } else {
                        vec![item.track.clone()]
                    };
                    if approved_tracks.is_empty() {
                        return Err(
                            "Локальные файлы не допускаются в предложениях комнаты".to_string(),
                        );
                    }
                    mgr_arc.mark_locally_approved(&item.track.provider_key());
                    let mut core_g = lock(&core);
                    if play_immediately {
                        core_g.app.gui_play_tracks(approved_tracks, 0);
                    } else if core_g.app.queue_index.is_some() {
                        // Вставляем сразу после текущего трека с сохранением порядка альбома 1..N
                        for tr in approved_tracks.into_iter().rev() {
                            core_g.app.gui_play_next(tr);
                        }
                    } else {
                        for tr in approved_tracks {
                            core_g.app.gui_add_to_queue(tr);
                        }
                    }
                }
            }
        }
    }

    if mgr_arc.send_ws(RoomWsClientMsg::DecideSuggestion {
        suggestion_id: suggestion_id.clone(),
        approve,
        play_immediately,
    }) {
        return Ok(());
    }

    let (client, _) = client_with_secrets_from_core(&core).await?;
    let _ = client
        .community_room_decide_suggestion(&room_id, &suggestion_id, approve, play_immediately)
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn community_room_kick(
    app: AppHandle,
    core: CoreState<'_>,
    community: CommunityState<'_>,
    room_id: String,
    user_id: String,
) -> Result<RoomResponse, String> {
    let core_arc = Arc::clone(&*core);
    let mgr_arc = Arc::clone(&*community);
    let (client, _) = client_with_secrets_from_core(&core_arc).await?;
    let mut resp = client
        .community_room_kick(&room_id, &user_id)
        .await
        .map_err(|e| e.to_string())?;
    sanitize_room_detail(&mut resp.room);
    mgr_arc.update_room_snapshot(resp.room.clone(), &app);
    Ok(resp)
}

#[tauri::command]
pub async fn community_room_transfer(
    app: AppHandle,
    core: CoreState<'_>,
    community: CommunityState<'_>,
    room_id: String,
    user_id: String,
) -> Result<RoomResponse, String> {
    let core_arc = Arc::clone(&*core);
    let mgr_arc = Arc::clone(&*community);
    let (client, _) = client_with_secrets_from_core(&core_arc).await?;
    let mut resp = client
        .community_room_transfer(&room_id, &user_id)
        .await
        .map_err(|e| e.to_string())?;
    sanitize_room_detail(&mut resp.room);
    mgr_arc.update_room_snapshot(resp.room.clone(), &app);
    Ok(resp)
}

#[tauri::command]
pub async fn community_room_set_role(
    app: AppHandle,
    core: CoreState<'_>,
    community: CommunityState<'_>,
    room_id: String,
    user_id: String,
    role: String,
) -> Result<RoomResponse, String> {
    let core_arc = Arc::clone(&*core);
    let mgr_arc = Arc::clone(&*community);
    let (client, _) = client_with_secrets_from_core(&core_arc).await?;
    let mut resp = client
        .community_room_set_role(&room_id, &user_id, &role)
        .await
        .map_err(|e| e.to_string())?;
    sanitize_room_detail(&mut resp.room);
    mgr_arc.update_room_snapshot(resp.room.clone(), &app);
    Ok(resp)
}

#[tauri::command]
pub async fn community_room_update_settings(
    app: AppHandle,
    core: CoreState<'_>,
    community: CommunityState<'_>,
    room_id: String,
    title: Option<String>,
    max_members: Option<u32>,
    is_private: Option<bool>,
) -> Result<RoomResponse, String> {
    let core_arc = Arc::clone(&*core);
    let mgr_arc = Arc::clone(&*community);
    let (client, _) = client_with_secrets_from_core(&core_arc).await?;
    let mut resp = client
        .community_room_update_settings(
            &room_id,
            &RoomUpdateSettingsRequest {
                title,
                max_members,
                is_private,
            },
        )
        .await
        .map_err(|e| e.to_string())?;
    sanitize_room_detail(&mut resp.room);
    mgr_arc.update_room_snapshot(resp.room.clone(), &app);
    Ok(resp)
}

#[tauri::command]
pub async fn community_user_profile(
    core: CoreState<'_>,
    user_id: String,
    period: Option<String>,
) -> Result<CommunityUserProfileResponse, String> {
    let core_arc = Arc::clone(&*core);
    let (client, _) = client_with_secrets_from_core(&core_arc).await?;
    let mut profile = client
        .community_user_profile(&user_id, period.as_deref())
        .await
        .map_err(|e| e.to_string())?;
    sanitize_community_user_profile(&mut profile);
    Ok(profile)
}
