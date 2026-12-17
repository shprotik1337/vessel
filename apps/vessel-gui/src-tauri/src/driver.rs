use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use vessel_core::{
    app::{App, PlaybackStatus, PlayerState},
    config::{AppConfig, AppPaths},
    model::{Playlist, TrackRef},
    provider::ProviderRegistry,
    runtime::Runtime,
    secrets::SecretStore,
    storage::{HistoryEntry, Storage},
    user::UserManager,
};

use crate::{commands, community, discord_rpc};

pub struct GuiCore {
    pub app: App,
    pub runtime: Runtime,
    pub config: AppConfig,
    pub paths: AppPaths,
    pub storage: Storage,
    pub users: UserManager,
    pub needs_user_selection: bool,
    pub account_state: vessel_core::user::AccountState,
    pub server_offline: bool,
    pub migration_pending: bool,
    pub last_state_hash: u64,
    pub last_progress_at: Instant,
    /// Кэшированная история воспроизведения (версия в `Storage` + последние 100 записей).
    pub cached_history: Mutex<(u64, Vec<HistoryEntry>)>,
}

#[derive(Serialize, Clone)]
pub struct ImageProxyConfig {
    pub server_url: String,
    pub routed_providers: Vec<String>,
}

/// Полное состояние приложения, которое фронтенд читает напрямую по запросу.
#[derive(Serialize, Clone)]
pub struct FullState {
    pub player: PlayerState,
    pub queue: Vec<TrackRef>,
    pub queue_index: Option<usize>,
    pub now_playing: Option<TrackRef>,
    pub library: Vec<TrackRef>,
    pub playlists: Vec<Playlist>,
    pub history: Vec<HistoryEntry>,
    pub providers: Vec<ProviderStatus>,
    pub volume_percent: u8,
    pub soundcloud_enabled: bool,
    pub yandex_enabled: bool,
    pub deezer_enabled: bool,
    pub spotify_enabled: bool,
    pub youtube_music_enabled: bool,
    pub vk_music_enabled: bool,
    pub status_message: String,
    pub user_profile: Option<vessel_core::user::UserProfile>,
    pub account_state: vessel_core::user::AccountState,
    pub server_offline: bool,
    pub needs_user_selection: bool,
    pub language: String,
    pub wave_source: String,
    pub image_proxy: Option<ImageProxyConfig>,
    pub discord_rpc: bool,
}

#[derive(Serialize, Clone)]
pub struct ProviderStatus {
    pub kind: String,
    pub label: String,
    pub connected: bool,
    pub has_credentials: bool,
    pub enabled: bool,
    /// true, если сервис работает через проверенный публичный гостевой доступ сервера
    /// (активно только для онлайн-аккаунтов Vessel при отсутствии личных ключей).
    pub guest: bool,
    /// "local" или "server:<название>" — где реально исполняется провайдер.
    pub origin: String,
}

#[derive(Serialize, Clone)]
pub struct SearchOutcome {
    pub tracks: Vec<TrackRef>,
    pub failures: Vec<String>,
}

#[derive(Serialize, Clone)]
pub struct ProgressPayload {
    pub status: PlaybackStatus,
    pub position_ms: u64,
    pub buffered_ms: u64,
    pub duration_ms: u64,
}

