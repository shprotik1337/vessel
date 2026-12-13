use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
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

mod commands;
mod community;
mod discord_rpc;
mod webview_cookies;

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
}

#[derive(Serialize, Clone)]
pub struct ImageProxyConfig {
    pub server_url: String,
    pub token: String,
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
    app.queue.len().hash(&mut hasher);
    for track in app.queue.iter() {
        track.provider_key().hash(&mut hasher);
    }
    format!("{:?}", core.account_state).hash(&mut hasher);
    core.server_offline.hash(&mut hasher);
    vessel_core::config::active_official_server_index().hash(&mut hasher);
    hasher.finish()
}

fn provider_statuses(core: &GuiCore) -> Vec<ProviderStatus> {
    let registry: &ProviderRegistry = &core.runtime.provider_registry();
    let credentials = core.runtime.credential_state().unwrap_or_default();
    let mut statuses = Vec::new();
    let kinds = [
        vessel_core::model::ProviderKind::SoundCloud,
        vessel_core::model::ProviderKind::YandexMusic,
        vessel_core::model::ProviderKind::Deezer,
        vessel_core::model::ProviderKind::Spotify,
        vessel_core::model::ProviderKind::YouTubeMusic,
    ];
    for kind in kinds {
        let label = kind.label().to_string();
        let kind_str = match kind {
            vessel_core::model::ProviderKind::SoundCloud => "soundcloud",
            vessel_core::model::ProviderKind::YandexMusic => "yandex",
            vessel_core::model::ProviderKind::Deezer => "deezer",
            vessel_core::model::ProviderKind::Spotify => "spotify",
            vessel_core::model::ProviderKind::YouTubeMusic => "youtube_music",
            vessel_core::model::ProviderKind::Local => "local",
        }
        .to_string();
        let enabled = match kind {
            vessel_core::model::ProviderKind::SoundCloud => core.app.soundcloud_enabled,
            vessel_core::model::ProviderKind::YandexMusic => core.app.yandex_enabled,
            vessel_core::model::ProviderKind::Deezer => core.app.deezer_enabled,
            vessel_core::model::ProviderKind::Spotify => core.app.spotify_enabled,
            vessel_core::model::ProviderKind::YouTubeMusic => core.app.youtube_music_enabled,
            vessel_core::model::ProviderKind::Local => true,
        };
        let has_credentials = match kind {
            vessel_core::model::ProviderKind::SoundCloud => credentials.soundcloud,
            vessel_core::model::ProviderKind::YandexMusic => credentials.yandex,
            vessel_core::model::ProviderKind::Deezer => credentials.deezer,
            vessel_core::model::ProviderKind::Spotify => credentials.spotify,
            vessel_core::model::ProviderKind::YouTubeMusic => credentials.youtube,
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
        // Проксируем изображения для провайдеров, маршрутизированных на официальный сервер.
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
                // Токен авторизации не передаём во фронтенд (WebView): проксирование обложек
                // выполняет Rust-ядро через `vessel-img://` с актуальным Bearer-токеном.
                Some(ImageProxyConfig {
                    server_url: resolved_url,
                    token: String::new(),
                    routed_providers,
                })
            } else {
                None
            }
        } else {
            None
        }
    };

    FullState {
        player,
        queue: core.app.queue.clone(),
        queue_index: core.app.queue_index,
        now_playing: core.app.now_playing.clone(),
        library: core.app.library.clone(),
        playlists: core.app.playlists.clone(),
        history: core.storage.recent_history(100).unwrap_or_default(),
        providers: provider_statuses(core),
        volume_percent: core.app.player.volume_percent,
        soundcloud_enabled: core.app.soundcloud_enabled,
        yandex_enabled: core.app.yandex_enabled,
        deezer_enabled: core.app.deezer_enabled,
        spotify_enabled: core.app.spotify_enabled,
        youtube_music_enabled: core.app.youtube_music_enabled,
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

#[derive(Serialize, Clone)]
pub struct ProgressPayload {
    pub status: PlaybackStatus,
    pub position_ms: u64,
    pub buffered_ms: u64,
    pub duration_ms: u64,
}

/// Р С›РЎРѓР Р…Р С•Р Р†Р Р…Р С•Р в„– РЎвЂ Р С‘Р С”Р В»: Р С–Р С•Р Р…РЎРЏР ВµРЎвЂљ runtime, Р С—Р ВµРЎР‚РЎРѓР С‘РЎРѓРЎвЂљР С‘РЎвЂљ РЎРѓР С•РЎРѓРЎвЂљР С•РЎРЏР Р…Р С‘Р Вµ, РЎв‚¬Р В»РЎвЂРЎвЂљ РЎРѓР С•Р В±РЎвЂ№РЎвЂљР С‘РЎРЏ.
fn is_probable_network_error(err: &str) -> bool {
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

fn driver_loop(
    core: Arc<Mutex<GuiCore>>,
    community: Arc<community::CommunityManager>,
    app: AppHandle,
) {
    let discord = discord_rpc::DiscordRpcHandle::default();
    let core_arc = Arc::clone(&core);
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

        discord.send_update(rpc_msg);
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

fn load_core(paths: &AppPaths) -> anyhow::Result<GuiCore> {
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
    // Авто-вход или выбор пользователя при старте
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

    // Чистим устаревшие статичные ключи официального сервера (v1.8.0+ использует индивидуальные Bearer-токены).
    let official_secret = format!("vessel-server:{}", vessel_core::config::OFFICIAL_SERVER_ID);
    let _ = secrets.remove_named(&official_secret);
    let _ = secrets.remove_named("vessel-server:4ec6d9b3e921694f");

    // Фоновая проверка доступности серверов (RU / резервный PL/EU, если заданы при сборке)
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
    })
}

#[derive(serde::Serialize)]
pub struct ArtworkData {
    pub mime: String,
    pub base64: String,
}

const MAX_IMAGE_CACHE_BYTES: usize = 64 * 1024 * 1024;
const MAX_IMAGE_ENTRY_BYTES: usize = 5 * 1024 * 1024;

#[derive(Default)]
pub struct ImageCache {
    entries: std::collections::HashMap<String, (String, Vec<u8>, u64)>,
    order: std::collections::VecDeque<(String, u64)>,
    total_bytes: usize,
    seq: u64,
}

impl ImageCache {
    pub fn get(&mut self, key: &str) -> Option<(String, Vec<u8>)> {
        let entry = self.entries.get_mut(key)?;
        self.seq = self.seq.wrapping_add(1);
        entry.2 = self.seq;
        let out = (entry.0.clone(), entry.1.clone());
        self.order.push_back((key.to_string(), self.seq));
        Some(out)
    }

    pub fn insert(&mut self, key: String, mime: String, bytes: Vec<u8>) {
        if bytes.len() > MAX_IMAGE_ENTRY_BYTES || bytes.len() > MAX_IMAGE_CACHE_BYTES {
            return;
        }
        if let Some((_, old_bytes, _)) = self.entries.remove(&key) {
            self.total_bytes = self.total_bytes.saturating_sub(old_bytes.len());
        }
        while self.total_bytes.saturating_add(bytes.len()) > MAX_IMAGE_CACHE_BYTES {
            let Some((old_key, old_seq)) = self.order.pop_front() else {
                break;
            };
            if self
                .entries
                .get(&old_key)
                .is_some_and(|(_, _, seq)| *seq == old_seq)
            {
                if let Some((_, removed_bytes, _)) = self.entries.remove(&old_key) {
                    self.total_bytes = self.total_bytes.saturating_sub(removed_bytes.len());
                }
            }
        }
        self.seq = self.seq.wrapping_add(1);
        let new_seq = self.seq;
        self.total_bytes = self.total_bytes.saturating_add(bytes.len());
        self.entries.insert(key.clone(), (mime, bytes, new_seq));
        self.order.push_back((key, new_seq));
    }

    #[cfg(test)]
    fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.entries.len()
    }
}

