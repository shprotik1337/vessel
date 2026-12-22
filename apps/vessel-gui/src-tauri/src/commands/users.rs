use super::common::{lock, CoreState};

#[tauri::command]
pub async fn get_user_profile(
    core: CoreState<'_>,
) -> Result<Option<vessel_core::user::UserProfile>, String> {
    let core = lock(&core);
    Ok(core.app.user_profile.clone())
}

#[tauri::command]
pub async fn get_known_users(
    core: CoreState<'_>,
) -> Result<Vec<vessel_core::user::UserProfile>, String> {
    let users_dir = {
        let core = lock(&core);
        core.users.users_dir().to_path_buf()
    };
    tauri::async_runtime::spawn_blocking(move || {
        let dirs = vessel_core::user::UserManager::discover(&users_dir)?;
        let mut profiles = Vec::with_capacity(dirs.len());
        for dir in dirs {
            if let Ok(profile) = vessel_core::user::UserManager::load_profile(&dir) {
                profiles.push(profile);
            }
        }
        Ok::<_, anyhow::Error>(profiles)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

async fn load_profile_data_off_lock(
    storage: vessel_core::storage::Storage,
) -> Result<
    (
        Vec<vessel_core::model::TrackRef>,
        Vec<vessel_core::model::Playlist>,
        vessel_core::storage::QueueSnapshot,
        Vec<vessel_core::model::TrackRef>,
    ),
    String,
> {
    tauri::async_runtime::spawn_blocking(move || {
        let library = storage.library_tracks().map_err(|e| e.to_string())?;
        let playlists = storage.list_playlists().map_err(|e| e.to_string())?;
        let queue = storage.load_queue().map_err(|e| e.to_string())?;
        let home_tracks = storage
            .recent_history(24)
            .unwrap_or_default()
            .into_iter()
            .map(|e| e.track)
            .collect();
        Ok((library, playlists, queue, home_tracks))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn switch_user(core: CoreState<'_>, name: String) -> Result<(), String> {
    // 1. Забираем снапшот текущего профиля под коротким локом и сохраняем через единую
    //    FIFO-очередь `vessel-persist` с проверкой `ACCOUNT_GENERATION` и `playlist_revs`.
    let (prev_gen, prev_storage, prev_queue, prev_playlists_with_rev) = {
        let core = lock(&core);
        if core.account_state.is_authenticated()
            || matches!(core.account_state, vessel_core::user::AccountState::Restoring)
        {
            return Err(
                "Сначала выйдите из онлайн-аккаунта, чтобы переключить локальный профиль"
                    .to_string(),
            );
        }
        let prev_gen = vessel_core::vault_sync::current_account_generation();
        let prev_playlists_with_rev: Vec<(vessel_core::model::Playlist, u64)> = core
            .app
            .playlists
            .iter()
            .cloned()
            .map(|p| {
                let rev = core.storage.next_playlist_rev(p.id);
                (p, rev)
            })
            .collect();
        (
            prev_gen,
            core.storage.clone(),
            core.app.queue_snapshot(),
            prev_playlists_with_rev,
        )
    };

    if let Err(e) = vessel_core::storage::run_persist_job_async(move || {
        if let Err(e) = prev_storage.save_queue_if_gen(prev_gen, &prev_queue) {
            vessel_core::dlog!("[vessel] save_queue on switch: {e}");
        }
        for (playlist, pl_rev) in &prev_playlists_with_rev {
            if let Err(e) = prev_storage.save_playlist_if_gen_rev(prev_gen, playlist, *pl_rev) {
                vessel_core::dlog!("[vessel] save_playlist on switch: {e}");
            }
        }
    })
    .await
    {
        vessel_core::dlog!("[vessel] persist snapshot on switch failed: {e}");
    }

    // 2. Переключаем активный профиль (сначала открываем новый профиль, затем сбрасываем сессию и поколение,
    //    чтобы ошибка переключения не стирала активную in-memory сессию).
    let (switch_gen, new_storage, new_profile) = {
        let mut core = lock(&core);
        if core.account_state.is_authenticated()
            || matches!(core.account_state, vessel_core::user::AccountState::Restoring)
        {
            return Err(
                "Сначала выйдите из онлайн-аккаунта, чтобы переключить локальный профиль"
                    .to_string(),
            );
        }
        core.users.switch_user(&name).map_err(|e| e.to_string())?;
        let switch_gen = vessel_core::vault_sync::next_account_generation();
        core.app.gui_reset_session();
        let stop_effects = core.app.take_effects();
        let _ = core.runtime.dispatch(stop_effects);
        core.runtime.clear_playback_context();
        crate::image_proxy::clear_image_cache();
        let storage = core.users.storage().clone();
        let profile = core.users.active_user().profile.clone();
        core.storage = storage.clone();
        core.runtime.set_storage(storage.clone());
        core.app.user_profile = Some(profile.clone());
        (switch_gen, storage, profile)
    };

    // 3. Загружаем библиотеку/плейлисты/очередь/историю нового профиля в spawn_blocking.
    let (library, playlists, queue, home_tracks) = load_profile_data_off_lock(new_storage).await?;

    let mut core = lock(&core);
    if vessel_core::vault_sync::current_account_generation() != switch_gen
        || core.account_state.is_authenticated()
        || matches!(core.account_state, vessel_core::user::AccountState::Restoring)
    {
        return Ok(());
    }
    core.app.user_profile = Some(new_profile);
    core.app.library = library;
    core.app.playlists = playlists;
    core.app.queue = queue.tracks;
    core.app.unshuffled_queue = None;
    core.app.queue_index = queue.current_index;
    core.app.player.shuffle = queue.shuffle;
    core.app.player.repeat = queue.repeat;
    core.app.now_playing = queue
        .current_index
        .and_then(|i| core.app.queue.get(i).cloned());
    core.app.home_tracks = home_tracks;
    core.invalidate_state();
    Ok(())
}

#[tauri::command]
pub async fn create_user(
    core: CoreState<'_>,
    name: String,
) -> Result<vessel_core::user::UserProfile, String> {
    let mut core = lock(&core);
    if core.account_state.is_authenticated()
        || matches!(core.account_state, vessel_core::user::AccountState::Restoring)
    {
        return Err(
            "Сначала выйдите из онлайн-аккаунта, чтобы создать локальный профиль".to_string(),
        );
    }
    core.users.create_user(&name).map_err(|e| e.to_string())?;
    let _gen = vessel_core::vault_sync::next_account_generation();
    core.app.gui_reset_session();
    let stop_effects = core.app.take_effects();
    let _ = core.runtime.dispatch(stop_effects);
    core.runtime.clear_playback_context();
    crate::image_proxy::clear_image_cache();
    let storage = core.users.storage().clone();
    core.storage = storage.clone();
    core.runtime.set_storage(storage);
    let profile = core.users.active_user().profile.clone();
    core.app.user_profile = Some(profile.clone());
    core.invalidate_state();
    Ok(profile)
}

#[tauri::command]
pub async fn backup_user(core: CoreState<'_>) -> Result<String, String> {
    let active_user = {
        let core = lock(&core);
        core.users.active_user().clone()
    };
    let path = tauri::async_runtime::spawn_blocking(move || active_user.backup())
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().to_string())
}

/// Выбор пользователя при старте. Если remember=true — сохраняет выбор в config
/// (auto_login_user), чтобы больше не спрашивать.
#[tauri::command]
pub async fn select_user(core: CoreState<'_>, name: String, remember: bool) -> Result<(), String> {
    let (switch_gen, new_storage, new_profile) = {
        let mut core = lock(&core);
        if core.account_state.is_authenticated()
            || matches!(core.account_state, vessel_core::user::AccountState::Restoring)
        {
            return Err(
                "Сначала выйдите из онлайн-аккаунта, чтобы переключить локальный профиль"
                    .to_string(),
            );
        }
        core.users.switch_user(&name).map_err(|e| e.to_string())?;
        let switch_gen = vessel_core::vault_sync::next_account_generation();
        core.app.gui_reset_session();
        let stop_effects = core.app.take_effects();
        let _ = core.runtime.dispatch(stop_effects);
        core.runtime.clear_playback_context();
        crate::image_proxy::clear_image_cache();
        let storage = core.users.storage().clone();
        let profile = core.users.active_user().profile.clone();
        core.storage = storage.clone();
        core.runtime.set_storage(storage.clone());
        core.app.user_profile = Some(profile.clone());
        (switch_gen, storage, profile)
    };

    let (library, playlists, queue, home_tracks) = load_profile_data_off_lock(new_storage).await?;

    let mut core = lock(&core);
    if vessel_core::vault_sync::current_account_generation() != switch_gen
        || core.account_state.is_authenticated()
        || matches!(core.account_state, vessel_core::user::AccountState::Restoring)
    {
        return Ok(());
    }
    core.app.user_profile = Some(new_profile);
    core.app.library = library;
    core.app.playlists = playlists;
    core.app.queue = queue.tracks;
    core.app.unshuffled_queue = None;
    core.app.queue_index = queue.current_index;
    core.app.player.shuffle = queue.shuffle;
    core.app.player.repeat = queue.repeat;
    core.app.now_playing = queue
        .current_index
        .and_then(|i| core.app.queue.get(i).cloned());
    core.app.home_tracks = home_tracks;
    if remember {
        core.config.auto_login_user = Some(name);
    } else {
        core.config.auto_login_user = None;
    }
    core.app.config_dirty = true;
    core.needs_user_selection = false;
    core.invalidate_state();
    Ok(())
}

/// Сбрасывает авто-вход: при следующем старте выбор появится снова.
#[tauri::command]
pub async fn clear_auto_login(core: CoreState<'_>) -> Result<(), String> {
    let mut core = lock(&core);
    core.config.auto_login_user = None;
    core.app.config_dirty = true;
    Ok(())
}

/// Возвращает текущий авто-вход (имя пользователя или null).
#[tauri::command]
pub async fn get_auto_login(core: CoreState<'_>) -> Result<Option<String>, String> {
    let core = lock(&core);
    Ok(core.config.auto_login_user.clone())
}

/// Удаляет пользователя (нельзя удалить активного).
#[tauri::command]
pub async fn delete_user(core: CoreState<'_>, name: String) -> Result<(), String> {
    let mut core = lock(&core);
    if core.config.auto_login_user.as_deref() == Some(name.as_str()) {
        core.config.auto_login_user = None;
        core.app.config_dirty = true;
    }
    core.users.delete_user(&name).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_users_dir(core: CoreState<'_>) -> Result<String, String> {
    let dir = lock(&core).users.users_dir().to_path_buf();
    Ok(dir.to_string_lossy().into_owned())
}