fn state_hash(core: &GuiCore) -> u64 {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    let app = &core.app;
    format!("{:?}", app.player.status).hash(&mut hasher);
    app.player.volume_percent.hash(&mut hasher);
    app.player.shuffle.hash(&mut hasher);
    format!("{:?}", app.player.repeat).hash(&mut hasher);
    app.player.duration_ms.hash(&mut hasher);
    app.queue_index.hash(&mut hasher);
    app.now_playing
        .as_ref()
        .map(|t| t.provider_key())
        .hash(&mut hasher);
    app.library.len().hash(&mut hasher);
    app.playlists.len().hash(&mut hasher);
    for pl in &app.playlists {
        pl.id.hash(&mut hasher);
        pl.title.hash(&mut hasher);
        pl.description.hash(&mut hasher);
        pl.cover_url.as_ref().map(|u| u.as_str()).hash(&mut hasher);
        pl.is_album.hash(&mut hasher);
        pl.tracks.len().hash(&mut hasher);
    }
    app.status_message.hash(&mut hasher);
    app.soundcloud_enabled.hash(&mut hasher);
    app.yandex_enabled.hash(&mut hasher);
    app.deezer_enabled.hash(&mut hasher);
    app.spotify_enabled.hash(&mut hasher);
    app.youtube_music_enabled.hash(&mut hasher);
    app.vk_music_enabled.hash(&mut hasher);
    app.queue.len().hash(&mut hasher);
    for track in app.queue.iter() {
        track.provider_key().hash(&mut hasher);
    }
    format!("{:?}", core.account_state).hash(&mut hasher);
    core.server_offline.hash(&mut hasher);
    vessel_core::config::active_official_server_index().hash(&mut hasher);
    hasher.finish()
}

pub fn provider_statuses(core: &GuiCore) -> Vec<ProviderStatus> {
    let registry: &ProviderRegistry = &core.runtime.provider_registry();
    let credentials = core.runtime.credential_state().unwrap_or_default();
    let mut statuses = Vec::new();
    let kinds = [
        vessel_core::model::ProviderKind::SoundCloud,
        vessel_core::model::ProviderKind::YandexMusic,
        vessel_core::model::ProviderKind::Deezer,
        vessel_core::model::ProviderKind::Spotify,
        vessel_core::model::ProviderKind::YouTubeMusic,
        vessel_core::model::ProviderKind::VkMusic,
    ];
    for kind in kinds {
        let label = kind.label().to_string();
        let kind_str = match kind {
            vessel_core::model::ProviderKind::SoundCloud => "soundcloud",
            vessel_core::model::ProviderKind::YandexMusic => "yandex",
            vessel_core::model::ProviderKind::Deezer => "deezer",
            vessel_core::model::ProviderKind::Spotify => "spotify",
            vessel_core::model::ProviderKind::YouTubeMusic => "youtube_music",
            vessel_core::model::ProviderKind::VkMusic => "vk_music",
            vessel_core::model::ProviderKind::Local => "local",
        }
        .to_string();
        let enabled = match kind {
            vessel_core::model::ProviderKind::SoundCloud => core.app.soundcloud_enabled,
            vessel_core::model::ProviderKind::YandexMusic => core.app.yandex_enabled,
            vessel_core::model::ProviderKind::Deezer => core.app.deezer_enabled,
            vessel_core::model::ProviderKind::Spotify => core.app.spotify_enabled,
            vessel_core::model::ProviderKind::YouTubeMusic => core.app.youtube_music_enabled,
            vessel_core::model::ProviderKind::VkMusic => core.app.vk_music_enabled,
            vessel_core::model::ProviderKind::Local => true,
        };
        let has_credentials = match kind {
            vessel_core::model::ProviderKind::SoundCloud => credentials.soundcloud,
            vessel_core::model::ProviderKind::YandexMusic => credentials.yandex,
            vessel_core::model::ProviderKind::Deezer => credentials.deezer,
            vessel_core::model::ProviderKind::Spotify => credentials.spotify,
            vessel_core::model::ProviderKind::YouTubeMusic => credentials.youtube,
            vessel_core::model::ProviderKind::VkMusic => false,
            vessel_core::model::ProviderKind::Local => true,
        };
        let registry_has = registry.get(kind).is_some();
        let server_pool_available =
            !core.server_offline && core.account_state.is_authenticated() && registry_has;
        let guest = server_pool_available && !has_credentials;
        let connected = server_pool_available && enabled;
        let origin = if core.server_offline || !registry_has {
            "offline".to_string()
        } else {
            "server:Vessel Server".to_string()
        };
        statuses.push(ProviderStatus {
            kind: kind_str,
            label,
            connected,
            has_credentials,
            enabled,
            guest,
            origin,
        });
    }
    statuses
}