pub static IMAGE_CACHE: std::sync::OnceLock<std::sync::Mutex<ImageCache>> =
    std::sync::OnceLock::new();

pub fn get_image_cache() -> &'static std::sync::Mutex<ImageCache> {
    IMAGE_CACHE.get_or_init(|| std::sync::Mutex::new(ImageCache::default()))
}

fn host_matches_domain(host: &str, domain: &str) -> bool {
    host == domain || host.ends_with(&format!(".{domain}"))
}

pub fn detect_image_provider_segment(url: &str) -> Option<&'static str> {
    let parsed = url::Url::parse(url.trim()).ok()?;
    if parsed.scheme() != "https" {
        return None;
    }
    let host = parsed.host_str()?.trim_end_matches('.').to_ascii_lowercase();
    if host_matches_domain(&host, "scdn.co") || host_matches_domain(&host, "spotifycdn.com") {
        Some("spotify")
    } else if host_matches_domain(&host, "dzcdn.net") || host_matches_domain(&host, "deezer.com") {
        Some("deezer")
    } else if host_matches_domain(&host, "googleusercontent.com")
        || host_matches_domain(&host, "ytimg.com")
        || host_matches_domain(&host, "ggpht.com")
    {
        Some("youtube_music")
    } else if host_matches_domain(&host, "sndcdn.com") || host_matches_domain(&host, "soundcloud.com") {
        Some("soundcloud")
    } else if host_matches_domain(&host, "yandex.net") || host_matches_domain(&host, "yandex.ru") {
        Some("yandex_music")
    } else {
        None
    }
}

fn resolve_official_image_proxy_url() -> String {
    let mut server_url = vessel_core::config::active_official_server_url().to_string();
    if server_url.is_empty() {
        if let Ok(paths) = vessel_core::config::AppPaths::discover() {
            if let Ok(cfg) = vessel_core::config::AppConfig::load(&paths) {
                if let Some(server) = cfg
                    .vessel_servers
                    .into_iter()
                    .find(|s| s.id == vessel_core::config::OFFICIAL_SERVER_ID)
                {
                    server_url =
                        vessel_core::config::normalize_server_url(&server.url).to_string();
                }
            }
        }
    }
    server_url
}

async fn fetch_image_via_official_proxy(
    target_url: &str,
) -> vessel_core::provider::download::ProxyImageFetch {
    use vessel_core::provider::download::ProxyImageFetch;
    let server_url = resolve_official_image_proxy_url();
    if server_url.is_empty() {
        return ProxyImageFetch::Unavailable;
    }
    let Ok(client) = vessel_core::provider::remote::ServerClient::official(&server_url, "") else {
        return ProxyImageFetch::Unavailable;
    };
    let Ok((bearer, _)) = client.resolve_active_bearer(None).await else {
        return ProxyImageFetch::Unavailable;
    };
    vessel_core::provider::download::fetch_image_via_official_proxy_status(
        target_url,
        &server_url,
        &bearer,
    )
    .await
}

enum DirectImageFetch {
    Ok(Vec<u8>),
    BlockedSsrf,
    NetworkFailed,
}

async fn fetch_image_direct(target_url: &str) -> DirectImageFetch {
    let client = vessel_core::provider::download::shared_image_direct_client();
    let Ok(mut current_url) =
        vessel_core::config::validate_public_url(target_url, true, false).await
    else {
        return DirectImageFetch::BlockedSsrf;
    };
    for _ in 0..=3 {
        let Ok(resp) = client
            .get(current_url.clone())
            .header(
                "User-Agent",
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:140.0) Gecko/20100101 Firefox/140.0",
            )
            .timeout(std::time::Duration::from_secs(6))
            .send()
            .await
        else {
            return DirectImageFetch::NetworkFailed;
        };
        if resp.status().is_redirection() {
            let Some(loc) = resp.headers().get("location").and_then(|v| v.to_str().ok()) else {
                return DirectImageFetch::NetworkFailed;
            };
            let Ok(next) = current_url.join(loc) else {
                return DirectImageFetch::BlockedSsrf;
            };
            let Ok(valid_next) =
                vessel_core::config::validate_public_url(next.as_str(), true, false).await
            else {
                return DirectImageFetch::BlockedSsrf;
            };
            current_url = valid_next;
            continue;
        }
        if !resp.status().is_success() {
            return DirectImageFetch::NetworkFailed;
        }
        let Some(bytes) = vessel_core::provider::download::read_response_bytes_capped(
            resp,
            vessel_core::provider::download::MAX_IMAGE_BYTES,
        )
        .await
        else {
            return DirectImageFetch::NetworkFailed;
        };
        return DirectImageFetch::Ok(bytes);
    }
    DirectImageFetch::NetworkFailed
}

fn is_image_server_routed(_core: &GuiCore, url: &str) -> bool {
    detect_image_provider_segment(url).is_some()
}

pub async fn fetch_image_bytes(
    target_url: &str,
    is_server_routed: bool,
    allow_streaming_network: bool,
) -> Option<(String, Vec<u8>)> {
    let cache = get_image_cache();
    if let Ok(mut guard) = cache.lock() {
        if let Some(entry) = guard.get(target_url) {
            return Some(entry);
        }
    }

    if is_server_routed && !allow_streaming_network {
        return None;
    }

    // Первичная проверка схемы (строго https://) и публичности URL до обращения к серверному прокси
    if vessel_core::config::validate_public_url(target_url, true, false)
        .await
        .is_err()
    {
        vessel_core::dlog!("[image] blocked unsafe/non-https image URL: {}", target_url);
        return None;
    }

    let raw_bytes_opt: Option<Vec<u8>> = if !is_server_routed {
        vessel_core::dlog!("[image] local direct fetch for {}", target_url);
        match fetch_image_direct(target_url).await {
            DirectImageFetch::Ok(bytes) => Some(bytes),
            DirectImageFetch::BlockedSsrf => None,
            DirectImageFetch::NetworkFailed => {
                vessel_core::dlog!(
                    "[image] direct fetch failed, trying server proxy fallback for {}",
                    target_url
                );
                match fetch_image_via_official_proxy(target_url).await {
                    vessel_core::provider::download::ProxyImageFetch::Ok(_, b) => Some(b),
                    _ => None,
                }
            }
        }
    } else {
        vessel_core::dlog!("[image] server routed proxy fetch for {}", target_url);
        match fetch_image_via_official_proxy(target_url).await {
            vessel_core::provider::download::ProxyImageFetch::Ok(_, b) => Some(b),
            vessel_core::provider::download::ProxyImageFetch::Forbidden => {
                // Сервер явно запретил хост (400/403) — прямой фолбэк СТРОГО ЗАПРЕЩЁН,
                // чтобы не раскрывать IP пользователя стороннему трекеру.
                vessel_core::dlog!(
                    "[image] server proxy rejected untrusted host (403), blocking direct fallback for {}",
                    target_url
                );
                None
            }
            vessel_core::provider::download::ProxyImageFetch::Unavailable => {
                if detect_image_provider_segment(target_url).is_some() {
                    // В server-only режиме обложки стриминг-провайдеров НИКОГДА не идут напрямую на CDN.
                    vessel_core::dlog!(
                        "[image] server proxy unavailable, blocking direct CDN fallback for {}",
                        target_url
                    );
                    None
                } else {
                    vessel_core::dlog!(
                        "[image] server proxy unavailable, fallback to direct fetch for {}",
                        target_url
                    );
                    match fetch_image_direct(target_url).await {
                        DirectImageFetch::Ok(bytes) => Some(bytes),
                        _ => None,
                    }
                }
            }
        }
    };

    if let Some(bytes_vec) = raw_bytes_opt {
        // Строго определяем растровый формат по магическим байтам (отклоняем HTML/SVG/скрипты!)
        let Some(safe_mime) = commands::common::detect_safe_raster_mime(&bytes_vec) else {
            vessel_core::dlog!(
                "[image] rejected non-raster payload ({} bytes) from {}",
                bytes_vec.len(),
                target_url
            );
            return None;
        };
        let content_type = safe_mime.to_string();
        if let Ok(mut guard) = cache.lock() {
            guard.insert(
                target_url.to_string(),
                content_type.clone(),
                bytes_vec.clone(),
            );
        }
        return Some((content_type, bytes_vec));
    }

    None
}