pub fn build_full_state(core: &GuiCore) -> FullState {
    let player = core.app.player.clone();
    let image_proxy = {
        let mut routed_providers = Vec::new();
        let mut active_server_id = None;

        for (provider_segment, target) in &core.config.provider_routing {
            if let Some(server_id) = target.strip_prefix("server:") {
                routed_providers.push(provider_segment.clone());
                if active_server_id.is_none() {
                    active_server_id = Some(server_id.to_string());
                }
            }
        }

        let server = active_server_id.and_then(|server_id| {
            core.config
                .vessel_servers
                .iter()
                .find(|s| s.id == server_id)
        });

        if let Some(server) = server {
            if !routed_providers.is_empty() {
                let is_official = server.id == vessel_core::config::OFFICIAL_SERVER_ID;
                let resolved_url = if is_official {
                    vessel_core::config::resolve_official_server_url(&server.url)
                } else {
                    server.url.trim_end_matches('/').to_string()
                };
                Some(ImageProxyConfig {
                    server_url: resolved_url,
                    routed_providers,
                })
            } else {
                None
            }
        } else {
            None
        }
    };

    let history = {
        let ver = core.storage.history_version();
        let mut cache = core.cached_history.lock().unwrap_or_else(|p| p.into_inner());
        if cache.0 != ver {
            cache.1 = core.storage.recent_history(100).unwrap_or_default();
            cache.0 = ver;
        }
        cache.1.clone()
    };

    FullState {
        player,
        queue: core.app.queue.clone(),
        queue_index: core.app.queue_index,
        now_playing: core.app.now_playing.clone(),
        library: core.app.library.clone(),
        playlists: core.app.playlists.clone(),
        history,
        providers: provider_statuses(core),
        volume_percent: core.app.player.volume_percent,
        soundcloud_enabled: core.app.soundcloud_enabled,
        yandex_enabled: core.app.yandex_enabled,
        deezer_enabled: core.app.deezer_enabled,
        spotify_enabled: core.app.spotify_enabled,
        youtube_music_enabled: core.app.youtube_music_enabled,
        vk_music_enabled: core.app.vk_music_enabled,
        status_message: core.app.status_message.clone(),
        user_profile: core.app.user_profile.clone(),
        account_state: core.account_state.clone(),
        server_offline: core.server_offline,
        needs_user_selection: core.needs_user_selection,
        language: core.config.language.clone(),
        wave_source: core
            .config
            .wave_source
            .clone()
            .unwrap_or_else(|| "favorites".to_string()),
        image_proxy,
        discord_rpc: core.config.discord_rpc,
    }
}

fn emit_state(app: &AppHandle, state: &FullState) {
    let _ = app.emit("state", state);
}

fn emit_progress(app: &AppHandle, core: &GuiCore) {
    let payload = ProgressPayload {
        status: core.app.player.status,
        position_ms: core.app.player.position_ms,
        buffered_ms: core.app.player.buffered_ms,
        duration_ms: core.app.player.duration_ms,
    };
    let _ = app.emit("progress", payload);
}

pub(crate) fn is_probable_network_error(err: &str) -> bool {
    let lower = err.to_ascii_lowercase();
    if lower.contains("401")
        || lower.contains("unauthorized")
        || lower.contains("неавторизован")
        || lower.contains("403")
        || lower.contains("404")
        || lower.contains("400")
    {
        return false;
    }
    lower.contains("недоступен")
        || lower.contains("таймаут")
        || lower.contains("timed out")
        || lower.contains("connect")
        || lower.contains("dns")
        || lower.contains("http 500")
        || lower.contains("http 502")
        || lower.contains("http 503")
        || lower.contains("http 504")
        || lower.contains("error sending request")
        || lower.contains("failed to lookup")
        || lower.contains("ошибка сети")
        || lower.contains("network")
}