#[tauri::command]
async fn get_artwork_data(
    state: State<'_, Arc<Mutex<GuiCore>>>,
    url: String,
) -> Result<ArtworkData, String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err("Пустой URL".to_string());
    }

    let clean_url = if let Some(stripped) = trimmed.strip_prefix("http://vessel-img.localhost/?url=") {
        url::form_urlencoded::parse(format!("url={stripped}").as_bytes())
            .find(|(k, _)| k == "url")
            .map(|(_, v)| v.into_owned())
            .unwrap_or_else(|| stripped.to_string())
    } else if let Some(stripped) = trimmed.strip_prefix("vessel-img://?url=") {
        url::form_urlencoded::parse(format!("url={stripped}").as_bytes())
            .find(|(k, _)| k == "url")
            .map(|(_, v)| v.into_owned())
            .unwrap_or_else(|| stripped.to_string())
    } else {
        trimmed.to_string()
    };

    let (is_server_routed, allow_streaming_network) = state
        .lock()
        .map(|core_guard| {
            (
                is_image_server_routed(&core_guard, &clean_url),
                core_guard.account_state.is_authenticated() && !core_guard.server_offline,
            )
        })
        .unwrap_or((false, false));

    if let Some((mime, bytes)) =
        fetch_image_bytes(&clean_url, is_server_routed, allow_streaming_network).await
    {
        use base64::Engine;
        let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
        Ok(ArtworkData {
            mime,
            base64: b64,
        })
    } else {
        Err("Не удалось загрузить обложку".to_string())
    }
}

#[tauri::command]
async fn get_state(state: State<'_, Arc<Mutex<GuiCore>>>) -> Result<FullState, String> {
    let core = state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    Ok(build_full_state(&core))
}
pub(crate) fn is_allowed_ipc_window(label: &str) -> bool {
    label == "main"
}

fn guard_ipc<R: tauri::Runtime, F>(
    handler: F,
) -> impl Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static
where
    F: Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static,
{
    move |invoke| {
        if !is_allowed_ipc_window(invoke.message.webview_ref().label()) {
            invoke
                .resolver
                .reject("Доступ к командам приложения разрешён только главному окну");
            return true;
        }
        handler(invoke)
    }
}

fn allowed_vessel_img_origin(req: &tauri::http::Request<Vec<u8>>) -> Option<&'static str> {
    let origin = req.headers().get("origin")?.to_str().ok()?.trim();
    match origin {
        "http://tauri.localhost" => Some("http://tauri.localhost"),
        "https://tauri.localhost" => Some("https://tauri.localhost"),
        "tauri://localhost" => Some("tauri://localhost"),
        #[cfg(debug_assertions)]
        "http://localhost:1420" => Some("http://localhost:1420"),
        #[cfg(debug_assertions)]
        "http://127.0.0.1:1420" => Some("http://127.0.0.1:1420"),
        _ => None,
    }
}

fn attach_vessel_img_cors(
    mut response: tauri::http::Response<Vec<u8>>,
    origin: Option<&'static str>,
) -> tauri::http::Response<Vec<u8>> {
    if let Some(allowed) = origin {
        response.headers_mut().insert(
            tauri::http::header::ACCESS_CONTROL_ALLOW_ORIGIN,
            tauri::http::HeaderValue::from_static(allowed),
        );
        response.headers_mut().insert(
            tauri::http::header::VARY,
            tauri::http::HeaderValue::from_static("Origin"),
        );
    }
    response
}

pub fn run() -> anyhow::Result<()> {
    let paths = AppPaths::discover().expect("Р Р…Р Вµ РЎС“Р Т‘Р В°Р В»Р С•РЎРѓРЎРЉ Р Р…Р В°Р в„–РЎвЂљР С‘ Р С—РЎС“РЎвЂљР С‘ Р С—РЎР‚Р С‘Р В»Р С•Р В¶Р ВµР Р…Р С‘РЎРЏ");
    paths
        .ensure()
        .expect("Р Р…Р Вµ РЎС“Р Т‘Р В°Р В»Р С•РЎРѓРЎРЉ РЎРѓР С•Р В·Р Т‘Р В°РЎвЂљРЎРЉ Р С”Р В°РЎвЂљР В°Р В»Р С•Р С–Р С‘ Р С—РЎР‚Р С‘Р В»Р С•Р В¶Р ВµР Р…Р С‘РЎРЏ");

    // Р РЋРЎвЂљР В°РЎР‚РЎвЂљР С•Р Р†Р В°РЎРЏ Р С•РЎвЂЎР С‘РЎРѓРЎвЂљР С”Р В° Р С”РЎРЊРЎв‚¬Р ВµР в„–: Р Р†РЎР‚Р ВµР СР ВµР Р…Р Р…РЎвЂ№Р в„– playback-Р С”РЎРЊРЎв‚¬ (Deezer/Spotify)
    // РЎС“Р Т‘Р В°Р В»РЎРЏР ВµРЎвЂљРЎРѓРЎРЏ РЎвЂ Р ВµР В»Р С‘Р С”Р С•Р С (legacy-РЎвЂћР В°Р в„–Р В»РЎвЂ№, Р С•РЎР‚РЎвЂћР В°Р Р…РЎвЂ№, .part), Р Р† offline-Р С”РЎРЊРЎв‚¬Р Вµ
    // Р Р†РЎвЂ№РЎвЂЎР С‘РЎвЂ°Р В°РЎР‹РЎвЂљРЎРѓРЎРЏ РЎвЂљР С•Р В»РЎРЉР С”Р С• .part Р С‘ Р Р…РЎС“Р В»Р ВµР Р†РЎвЂ№Р Вµ РЎвЂћР В°Р в„–Р В»РЎвЂ№. Р вЂ™Р В°Р В»Р С‘Р Т‘Р Р…РЎвЂ№Р Вµ offline-Р В·Р В°Р С–РЎР‚РЎС“Р В·Р С”Р С‘
    // (Р’В«Р РЋР С”Р В°РЎвЂЎР В°РЎвЂљРЎРЉ Р Р† Р С”Р ВµРЎв‚¬Р’В») Р Р…Р Вµ РЎвЂљРЎР‚Р С•Р С–Р В°РЎР‹РЎвЂљРЎРѓРЎРЏ.
    let (removed, errors) = vessel_core::provider::cache::cleanup_playback_caches();
    if removed > 0 || errors > 0 {
        vessel_core::dlog!("[cache] startup cleanup: removed={removed} errors={errors}");
    }
    // Стартовая зачистка осиротевших профилей окон входа и устаревших staging-каталогов обновлений
    commands::providers::sweep_orphaned_login_profiles(&paths.cache_dir);
    commands::system::sweep_stale_update_staging_dirs(&paths.cache_dir);

    let core = load_core(&paths).expect("Р Р…Р Вµ РЎС“Р Т‘Р В°Р В»Р С•РЎРѓРЎРЉ Р В·Р В°Р С–РЎР‚РЎС“Р В·Р С‘РЎвЂљРЎРЉ РЎРЏР Т‘РЎР‚Р С•");
    let core = Arc::new(Mutex::new(core));
    let community_mgr = Arc::new(community::CommunityManager::new());
    let core_for_img = Arc::clone(&core);

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .register_asynchronous_uri_scheme_protocol("vessel-img", move |ctx, request, responder| {
            // Протокол vessel-img разрешён СТРОГО главному окну приложения (блокирует доступ из окон логина).
            if !is_allowed_ipc_window(ctx.webview_label()) {
                let forbidden = tauri::http::Response::builder()
                    .status(403)
                    .header("Content-Security-Policy", "default-src 'none'; sandbox")
                    .header("X-Content-Type-Options", "nosniff")
                    .body(Vec::new())
                    .unwrap();
                responder.respond(forbidden);
                return;
            }

            let cache = get_image_cache();
            let cors_origin = allowed_vessel_img_origin(&request);

            if request.method() == "OPTIONS" {
                let response = tauri::http::Response::builder()
                    .status(204)
                    .header("Access-Control-Allow-Methods", "GET, HEAD, OPTIONS")
                    .header("Access-Control-Max-Age", "86400")
                    .body(Vec::new())
                    .unwrap();
                responder.respond(attach_vessel_img_cors(response, cors_origin));
                return;
            }

            let uri = request.uri();
            let query = uri.query().unwrap_or_default().to_string();

            // Поддержка прямого чтения локальных файлов (строго обои внутри data_dir/wallpapers)
            let file_param = url::form_urlencoded::parse(query.as_bytes())
                .find(|(k, _)| k == "file")
                .map(|(_, v)| v.into_owned());

            let mut target_url = url::form_urlencoded::parse(query.as_bytes())
                .find(|(k, _)| k == "url")
                .map(|(_, v)| v.into_owned());

            if let Some(local_path) = file_param.or_else(|| {
                target_url.as_ref().and_then(|u| u.strip_prefix("file://")).map(|s| s.to_string())
            }) {
                tauri::async_runtime::spawn(async move {
                    // Отклоняем UNC/SMB, DeviceNS, ADS, относительные пути и симлинки ДО `canonicalize`
                    let raw_path = std::path::Path::new(&local_path);
                    let safe_precheck = commands::common::is_safe_local_path(raw_path)
                        && raw_path.is_absolute()
                        && std::fs::symlink_metadata(raw_path)
                            .map(|m| {
                                !m.file_type().is_symlink()
                                    && m.is_file()
                                    && m.len() <= vessel_core::provider::download::MAX_IMAGE_BYTES as u64
                            })
                            .unwrap_or(false);
                    if !safe_precheck {
                        let res = tauri::http::Response::builder()
                            .status(403)
                            .header("Content-Security-Policy", "default-src 'none'; sandbox")
                            .header("X-Content-Type-Options", "nosniff")
                            .body(Vec::new())
                            .unwrap();
                        responder.respond(attach_vessel_img_cors(res, cors_origin));
                        return;
                    }
                    // Разрешаем чтение только растровых изображений строго внутри data_dir/wallpapers
                    // (исключает чтение произвольных файлов из data_dir / path traversal).
                    let allowed_root = vessel_core::config::AppPaths::discover()
                        .ok()
                        .and_then(|p| std::fs::canonicalize(p.data_dir.join("wallpapers")).ok());
                    let canon_path = std::fs::canonicalize(raw_path).ok();
                    let is_confined = match (&allowed_root, &canon_path) {
                        (Some(root), Some(target)) => target.starts_with(root) && target.is_file(),
                        _ => false,
                    };
                    if !is_confined {
                        let res = tauri::http::Response::builder()
                            .status(403)
                            .header("Content-Security-Policy", "default-src 'none'; sandbox")
                            .header("X-Content-Type-Options", "nosniff")
                            .body(Vec::new())
                            .unwrap();
                        responder.respond(attach_vessel_img_cors(res, cors_origin));
                        return;
                    }
                    let safe_path = canon_path.unwrap();
                    let ext_mime = safe_path
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(|e| e.to_ascii_lowercase());
                    let Some(mime) = (match ext_mime.as_deref() {
                        Some("png") => Some("image/png"),
                        Some("jpg" | "jpeg" | "jfif") => Some("image/jpeg"),
                        Some("webp") => Some("image/webp"),
                        Some("gif") => Some("image/gif"),
                        Some("avif") => Some("image/avif"),
                        Some("bmp") => Some("image/bmp"),
                        Some("ico") => Some("image/x-icon"),
                        _ => None,
                    }) else {
                        let res = tauri::http::Response::builder()
                            .status(403)
                            .header("Content-Security-Policy", "default-src 'none'; sandbox")
                            .header("X-Content-Type-Options", "nosniff")
                            .body(Vec::new())
                            .unwrap();
                        responder.respond(attach_vessel_img_cors(res, cors_origin));
                        return;
                    };
                    let Ok(meta) = tokio::fs::symlink_metadata(&safe_path).await else {
                        let res = tauri::http::Response::builder()
                            .status(404)
                            .header("Content-Security-Policy", "default-src 'none'; sandbox")
                            .header("X-Content-Type-Options", "nosniff")
                            .body(Vec::new())
                            .unwrap();
                        responder.respond(attach_vessel_img_cors(res, cors_origin));
                        return;
                    };
                    if meta.file_type().is_symlink() || !meta.is_file() {
                        let res = tauri::http::Response::builder()
                            .status(403)
                            .header("Content-Security-Policy", "default-src 'none'; sandbox")
                            .header("X-Content-Type-Options", "nosniff")
                            .body(Vec::new())
                            .unwrap();
                        responder.respond(attach_vessel_img_cors(res, cors_origin));
                        return;
                    }
                    if meta.len() > vessel_core::provider::download::MAX_IMAGE_BYTES as u64 {
                        let res = tauri::http::Response::builder()
                            .status(413)
                            .header("Content-Security-Policy", "default-src 'none'; sandbox")
                            .header("X-Content-Type-Options", "nosniff")
                            .body(Vec::new())
                            .unwrap();
                        responder.respond(attach_vessel_img_cors(res, cors_origin));
                        return;
                    }
                    match tokio::fs::read(&safe_path).await {
                        Ok(bytes) => {
                            if bytes.len() > vessel_core::provider::download::MAX_IMAGE_BYTES {
                                let res = tauri::http::Response::builder()
                                    .status(413)
                                    .header("Content-Security-Policy", "default-src 'none'; sandbox")
                                    .header("X-Content-Type-Options", "nosniff")
                                    .body(Vec::new())
                                    .unwrap();
                                responder.respond(attach_vessel_img_cors(res, cors_origin));
                                return;
                            }
                            let Some(verified_mime) = commands::common::detect_safe_raster_mime(&bytes) else {
                                let res = tauri::http::Response::builder()
                                    .status(415)
                                    .header("Content-Security-Policy", "default-src 'none'; sandbox")
                                    .header("X-Content-Type-Options", "nosniff")
                                    .body(Vec::new())
                                    .unwrap();
                                responder.respond(attach_vessel_img_cors(res, cors_origin));
                                return;
                            };
                            let _ = mime;
                            let response = tauri::http::Response::builder()
                                .status(200)
                                .header("Content-Type", verified_mime)
                                .header("Content-Length", bytes.len().to_string())
                                .header("X-Content-Type-Options", "nosniff")
                                .header("Content-Security-Policy", "default-src 'none'; sandbox")
                                .header("Content-Disposition", "inline")
                                .header("Cache-Control", "public, max-age=86400")
                                .body(bytes)
                                .unwrap();
                            responder.respond(attach_vessel_img_cors(response, cors_origin));
                        }
                        Err(err) => {
                            vessel_core::dlog!("[vessel-img] cannot read local file {}: {err}", safe_path.display());
                            let res = tauri::http::Response::builder()
                                .status(404)
                                .header("Content-Security-Policy", "default-src 'none'; sandbox")
                                .header("X-Content-Type-Options", "nosniff")
                                .body(Vec::new())
                                .unwrap();
                            responder.respond(attach_vessel_img_cors(res, cors_origin));
                        }
                    }
                });
                return;
            }

            if target_url.is_none() {
                let path = uri.path();
                if path.starts_with("/https://") {
                    target_url = Some(path[1..].to_string());
                } else if path.len() > 1 {
                    let raw_path = &path[1..];
                    let decoded: String = url::form_urlencoded::parse(format!("url={raw_path}").as_bytes())
                        .find(|(k, _)| k == "url")
                        .map(|(_, v)| v.into_owned())
                        .unwrap_or_default();
                    if decoded.starts_with("https://") {
                        target_url = Some(decoded);
                    }
                }
            }

            let Some(target_url) = target_url else {
                let res = tauri::http::Response::builder()
                    .status(400)
                    .header("Content-Security-Policy", "default-src 'none'; sandbox")
                    .header("X-Content-Type-Options", "nosniff")
                    .body(Vec::new())
                    .unwrap();
                responder.respond(attach_vessel_img_cors(res, cors_origin));
                return;
            };

            // Проверяем кэш в оперативной памяти (0.05 мс)
            if let Ok(mut guard) = cache.lock() {
                if let Some((mime, bytes)) = guard.get(&target_url) {
                    let response = tauri::http::Response::builder()
                        .status(200)
                        .header("Content-Type", mime)
                        .header("Content-Length", bytes.len().to_string())
                        .header("X-Content-Type-Options", "nosniff")
                        .header("Content-Security-Policy", "default-src 'none'; sandbox")
                        .header("Content-Disposition", "inline")
                        .header("Cache-Control", "public, max-age=2592000, immutable")
                        .body(bytes)
                        .unwrap();
                    responder.respond(attach_vessel_img_cors(response, cors_origin));
                    return;
                }
            }

            let (is_server_routed, allow_streaming_network) = core_for_img
                .lock()
                .map(|core_guard| {
                    (
                        is_image_server_routed(&core_guard, &target_url),
                        core_guard.account_state.is_authenticated() && !core_guard.server_offline,
                    )
                })
                .unwrap_or((false, false));

            if is_server_routed && !allow_streaming_network {
                let response = tauri::http::Response::builder()
                    .status(404)
                    .header("Content-Security-Policy", "default-src 'none'; sandbox")
                    .header("X-Content-Type-Options", "nosniff")
                    .body(Vec::new())
                    .unwrap();
                responder.respond(attach_vessel_img_cors(response, cors_origin));
                return;
            }

            tauri::async_runtime::spawn(async move {
                if let Some((content_type, bytes_vec)) =
                    fetch_image_bytes(&target_url, is_server_routed, allow_streaming_network).await
                {
                    let safe_ct = tauri::http::HeaderValue::from_str(content_type.trim())
                        .ok()
                        .unwrap_or_else(|| tauri::http::HeaderValue::from_static("image/jpeg"));
                    if let Ok(response) = tauri::http::Response::builder()
                        .status(200)
                        .header("Content-Type", safe_ct)
                        .header("Content-Length", bytes_vec.len().to_string())
                        .header("X-Content-Type-Options", "nosniff")
                        .header("Content-Security-Policy", "default-src 'none'; sandbox")
                        .header("Content-Disposition", "inline")
                        .header("Cache-Control", "public, max-age=2592000, immutable")
                        .body(bytes_vec)
                    {
                        responder.respond(attach_vessel_img_cors(response, cors_origin));
                        return;
                    }
                }

                let response = tauri::http::Response::builder()
                    .status(404)
                    .header("Content-Security-Policy", "default-src 'none'; sandbox")
                    .header("X-Content-Type-Options", "nosniff")
                    .body(Vec::new())
                    .unwrap();
                responder.respond(attach_vessel_img_cors(response, cors_origin));
            });
        })
        .manage(core)
        .manage(community_mgr)
        .invoke_handler(guard_ipc(tauri::generate_handler![
            get_state,
            get_artwork_data,
            commands::search,
            commands::search_collections,
            commands::artist_profile,
            commands::artist_all_tracks,
            commands::play,
            commands::set_playback_context,
            commands::download_track,
            commands::get_download_dir,
            commands::set_download_dir,
            commands::get_cache_dir,
            commands::set_cache_dir,
            commands::play_tracks,
            commands::play_queue_index,
            commands::toggle_playback,
            commands::next,
            commands::previous,
            commands::seek,
            commands::set_volume,
            commands::stop,
            commands::set_shuffle,
            commands::set_repeat,
            commands::add_to_queue,
            commands::play_next,
            commands::remove_from_queue,
            commands::move_queue_item,
            commands::clear_queue,
            commands::set_crossfade,
            commands::set_audio_agc,
            commands::set_equalizer,
            commands::set_audio_preamp,
            commands::set_playback_speed,
            commands::toggle_favorite,
            commands::get_playlists,
            commands::import_playlist_url,
            commands::preview_playlist_url,
            commands::save_imported_playlist,
            commands::create_playlist,
            commands::rename_playlist,
            commands::set_playlist_description,
            commands::delete_playlist,
            commands::add_to_playlist,
            commands::remove_from_playlist,
            commands::reorder_playlists,
            commands::get_library_times,
            commands::get_playlist_track_times,
            commands::reorder_playlist,
            commands::set_playlist_cover,
            commands::set_playlist_is_album,
            commands::set_playlist_public,
            commands::play_playlist,
            commands::get_followed_artists,
            commands::follow_artist,
            commands::unfollow_artist,
            commands::is_artist_followed,
            commands::auth_sync_followed_artists,
            commands::get_history,
            commands::clear_history,
            commands::get_provider_status,
            commands::save_credential,
            commands::probe_credential,
            commands::probe_saved_credential,
            commands::remove_credential,
            commands::set_provider_enabled,
            commands::get_related,
            commands::get_wave_recommendations,
            commands::start_server_wave,
            commands::next_server_wave,
            commands::start_track_station,
            commands::get_user_taste,
            commands::set_taste_preference,
            commands::exclude_track_from_taste,
            commands::unexclude_track_from_taste,
            commands::exclude_artist_from_taste,
            commands::get_user_stats,
            commands::get_wave_source,
            commands::set_wave_source,
            commands::get_wave_providers,
            commands::set_wave_providers,
            commands::get_recommendation_providers,
            commands::set_recommendation_providers,
            commands::get_include_playlists_in_recommendations,
            commands::set_include_playlists_in_recommendations,
            commands::get_excluded_recommendation_playlists,
            commands::toggle_playlist_taste_exclusion,
            commands::get_personal_mixes,
            commands::get_explore_content,
            commands::get_home_recommendations,
            commands::get_next_autoplay_chunk,
            commands::apply_smart_shuffle,
            commands::report_now_playing,
            commands::get_platform_now_playing,
            commands::get_platform_charts,
            commands::get_public_playlist,
            commands::import_likes,
            commands::reset_settings,
            commands::reset_data,
            commands::reorder_library,
            commands::reorder_queue,
            commands::download_track_to_cache,
            commands::download_all_to_cache,
            commands::get_auto_cache,
            commands::set_auto_cache,
            commands::get_auto_fallback,
            commands::set_auto_fallback,
            commands::get_storage_stats,
            commands::clear_storage_cache,
            commands::get_downloaded_tracks,
            commands::remove_downloaded_track,
            commands::get_local_tracks,
            commands::add_local_track_paths,
            commands::pick_and_add_local_tracks,
            commands::remove_local_track,
            commands::get_spotify_playback_source,
            commands::set_spotify_playback_source,
            commands::spotify_browser_login,
            commands::spotify_capture_cookies,
            commands::spotify_login_window_open,
            commands::spotify_auth_cancel,
            commands::soundcloud_browser_login,
            commands::soundcloud_login_window_open,
            commands::soundcloud_auth_cancel,
            commands::deezer_browser_login,
            commands::deezer_login_window_open,
            commands::deezer_auth_cancel,
            commands::yandex_browser_login,
            commands::yandex_login_window_open,
            commands::yandex_auth_cancel,
            commands::get_user_profile,
            commands::get_known_users,
            commands::switch_user,
            commands::create_user,
            commands::backup_user,
            commands::select_user,
            commands::clear_auto_login,
            commands::get_auto_login,
            commands::delete_user,
            commands::get_language,
            commands::set_language,
            commands::get_discord_rpc,
            commands::set_discord_rpc,
            commands::get_discord_rpc_settings,
            commands::set_discord_rpc_settings,
            commands::pick_folder,
            commands::pick_file,
            commands::save_file_as,
            commands::open_app_folder,
            commands::open_url,
            commands::get_data_dir,
            commands::get_database_path,
            commands::check_app_update,
            commands::install_verified_update,
            commands::get_users_dir,
            commands::auth_get_captcha,
            commands::auth_register,
            commands::auth_login,
            commands::auth_logout,
            commands::auth_logout_all,
            commands::auth_list_sessions,
            commands::auth_revoke_session,
            commands::verify_release_signature,
            commands::auth_migrate_data,
            commands::auth_skip_migration,
            commands::auth_download_cloud_data,
            commands::import_tracks_batch,
            commands::auth_get_account_state,
            commands::auth_get_profile,
            commands::auth_update_profile,
            commands::auth_get_user_settings,
            commands::auth_save_user_settings,
            commands::auth_sync_settings,
            commands::window_minimize,
            commands::window_toggle_maximize,
            commands::window_is_maximized,
            commands::window_close,
            commands::window_start_dragging,
            commands::window_set_zoom,
            commands::load_image_as_data_url,
            commands::save_custom_wallpaper,
            commands::get_customization,
            commands::get_user_presets,
            commands::save_customization,
            commands::get_artist_extras,
            commands::fetch_wikipedia_artist_bio,
            commands::fetch_server_lyrics,
            commands::community_overview,
            commands::community_friends_search,
            commands::community_friends_request,
            commands::community_friends_accept,
            commands::community_friends_remove,
            commands::community_room_current,
            commands::community_room_create,
            commands::community_room_join,
            commands::community_room_leave,
            commands::community_room_close,
            commands::community_room_chat,
            commands::community_room_suggest,
            commands::community_room_decide_suggestion,
            commands::community_room_kick,
            commands::community_room_transfer,
            commands::community_user_profile,
            ]))
        .on_window_event(|window, event| match event {
            tauri::WindowEvent::CloseRequested { api, .. } => {
                if window.label() == "main" {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
            tauri::WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) => {
                if window.label() == "main" {
                    for path in paths {
                        commands::common::approve_local_track_path(path);
                    }
                }
            }
            _ => {}
        })
        .on_webview_event(|webview, event| {
            if let tauri::WebviewEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) = event {
                if webview.label() == "main" {
                    for path in paths {
                        commands::common::approve_local_track_path(path);
                    }
                }
            }
        })
        .setup(|app| {
            vessel_core::dlog!("[setup] start");
            if let Ok(app_cache) = app.path().app_cache_dir() {
                commands::providers::sweep_orphaned_login_profiles(&app_cache);
            }
            let app_handle = app.handle().clone();
            let core_state = app.state::<Arc<Mutex<GuiCore>>>().inner();
            let core = Arc::clone(core_state);
            let community_state = app.state::<Arc<community::CommunityManager>>().inner();
            let community_mgr_bg = Arc::clone(community_state);
            std::thread::spawn(move || {
                let runtime = match tokio::runtime::Builder::new_multi_thread()
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => runtime,
                    Err(error) => {
                        vessel_core::dlog!("[vessel] tokio runtime: {error}");
                        return;
                    }
                };
                let _guard = runtime.enter();

                let core_session = Arc::clone(&core);
                tokio::spawn(async move {
                    let token_opt = {
                        let core = core_session.lock().unwrap_or_else(|p| p.into_inner());
                        let secrets = SecretStore::new(core.paths.secrets_file.clone());
                        secrets.get_named("vessel-user-session").ok().flatten()
                    };

                    if let Some(token) = token_opt {
                        match restore_and_hydrate_session(&core_session, &token).await {
                            SessionRestoreOutcome::Authenticated => {}
                            SessionRestoreOutcome::Unauthorized => {
                                apply_unauthorized_cleanup(&core_session).await;
                            }
                            SessionRestoreOutcome::Offline => {
                                let mut core =
                                    core_session.lock().unwrap_or_else(|p| p.into_inner());
                                core.server_offline = true;
                                core.last_state_hash = 0;
                            }
                        }
                    }
                });

                let core_health = Arc::clone(&core);
                let app_health = app_handle.clone();
                tokio::spawn(async move {
                    let mut ticker = tokio::time::interval(std::time::Duration::from_secs(15));
                    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                    ticker.tick().await;
                    loop {
                        ticker.tick().await;
                        let (should_probe, secrets_file) = {
                            let core = core_health.lock().unwrap_or_else(|p| p.into_inner());
                            let should_probe = core.server_offline
                                || matches!(
                                    core.account_state,
                                    vessel_core::user::AccountState::Restoring
                                );
                            (should_probe, core.paths.secrets_file.clone())
                        };
                        if !should_probe {
                            continue;
                        }
                        let _ = vessel_core::config::resolve_best_official_server_url().await;
                        let Ok(client) = commands::official_client_async().await else {
                            continue;
                        };
                        if !client.health_check().await {
                            continue;
                        }
                        let secrets = SecretStore::new(secrets_file);
                        let Some(token) = secrets.get_named("vessel-user-session").ok().flatten()
                        else {
                            apply_unauthorized_cleanup(&core_health).await;
                            continue;
                        };
                        match restore_and_hydrate_session(&core_health, &token).await {
                            SessionRestoreOutcome::Authenticated => {
                                let _ = app_health.emit("server-reconnected", ());
                                let _ = flush_telemetry_once(&core_health).await;
                            }
                            SessionRestoreOutcome::Unauthorized => {
                                apply_unauthorized_cleanup(&core_health).await;
                            }
                            SessionRestoreOutcome::Offline => {}
                        }
                    }
                });

                let core_telemetry = Arc::clone(&core);
                tokio::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(6)).await;
                    let _ = flush_telemetry_once(&core_telemetry).await;
                    let mut ticker = tokio::time::interval(std::time::Duration::from_secs(20));
                    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                    loop {
                        ticker.tick().await;
                        let _ = flush_telemetry_once(&core_telemetry).await;
                    }
                });

                let core_comm = Arc::clone(&core);
                let mgr_comm = Arc::clone(&community_mgr_bg);
                let app_comm = app_handle.clone();
                tokio::spawn(async move {
                    community::run_community_background_loop(core_comm, mgr_comm, app_comm).await;
                });

                driver_loop(core, community_mgr_bg, app_handle);
            });

            let show_item =
                tauri::menu::MenuItem::with_id(app, "show", "Показать", true, None::<&str>)?;
            let quit_item =
                tauri::menu::MenuItem::with_id(app, "quit", "Выход", true, None::<&str>)?;
            let tray_menu = tauri::menu::Menu::with_items(app, &[&show_item, &quit_item])?;

            let mut tray_builder = tauri::tray::TrayIconBuilder::new()
                .menu(&tray_menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.unminimize();
                            let _ = window.set_focus();
                        }
                    }
                    "quit" => {
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let tauri::tray::TrayIconEvent::Click {
                        button: tauri::tray::MouseButton::Left,
                        button_state: tauri::tray::MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.unminimize();
                            let _ = window.set_focus();
                        }
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }

            let _tray = tray_builder.build(app)?;

            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.unminimize();
                let _ = window.set_focus();
            }

            vessel_core::dlog!("[setup] done");

            Ok(())
        })
        .run(tauri::generate_context!())?;

    Ok(())
}