fn trigger_offline_probe(core_arc: Arc<Mutex<GuiCore>>) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static LAST_PROBE_SECS: AtomicU64 = AtomicU64::new(0);
    let now_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let prev = LAST_PROBE_SECS.load(Ordering::Relaxed);
    if now_secs < prev.saturating_add(5) {
        return;
    }
    if LAST_PROBE_SECS
        .compare_exchange(prev, now_secs, Ordering::SeqCst, Ordering::Relaxed)
        .is_err()
    {
        return;
    }
    let should_check = {
        let core = core_arc.lock().unwrap_or_else(|p| p.into_inner());
        !core.server_offline
            && matches!(
                core.account_state,
                vessel_core::user::AccountState::Authenticated { .. }
            )
    };
    if !should_check {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let _ = vessel_core::config::resolve_best_official_server_url().await;
        let reachable = match commands::official_client_async().await {
            Ok(client) => client.health_check().await,
            Err(_) => false,
        };
        if !reachable {
            let mut core = core_arc.lock().unwrap_or_else(|p| p.into_inner());
            if matches!(
                core.account_state,
                vessel_core::user::AccountState::Authenticated { .. }
            ) && !core.server_offline
            {
                core.server_offline = true;
                core.last_state_hash = 0;
            }
        }
    });
}

fn discord_rpc_state_hash(msg: &discord_rpc::RpcMessage) -> u64 {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    msg.client_id.hash(&mut hasher);
    msg.enabled.hash(&mut hasher);
    msg.settings.hash(&mut hasher);
    msg.language.hash(&mut hasher);
    format!("{:?}", msg.status).hash(&mut hasher);
    msg.now_playing
        .as_ref()
        .map(|t| (t.provider_key(), &t.title, &t.artists, &t.artwork_url))
        .hash(&mut hasher);
    msg.duration_ms.hash(&mut hasher);
    msg.room
        .as_ref()
        .map(|r| (&r.id, &r.title, r.is_private, r.member_count, r.max_members))
        .hash(&mut hasher);
    hasher.finish()
}

/// Основной цикл: гоняет runtime, персистит состояние, шлёт события.
pub(crate) fn driver_loop(
    core: Arc<Mutex<GuiCore>>,
    community: Arc<community::CommunityManager>,
    app: AppHandle,
) {
    let discord = discord_rpc::DiscordRpcHandle::default();
    let core_arc = Arc::clone(&core);
    let mut last_rpc_hash: u64 = 0;
    let mut last_rpc_sent_at: Option<Instant> = None;
    loop {
        let mut core = match core_arc.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let probable_network_error = drive_runtime(&mut core);
        persist(&mut core);
        let now = Instant::now();
        let hash = state_hash(&core);
        if hash != core.last_state_hash {
            core.last_state_hash = hash;
            let full = build_full_state(&core);
            emit_state(&app, &full);
        }
        if now.duration_since(core.last_progress_at) >= Duration::from_millis(200)
            && core.app.player.status != PlaybackStatus::Stopped
        {
            core.last_progress_at = now;
            emit_progress(&app, &core);
        }

        let mut rpc_msg = discord_rpc::RpcMessage {
            client_id: core.config.discord_rpc_client_id.clone(),
            enabled: core.config.discord_rpc,
            settings: core.config.discord_rpc_settings.clone(),
            language: core.config.language.clone(),
            status: core.app.player.status,
            now_playing: core.app.now_playing.clone(),
            position_ms: core.app.player.position_ms,
            duration_ms: core.app.player.duration_ms,
            room: None,
        };

        drop(core);

        if probable_network_error {
            trigger_offline_probe(Arc::clone(&core_arc));
        }

        let room_rpc = community.current_room_rpc();
        if room_rpc.is_some()
            && (rpc_msg.now_playing.is_none() || rpc_msg.status == PlaybackStatus::Stopped)
        {
            if let Some((track, status, pos_ms, dur_ms)) =
                community.current_room_fallback_playback()
            {
                rpc_msg.now_playing = Some(track);
                rpc_msg.status = status;
                rpc_msg.position_ms = pos_ms;
                rpc_msg.duration_ms = dur_ms;
            }
        }
        rpc_msg.room = room_rpc;

        let rpc_hash = discord_rpc_state_hash(&rpc_msg);
        let now_rpc = Instant::now();
        let should_send_rpc = rpc_hash != last_rpc_hash
            || last_rpc_sent_at.map_or(true, |prev| {
                rpc_msg.status == PlaybackStatus::Playing
                    && now_rpc.duration_since(prev) >= Duration::from_secs(1)
            });
        if should_send_rpc {
            last_rpc_hash = rpc_hash;
            last_rpc_sent_at = Some(now_rpc);
            discord.send_update(rpc_msg);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn drive_runtime(core: &mut GuiCore) -> bool {
    let mut probable_network_error = false;
    loop {
        let mut actions = core.runtime.poll_actions();
        let effects = core.app.take_effects();
        if actions.is_empty() && effects.is_empty() {
            break;
        }
        actions.extend(core.runtime.dispatch(effects));
        core.app.playback_generation = core.runtime.playback_generation();
        for action in actions {
            match &action {
                vessel_core::action::Action::PlaybackFailed(err)
                    if is_probable_network_error(err) =>
                {
                    probable_network_error = true;
                }
                vessel_core::action::Action::SearchFinished {
                    tracks,
                    failures,
                    ..
                } if tracks.is_empty()
                    && failures.iter().any(|f| is_probable_network_error(f)) =>
                {
                    probable_network_error = true;
                }
                _ => {}
            }
            core.app.handle(action);
        }
    }
    probable_network_error
}

fn persist_worker_tx() -> &'static std::sync::mpsc::Sender<Box<dyn FnOnce() + Send + 'static>> {
    static TX: std::sync::OnceLock<std::sync::mpsc::Sender<Box<dyn FnOnce() + Send + 'static>>> =
        std::sync::OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<Box<dyn FnOnce() + Send + 'static>>();
        let _ = std::thread::Builder::new()
            .name("vessel-persist".to_string())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    job();
                }
            });
        tx
    })
}

fn persist(core: &mut GuiCore) {
    let tx = persist_worker_tx();
    if core.app.queue_dirty {
        let storage = core.storage.clone();
        let snapshot = core.app.queue_snapshot();
        core.app.queue_dirty = false;
        let _ = tx.send(Box::new(move || {
            if let Err(error) = storage.save_queue(&snapshot) {
                vessel_core::dlog!("[vessel] save_queue: {error}");
            }
        }));
    }
    if core.app.playlists_dirty {
        let storage = core.storage.clone();
        let playlists = core.app.playlists.clone();
        core.app.playlists_dirty = false;
        let _ = tx.send(Box::new(move || {
            for playlist in &playlists {
                if let Err(error) = storage.save_playlist(playlist) {
                    vessel_core::dlog!("[vessel] save_playlist: {error}");
                }
            }
        }));
    }
    if core.app.config_dirty {
        let mut config = core.config.clone();
        config.volume_percent = core.app.player.volume_percent;
        config.soundcloud_enabled = core.app.soundcloud_enabled;
        config.yandex_enabled = core.app.yandex_enabled;
        config.deezer_enabled = core.app.deezer_enabled;
        config.spotify_enabled = core.app.spotify_enabled;
        config.youtube_music_enabled = core.app.youtube_music_enabled;
        config.vk_music_enabled = core.app.vk_music_enabled;
        config.spotify_playback_source = core.config.spotify_playback_source.clone();
        config.global_hotkeys_enabled = core.app.global_hotkeys_enabled;
        config.hotkeys = core.app.hotkeys.clone();
        config.keybindings_notice_seen = core.app.keybindings_notice_seen;
        let paths = core.paths.clone();
        core.config = config.clone();
        core.app.config_dirty = false;
        let _ = tx.send(Box::new(move || {
            if let Err(error) = config.save(&paths) {
                vessel_core::dlog!("[vessel] save config: {error:#}");
            }
        }));
    }
    if core.app.user_dirty {
        core.users.active_user_mut().profile.touch();
        let user = core.users.active_user().clone();
        core.app.user_dirty = false;
        let _ = tx.send(Box::new(move || {
            if let Err(error) = user.save_profile() {
                vessel_core::dlog!("[vessel] save profile: {error}");
            }
        }));
    }
}