enum SessionRestoreOutcome {
    Authenticated,
    Unauthorized,
    Offline,
}

fn is_unauthorized_error_text(err_str: &str) -> bool {
    err_str.contains("401")
        || err_str.contains("неавторизован")
        || err_str.contains("Unauthorized")
        || err_str.contains("Требуется вход в аккаунт")
        || err_str.contains("Сессия недействительна")
}

async fn apply_unauthorized_cleanup(core_session: &Arc<Mutex<GuiCore>>) {
    let (uid, secrets_file) = {
        let mut core = core_session.lock().unwrap_or_else(|p| p.into_inner());
        let secrets = SecretStore::new(core.paths.secrets_file.clone());
        let uid = match &core.account_state {
            vessel_core::user::AccountState::Authenticated { user_id, .. } => {
                Some(user_id.clone())
            }
            vessel_core::user::AccountState::Restoring => {
                secrets.get_named("vessel-user-id").ok().flatten()
            }
            vessel_core::user::AccountState::SignedOut => None,
        };
        core.account_state = vessel_core::user::AccountState::SignedOut;
        core.server_offline = false;
        core.app.gui_reset_session();
        let _ = core.storage.clear_user_session_data();
        core.runtime.reload_providers();
        core.last_state_hash = 0;
        (uid, core.paths.secrets_file.clone())
    };
    let secrets = SecretStore::new(secrets_file);
    secrets.clear_user_auth_tokens();
    if let Some(uid) = uid {
        vessel_core::vault_sync::clear_account_local_secrets(&uid, &secrets);
    }
}