pub(crate) fn load_core(paths: &AppPaths) -> anyhow::Result<GuiCore> {
    let mut config = AppConfig::load(paths)?.normalized();
    vessel_core::provider::cache::set_track_cache_dir(
        config
            .track_cache_dir
            .as_deref()
            .map(str::trim)
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from),
    );
    let secrets = SecretStore::new(paths.secrets_file.clone());
    if let Some(client_id) = config.soundcloud_client_id_override.take() {
        secrets.set(
            vessel_core::secrets::SecretKey::SoundCloudClientIdOverride,
            &client_id,
        )?;
        config.save(paths)?;
    }
    let users_dir = config
        .users_dir_override
        .as_deref()
        .map(str::trim)
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| paths.users_dir());
    let mut users = UserManager::open(
        users_dir,
        config.history_limit,
        Some(paths.database_file.clone()),
    )?;
    if let Some(auto) = config.auto_login_user.clone() {
        if users.user_exists(&auto) {
            users.switch_user(&auto)?;
        }
    }
    let needs_user_selection = config.auto_login_user.is_none() && users.count() > 1;
    let storage = users.storage().clone();
    let mut app = App::load(&storage, &config)?;
    app.user_profile = Some(users.active_user().profile.clone());
    let mut runtime = Runtime::new(&config, &secrets, storage.clone());
    match runtime.credential_state() {
        Ok(credentials) => app.set_credentials(credentials),
        Err(error) => app.status_message = format!("Не удалось проверить ключи: {error}"),
    }
    if let Some(notice) = runtime.take_notices().into_iter().last() {
        app.status_message = notice;
    }

    let official_secret = format!("vessel-server:{}", vessel_core::config::OFFICIAL_SERVER_ID);
    let _ = secrets.remove_named(&official_secret);
    let _ = secrets.remove_named("vessel-server:4ec6d9b3e921694f");

    if vessel_core::config::has_official_servers() {
        tauri::async_runtime::spawn(async {
            vessel_core::config::resolve_best_official_server_url().await;
        });
    }

    let saved_session = secrets.get_named("vessel-user-session").ok().flatten();
    let saved_username = secrets.get_named("vessel-user-username").ok().flatten();
    let saved_id = secrets.get_named("vessel-user-id").ok().flatten();
    let account_state = if saved_session.is_some() {
        if let (Some(username), Some(id)) = (saved_username, saved_id) {
            vessel_core::user::AccountState::Authenticated {
                username,
                user_id: id,
            }
        } else {
            vessel_core::user::AccountState::Restoring
        }
    } else {
        vessel_core::user::AccountState::SignedOut
    };

    Ok(GuiCore {
        app,
        runtime,
        config,
        paths: paths.clone(),
        storage,
        users,
        needs_user_selection,
        account_state,
        server_offline: false,
        migration_pending: false,
        last_state_hash: 0,
        last_progress_at: Instant::now(),
        cached_history: Mutex::new((0, Vec::new())),
    })
}