async fn restore_and_hydrate_session(
    core_session: &Arc<Mutex<GuiCore>>,
    token: &str,
) -> SessionRestoreOutcome {
    let secrets_file_init = {
        let core = core_session.lock().unwrap_or_else(|p| p.into_inner());
        core.paths.secrets_file.clone()
    };
    let client =
        match commands::official_client_with_secrets(SecretStore::new(secrets_file_init)).await {
            Ok(c) => c,
            Err(e) => {
                vessel_core::dlog!("[vessel] official_client_with_secrets failed: {e}");
                return SessionRestoreOutcome::Offline;
            }
        };
    match client.auth_session(token).await {
        Ok(session_resp) => {
            let lib = client.user_library(token).await.ok();
            let pl = client.user_playlists(token).await.ok();
            let cloud_settings = client.user_settings(token).await.ok();
            let cloud_artists = client.user_followed_artists(token).await.ok();
            let secrets_file = {
                let mut core = core_session.lock().unwrap_or_else(|p| p.into_inner());
                let secrets = SecretStore::new(core.paths.secrets_file.clone());
                let _ = secrets.set_named("vessel-user-username", &session_resp.user.username);
                let _ = secrets.set_named("vessel-user-id", &session_resp.user.id);
                core.account_state = vessel_core::user::AccountState::Authenticated {
                    username: session_resp.user.username,
                    user_id: session_resp.user.id.clone(),
                };
                core.server_offline = false;
                if let Some(cs) = cloud_settings {
                    if let Some(s) = cs.settings {
                        if let Some(lang) = s.language {
                            core.config.language = lang;
                        }
                        if let Some(theme) = s.theme {
                            core.config.theme = theme;
                        }
                        if let Some(rec) = s.recommendation_providers {
                            core.config.recommendation_providers = Some(rec);
                        }
                        if let Some(incl) = s.include_playlists_in_recommendations {
                            core.config.include_playlists_in_recommendations = incl;
                        }
                        if let Some(excl) = s.excluded_recommendation_playlist_ids {
                            core.config.excluded_recommendation_playlist_ids = excl;
                        }
                        if let Some(hist) = s.history_limit {
                            core.config.history_limit = hist.clamp(500, 10_000);
                        }
                        core.app.config_dirty = true;
                    }
                }
                if let Some(lib) = lib {
                    core.app.library = lib.tracks;
                }
                if let Some(mut pl) = pl {
                    let local_db = core.storage.list_playlists().unwrap_or_default();
                    for p in &mut pl.playlists {
                        let is_album_from_url = p
                            .source_url
                            .as_ref()
                            .map(|u| {
                                let s = u.as_str().to_lowercase();
                                s.contains("/album/")
                                    || s.contains("spotify:album:")
                                    || s.contains("browse/mpre")
                            })
                            .unwrap_or(false);
                        let is_album_from_local = core
                            .app
                            .playlists
                            .iter()
                            .find(|local| local.id == p.id)
                            .map(|local| local.is_album)
                            .unwrap_or(false);
                        let is_album_from_db = local_db
                            .iter()
                            .find(|stored| stored.id == p.id)
                            .map(|stored| stored.is_album)
                            .unwrap_or(false);
                        if is_album_from_url || is_album_from_local || is_album_from_db {
                            p.is_album = true;
                        }
                        if p.artist_name.is_none() {
                            if let Some(local) = core.app.playlists.iter().find(|l| l.id == p.id) {
                                p.artist_name = local.artist_name.clone();
                            } else if let Some(stored) = local_db.iter().find(|s| s.id == p.id) {
                                p.artist_name = stored.artist_name.clone();
                            }
                        }
                        let _ = core.storage.save_playlist(p);
                    }
                    core.app.playlists = pl.playlists;
                }
                if let Some(artists) = cloud_artists {
                    let pending_del = core
                        .storage
                        .list_pending_artist_deletions(&session_resp.user.id)
                        .unwrap_or_default();
                    for a in artists.artists {
                        let prov_str = a.provider.as_str();
                        let is_deleted = pending_del.iter().any(|(p, id)| {
                            (p == prov_str || p == &format!("{:?}", a.provider).to_lowercase())
                                && id == &a.id
                        });
                        if !is_deleted {
                            let _ = core.storage.follow_artist(&a);
                        }
                    }
                }
                core.runtime.reload_providers();
                core.last_state_hash = 0;
                core.paths.secrets_file.clone()
            };

            let secrets = SecretStore::new(secrets_file);
            let gen = vessel_core::vault_sync::next_account_generation();
            let _ = vessel_core::vault_sync::sync_credentials_on_login(
                &client,
                token,
                &session_resp.user.id,
                gen,
                &secrets,
            )
            .await;
            SessionRestoreOutcome::Authenticated
        }
        Err(err) => {
            let err_str = err.to_string();
            vessel_core::dlog!("[vessel] session restore failed: {err}");
            if is_unauthorized_error_text(&err_str) {
                SessionRestoreOutcome::Unauthorized
            } else {
                SessionRestoreOutcome::Offline
            }
        }
    }
}

async fn flush_telemetry_once(core: &Arc<Mutex<GuiCore>>) -> Result<(), String> {
    let (storage, secrets_file, identity_scope, excluded_ids, is_authenticated) = {
        let core = core.lock().unwrap_or_else(|p| p.into_inner());
        // Во время миграции, офлайн-режима или без авторизованной сессии телеметрию не шлём.
        if core.migration_pending || core.server_offline || !core.account_state.is_authenticated() {
            return Ok(());
        }
        let is_auth = core.account_state.is_authenticated();
        let scope = match &core.account_state {
            vessel_core::user::AccountState::Authenticated { user_id, .. } => {
                format!("user:{user_id}")
            }
            _ => "signed_out".to_string(),
        };
        (
            core.storage.clone(),
            core.paths.secrets_file.clone(),
            scope,
            core.config.excluded_recommendation_playlist_ids.clone(),
            is_auth,
        )
    };

    let seed_key = format!("seed_sent:{identity_scope}");
    // Option A: в гостевом режиме НЕ отправляем фоновый seed библиотеки/плейлистов/артистов каждые 20с
    let need_seed = is_authenticated
        && storage
            .get_telemetry_meta(&seed_key)
            .ok()
            .flatten()
            .is_none();

    let mut pending_seed = if need_seed {
        let liked = storage.library_tracks().unwrap_or_default();
        let playlists = storage.list_playlists().unwrap_or_default();
        let followed = storage.list_followed_artists().unwrap_or_default();
        let mut seen_keys = std::collections::HashSet::new();
        let mut pl_tracks = Vec::new();
        for pl in playlists {
            if excluded_ids.iter().any(|id| id == &pl.id.to_string()) {
                continue;
            }
            for tr in pl.tracks {
                if commands::common::is_local_or_file_track(&tr) {
                    continue;
                }
                if seen_keys.insert(tr.canonical_key()) {
                    pl_tracks.push(tr);
                    if pl_tracks.len() >= 150 {
                        break;
                    }
                }
            }
            if pl_tracks.len() >= 150 {
                break;
            }
        }
        let liked_slice: Vec<_> = liked
            .into_iter()
            .filter(|t| !commands::common::is_local_or_file_track(t))
            .take(200)
            .collect();
        let followed_names: Vec<String> = followed.into_iter().take(100).map(|a| a.name).collect();
        if liked_slice.is_empty() && pl_tracks.is_empty() && followed_names.is_empty() {
            None
        } else {
            Some(vessel_core::protocol::TelemetrySeedPayload {
                liked_tracks: liked_slice,
                playlist_tracks: pl_tracks,
                followed_artists: followed_names,
            })
        }
    } else {
        None
    };

    let secrets = SecretStore::new(secrets_file);
    let client = commands::official_client_with_secrets(secrets).await?;

    for _ in 0..5 {
        let batch = storage
            .peek_telemetry_batch(50)
            .map_err(|e| e.to_string())?;
        if batch.is_empty() && pending_seed.is_none() {
            break;
        }
        let ids: Vec<i64> = batch.iter().map(|(id, _)| *id).collect();
        let events: Vec<_> = batch
            .into_iter()
            .map(|(_, ev)| ev)
            .filter(|ev| !commands::common::is_local_or_file_track(&ev.track))
            .collect();
        let sending_seed = pending_seed.take();
        if events.is_empty() && sending_seed.is_none() {
            if !ids.is_empty() {
                let _ = storage.ack_telemetry_ids(&ids);
            }
            if storage.pending_telemetry_count().unwrap_or(0) == 0 {
                break;
            }
            continue;
        }
        let req = vessel_core::protocol::TelemetryBatchRequest {
            events,
            seed: sending_seed.clone(),
        };

        match client.send_telemetry_batch(&req).await {
            Ok(_) => {
                if !ids.is_empty() {
                    let _ = storage.ack_telemetry_ids(&ids);
                }
                if sending_seed.is_some() {
                    let _ = storage.set_telemetry_meta(&seed_key, "1");
                }
                if storage.pending_telemetry_count().unwrap_or(0) == 0 {
                    break;
                }
            }
            Err(err) => {
                if !ids.is_empty() {
                    let now_ms = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_millis().min(i64::MAX as u128) as i64)
                        .unwrap_or_default();
                    let _ = storage.fail_telemetry_ids(&ids, now_ms);
                }
                let err_str = err.to_string();
                if is_probable_network_error(&err_str) && !client.health_check().await {
                    let mut core_g = core.lock().unwrap_or_else(|p| p.into_inner());
                    if core_g.account_state.is_authenticated() && !core_g.server_offline {
                        core_g.server_offline = true;
                        core_g.last_state_hash = 0;
                    }
                }
                return Err(err_str);
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_ipc_allows_only_main_window() {
        assert!(is_allowed_ipc_window("main"));
        assert!(!is_allowed_ipc_window("spotify_login"));
        assert!(!is_allowed_ipc_window("yandex_login"));
        assert!(!is_allowed_ipc_window(""));
    }

    #[test]
    fn detect_image_provider_segment_rejects_http() {
        assert_eq!(
            detect_image_provider_segment("https://i.scdn.co/image/abc"),
            Some("spotify")
        );
        assert_eq!(
            detect_image_provider_segment("http://i.scdn.co/image/abc"),
            None
        );
    }

    #[test]
    fn image_cache_enforces_64mib_lru_cap() {
        let mut cache = ImageCache::default();
        let chunk = vec![0u8; 4 * 1024 * 1024]; // 4 MiB (< 5 MiB per entry)
        for i in 0..20 {
            if i > 0 {
                // Touch k0 so it becomes MRU and k1 gets evicted first
                let _ = cache.get("https://cdn.example/0.png");
            }
            cache.insert(
                format!("https://cdn.example/{i}.png"),
                "image/png".to_string(),
                chunk.clone(),
            );
        }
        assert!(cache.total_bytes() <= MAX_IMAGE_CACHE_BYTES);
        assert_eq!(cache.len(), 16); // 16 * 4 MiB = 64 MiB
        assert!(cache.get("https://cdn.example/0.png").is_some());
        assert!(cache.get("https://cdn.example/1.png").is_none());
    }
}
