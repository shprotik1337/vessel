use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Condvar, Mutex,
    },
    time::{Duration, Instant},
};

use tauri::{AppHandle, Emitter};
use vessel_core::{
    app::{App, PlaybackStatus},
    config::{AppConfig, AppPaths},
    provider::ProviderRegistry,
    runtime::Runtime,
    secrets::SecretStore,
    storage::{HistoryEntry, Storage},
    user::UserManager,
};

use crate::{commands, community, discord_rpc};

/// Сигнал пробуждения и остановки для event-driven `driver_loop`.
///
/// Избавляет от холостого 20 Гц полного хэширования коллекций: хэши слайсов
/// пересчитываются только при dirty-сигнале, активности `Runtime` или изменении ревизий.
#[derive(Default)]
pub struct DriverSignal {
    wake: Mutex<bool>,
    cvar: Condvar,
    dirty: AtomicBool,
    shutdown: AtomicBool,
}

impl DriverSignal {
    pub fn new() -> Self {
        Self {
            wake: Mutex::new(false),
            cvar: Condvar::new(),
            dirty: AtomicBool::new(true),
            shutdown: AtomicBool::new(false),
        }
    }

    /// Помечает состояние как требующее пересчёта слайсов и немедленно будит `driver_loop`.
    pub fn notify(&self) {
        self.dirty.store(true, Ordering::Release);
        let mut woke = self.wake.lock().unwrap_or_else(|p| p.into_inner());
        *woke = true;
        self.cvar.notify_one();
    }

    pub fn request_shutdown(&self) {
        self.shutdown.store(true, Ordering::Release);
        let mut woke = self.wake.lock().unwrap_or_else(|p| p.into_inner());
        *woke = true;
        self.cvar.notify_all();
    }

    pub fn is_shutdown(&self) -> bool {
        self.shutdown.load(Ordering::Acquire)
    }

    pub fn take_dirty(&self) -> bool {
        self.dirty.swap(false, Ordering::AcqRel)
    }

    pub fn wait_timeout(&self, timeout: Duration) {
        if self.is_shutdown() {
            return;
        }
        let mut guard = self.wake.lock().unwrap_or_else(|p| p.into_inner());
        if *guard {
            *guard = false;
            return;
        }
        let (mut guard, _) = self
            .cvar
            .wait_timeout(guard, timeout)
            .unwrap_or_else(|p| p.into_inner());
        *guard = false;
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub struct StateSliceHashes {
    pub playback: u64,
    pub queue: u64,
    pub library: u64,
    pub history: u64,
    pub playlists: u64,
    pub session: u64,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ExternalRevisions {
    history_version: u64,
    providers_revision: u64,
    official_server_idx: usize,
}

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
    pub slice_hashes: StateSliceHashes,
    pub session_revision: u64,
    /// Строго монотонный счётчик версий IPC-состояния (закрывает гонку `get_state` ↔ `state:*`).
    pub state_seq: u64,
    pub signal: Arc<DriverSignal>,
    pub last_progress_at: Instant,
    /// Кэшированная история воспроизведения (версия в `Storage` + последние 100 записей).
    pub cached_history: Mutex<(u64, Vec<HistoryEntry>)>,
}

impl GuiCore {
    pub fn next_seq(&mut self) -> u64 {
        self.state_seq = self.state_seq.wrapping_add(1);
        self.state_seq
    }

    /// Синхронизирует lock-free флаг доступности сетевой загрузки обложек для URI-потока WebView2.
    pub fn sync_image_routing_flag(&self) {
        crate::image_proxy::set_streaming_network_allowed(
            self.account_state.is_authenticated() && !self.server_offline,
        );
    }

    /// Принудительно инвалидирует все delta-срезы IPC и кэш истории (при входе/выходе/смене профиля/узла) и будит драйвер.
    pub fn invalidate_state(&mut self) {
        self.sync_image_routing_flag();
        self.slice_hashes = StateSliceHashes::default();
        self.session_revision = self.session_revision.wrapping_add(1);
        *self
            .cached_history
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = (u64::MAX, Vec::new());
        self.signal.notify();
    }
}

pub use vessel_core::ipc::{
    FullState, ImageProxyConfig, ProgressPayload, ProviderStatus, SearchOutcome, StateHistorySlice,
    StateLibrarySlice, StatePlaybackSlice, StatePlaylistsSlice, StateQueueSlice, StateSessionSlice,
};

fn compute_slice_hashes(core: &GuiCore) -> StateSliceHashes {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    let app = &core.app;

    let playback = {
        let mut h = DefaultHasher::new();
        format!("{:?}", app.player.status).hash(&mut h);
        app.player.volume_percent.hash(&mut h);
        app.player.shuffle.hash(&mut h);
        format!("{:?}", app.player.repeat).hash(&mut h);
        app.player.duration_ms.hash(&mut h);
        app.now_playing
            .as_ref()
            .map(|t| (t.provider_key(), &t.title, &t.artwork_url))
            .hash(&mut h);
        app.status_message.hash(&mut h);
        h.finish().max(1)
    };

    let queue = {
        let mut h = DefaultHasher::new();
        app.queue_index.hash(&mut h);
        app.queue.len().hash(&mut h);
        for track in app.queue.iter() {
            track.provider.hash(&mut h);
            track.id.trim().hash(&mut h);
        }
        h.finish().max(1)
    };

    let library = {
        let mut h = DefaultHasher::new();
        app.library.len().hash(&mut h);
        for track in app.library.iter() {
            track.provider.hash(&mut h);
            track.id.trim().hash(&mut h);
        }
        h.finish().max(1)
    };

    let history = {
        let mut h = DefaultHasher::new();
        core.storage.history_version().hash(&mut h);
        h.finish().max(1)
    };

    let playlists = {
        let mut h = DefaultHasher::new();
        app.playlists.len().hash(&mut h);
        for pl in &app.playlists {
            pl.id.hash(&mut h);
            pl.title.hash(&mut h);
            pl.description.hash(&mut h);
            pl.cover_url.as_ref().map(|u| u.as_str()).hash(&mut h);
            pl.is_album.hash(&mut h);
            pl.is_public.hash(&mut h);
            pl.updated_at_ms.hash(&mut h);
            pl.tracks.len().hash(&mut h);
            for tr in pl.tracks.iter() {
                tr.provider.hash(&mut h);
                tr.id.trim().hash(&mut h);
            }
        }
        h.finish().max(1)
    };

    let session = {
        let mut h = DefaultHasher::new();
        core.session_revision.hash(&mut h);
        core.runtime.providers_revision().hash(&mut h);
        core.config.language.hash(&mut h);
        core.config.wave_source.hash(&mut h);
        core.config.discord_rpc.hash(&mut h);
        core.needs_user_selection.hash(&mut h);
        app.user_profile
            .as_ref()
            .map(|p| (&p.id, &p.display_name, p.updated_at_ms))
            .hash(&mut h);
        app.soundcloud_enabled.hash(&mut h);
        app.yandex_enabled.hash(&mut h);
        app.deezer_enabled.hash(&mut h);
        app.spotify_enabled.hash(&mut h);
        app.youtube_music_enabled.hash(&mut h);
        app.vk_music_enabled.hash(&mut h);
        format!("{:?}", core.account_state).hash(&mut h);
        core.server_offline.hash(&mut h);
        vessel_core::config::active_official_server_index().hash(&mut h);
        h.finish().max(1)
    };

    StateSliceHashes {
        playback,
        queue,
        library,
        history,
        playlists,
        session,
    }
}

fn build_image_proxy(core: &GuiCore) -> Option<ImageProxyConfig> {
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
            return Some(ImageProxyConfig {
                server_url: resolved_url,
                routed_providers,
            });
        }
    }
    None
}

fn build_cached_history(core: &GuiCore) -> Vec<HistoryEntry> {
    let ver = core.storage.history_version();
    let mut cache = core.cached_history.lock().unwrap_or_else(|p| p.into_inner());
    if cache.0 != ver {
        cache.1 = core.storage.recent_history(100).unwrap_or_default();
        cache.0 = ver;
    }
    cache.1.clone()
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
    FullState {
        seq: core.state_seq,
        player: core.app.player.clone(),
        queue: core.app.queue.clone(),
        queue_index: core.app.queue_index,
        now_playing: core.app.now_playing.clone(),
        library: core.app.library.clone(),
        playlists: core.app.playlists.clone(),
        history: build_cached_history(core),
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
        image_proxy: build_image_proxy(core),
        discord_rpc: core.config.discord_rpc,
    }
}

pub(crate) use vessel_core::session_hydration::is_probable_network_error;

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
                core.invalidate_state();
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

#[derive(Default)]
pub(crate) struct PendingStateBatch {
    pub playback: Option<StatePlaybackSlice>,
    pub queue: Option<StateQueueSlice>,
    pub library: Option<StateLibrarySlice>,
    pub history: Option<StateHistorySlice>,
    pub playlists: Option<StatePlaylistsSlice>,
    pub session: Option<StateSessionSlice>,
    pub progress: Option<ProgressPayload>,
    pub probable_network_error: bool,
    pub is_active: bool,
}

pub(crate) trait StateEmitter {
    fn emit_playback(&self, slice: StatePlaybackSlice);
    fn emit_queue(&self, slice: StateQueueSlice);
    fn emit_library(&self, slice: StateLibrarySlice);
    fn emit_history(&self, slice: StateHistorySlice);
    fn emit_playlists(&self, slice: StatePlaylistsSlice);
    fn emit_session(&self, slice: StateSessionSlice);
    fn emit_progress(&self, progress: ProgressPayload);
}

impl StateEmitter for AppHandle {
    fn emit_playback(&self, slice: StatePlaybackSlice) {
        let _ = self.emit_to("main", "state:playback", slice);
    }
    fn emit_queue(&self, slice: StateQueueSlice) {
        let _ = self.emit_to("main", "state:queue", slice);
    }
    fn emit_library(&self, slice: StateLibrarySlice) {
        let _ = self.emit_to("main", "state:library", slice);
    }
    fn emit_history(&self, slice: StateHistorySlice) {
        let _ = self.emit_to("main", "state:history", slice);
    }
    fn emit_playlists(&self, slice: StatePlaylistsSlice) {
        let _ = self.emit_to("main", "state:playlists", slice);
    }
    fn emit_session(&self, slice: StateSessionSlice) {
        let _ = self.emit_to("main", "state:session", slice);
    }
    fn emit_progress(&self, progress: ProgressPayload) {
        let _ = self.emit_to("main", "progress", progress);
    }
}

fn current_external_revisions(core: &GuiCore) -> ExternalRevisions {
    ExternalRevisions {
        history_version: core.storage.history_version(),
        providers_revision: core.runtime.providers_revision(),
        official_server_idx: vessel_core::config::active_official_server_index(),
    }
}

/// Один шаг драйвера без привязки к `AppHandle` (используется и в проде, и в unit-тестах).
pub(crate) fn collect_pending_state(
    core: &mut GuiCore,
    force_check: bool,
    last_ext: &mut ExternalRevisions,
) -> (PendingStateBatch, discord_rpc::RpcMessage) {
    let (had_activity, probable_network_error) = drive_runtime(core);
    core.sync_image_routing_flag();
    let had_dirty_persist =
        core.app.queue_dirty || core.app.playlists_dirty || core.app.config_dirty || core.app.user_dirty;
    persist(core);

    let now = Instant::now();
    let ext = current_external_revisions(core);
    let ext_changed = ext != *last_ext;
    *last_ext = ext;

    let mut batch = PendingStateBatch {
        probable_network_error,
        is_active: matches!(
            core.app.player.status,
            PlaybackStatus::Playing | PlaybackStatus::Buffering
        ),
        ..PendingStateBatch::default()
    };

    let uninitialized = core.slice_hashes.playback == 0;
    if force_check || had_activity || had_dirty_persist || ext_changed || uninitialized {
        let next_hashes = compute_slice_hashes(core);
        let prev_hashes = core.slice_hashes;
        if next_hashes.playback != prev_hashes.playback {
            let seq = core.next_seq();
            batch.playback = Some(StatePlaybackSlice {
                seq,
                player: core.app.player.clone(),
                now_playing: core.app.now_playing.clone(),
                volume_percent: core.app.player.volume_percent,
                status_message: core.app.status_message.clone(),
            });
        }
        if next_hashes.queue != prev_hashes.queue {
            let seq = core.next_seq();
            batch.queue = Some(StateQueueSlice {
                seq,
                queue: core.app.queue.clone(),
                queue_index: core.app.queue_index,
            });
        }
        if next_hashes.library != prev_hashes.library {
            let seq = core.next_seq();
            batch.library = Some(StateLibrarySlice {
                seq,
                library: core.app.library.clone(),
            });
        }
        if next_hashes.history != prev_hashes.history {
            let history = build_cached_history(core);
            let seq = core.next_seq();
            batch.history = Some(StateHistorySlice { seq, history });
        }
        if next_hashes.playlists != prev_hashes.playlists {
            let seq = core.next_seq();
            batch.playlists = Some(StatePlaylistsSlice {
                seq,
                playlists: core.app.playlists.clone(),
            });
        }
        if next_hashes.session != prev_hashes.session {
            let seq = core.next_seq();
            batch.session = Some(StateSessionSlice {
                seq,
                providers: provider_statuses(core),
                soundcloud_enabled: core.app.soundcloud_enabled,
                yandex_enabled: core.app.yandex_enabled,
                deezer_enabled: core.app.deezer_enabled,
                spotify_enabled: core.app.spotify_enabled,
                youtube_music_enabled: core.app.youtube_music_enabled,
                vk_music_enabled: core.app.vk_music_enabled,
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
                image_proxy: build_image_proxy(core),
                discord_rpc: core.config.discord_rpc,
            });
        }
        core.slice_hashes = next_hashes;
    }

    if core.app.player.status == PlaybackStatus::Stopped {
        if batch.playback.is_some() {
            core.last_progress_at = now;
            batch.progress = Some(ProgressPayload {
                status: PlaybackStatus::Stopped,
                position_ms: 0,
                buffered_ms: 0,
                duration_ms: 0,
            });
        }
    } else if now.duration_since(core.last_progress_at) >= Duration::from_millis(200) {
        core.last_progress_at = now;
        batch.progress = Some(ProgressPayload {
            status: core.app.player.status,
            position_ms: core.app.player.position_ms,
            buffered_ms: core.app.player.buffered_ms,
            duration_ms: core.app.player.duration_ms,
        });
    }

    let rpc_msg = discord_rpc::RpcMessage {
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
    (batch, rpc_msg)
}

pub(crate) fn emit_pending_state<E: StateEmitter>(emitter: &E, batch: PendingStateBatch) {
    if let Some(slice) = batch.playback {
        emitter.emit_playback(slice);
    }
    if let Some(slice) = batch.queue {
        emitter.emit_queue(slice);
    }
    if let Some(slice) = batch.library {
        emitter.emit_library(slice);
    }
    if let Some(slice) = batch.history {
        emitter.emit_history(slice);
    }
    if let Some(slice) = batch.playlists {
        emitter.emit_playlists(slice);
    }
    if let Some(slice) = batch.session {
        emitter.emit_session(slice);
    }
    if let Some(progress) = batch.progress {
        emitter.emit_progress(progress);
    }
}

/// Основной event-driven цикл: ждёт dirty-сигнала (`Condvar`) или адаптивного таймаута,
/// не хэшируя коллекции вхолостую на 20 Гц в простое.
pub(crate) fn driver_loop(
    core: Arc<Mutex<GuiCore>>,
    community: Arc<community::CommunityManager>,
    app: AppHandle,
) {
    let discord = discord_rpc::DiscordRpcHandle::default();
    let signal = {
        let g = core.lock().unwrap_or_else(|p| p.into_inner());
        Arc::clone(&g.signal)
    };
    let core_arc = Arc::clone(&core);
    let mut last_rpc_hash: u64 = 0;
    let mut last_rpc_sent_at: Option<Instant> = None;
    let mut last_ext = ExternalRevisions::default();

    loop {
        if signal.is_shutdown() {
            // Финальный flush грязных флагов (`queue`, `playlists`, `config`, `user`)
            // перед завершением `vessel-driver`, чтобы правки за последние 250мс не терялись.
            let mut guard = match core_arc.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            persist(&mut guard);
            break;
        }
        let dirty = signal.take_dirty();
        let (batch, mut rpc_msg) = {
            let mut guard = match core_arc.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            collect_pending_state(&mut guard, dirty, &mut last_ext)
        };
        let probable_network_error = batch.probable_network_error;
        let is_active = batch.is_active;
        emit_pending_state(&app, batch);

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

        // При активном воспроизведении проверяем события AudioEngine/Runtime до 20 Гц,
        // в простое просыпаемся мгновенно по `CoreGuard`/`signal.notify()` (или раз в 250 мс для внешних ревизий).
        let sleep_budget = if is_active {
            Duration::from_millis(50)
        } else {
            Duration::from_millis(250)
        };
        signal.wait_timeout(sleep_budget);
    }
}

fn drive_runtime(core: &mut GuiCore) -> (bool, bool) {
    let mut had_activity = false;
    let mut probable_network_error = false;
    loop {
        // Сначала диспатчим накопленные эффекты App (чтобы Runtime продвинул playback_generation),
        // и только потом забираем события из Runtime/AudioEngine — исключает применение событий
        // прежнего трека к новому поколению.
        let effects = core.app.take_effects();
        let mut actions = if effects.is_empty() {
            Vec::new()
        } else {
            core.runtime.dispatch(effects)
        };
        actions.extend(core.runtime.poll_actions());
        if actions.is_empty() {
            break;
        }
        had_activity = true;
        for action in actions {
            if let vessel_core::action::Action::PlaybackFailed { error: err, .. } = &action {
                if is_probable_network_error(err) {
                    probable_network_error = true;
                }
            }
            core.app.handle(action);
        }
    }
    (had_activity, probable_network_error)
}

fn persist(core: &mut GuiCore) {
    let acct_gen = vessel_core::vault_sync::current_account_generation();
    if core.app.queue_dirty {
        let storage = core.storage.clone();
        let snapshot = core.app.queue_snapshot();
        core.app.queue_dirty = false;
        vessel_core::storage::enqueue_persist_job(move || {
            if let Err(error) = storage.save_queue_if_gen(acct_gen, &snapshot) {
                vessel_core::dlog!("[vessel] save_queue: {error}");
            }
        });
    }
    if core.app.playlists_dirty {
        let storage = core.storage.clone();
        let dirty_ids = std::mem::take(&mut core.app.dirty_playlist_ids);
        let playlists: Vec<_> = if dirty_ids.is_empty() {
            core.app.playlists.clone()
        } else {
            core.app
                .playlists
                .iter()
                .filter(|p| dirty_ids.contains(&p.id))
                .cloned()
                .collect()
        };
        core.app.playlists_dirty = false;
        if !playlists.is_empty() {
            vessel_core::storage::enqueue_persist_job(move || {
                for playlist in &playlists {
                    match storage.save_playlist_if_gen(acct_gen, playlist) {
                        Ok(true) => {}
                        Ok(false) => return,
                        Err(error) => {
                            vessel_core::dlog!("[vessel] save_playlist: {error}");
                        }
                    }
                }
            });
        }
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
        vessel_core::storage::enqueue_persist_job(move || {
            if let Err(error) = config.save(&paths) {
                vessel_core::dlog!("[vessel] save config: {error:#}");
            }
        });
    }
    if core.app.user_dirty {
        core.users.active_user_mut().profile.touch();
        let user = core.users.active_user().clone();
        core.app.user_dirty = false;
        vessel_core::storage::enqueue_persist_job(move || {
            if let Err(error) = user.save_profile() {
                vessel_core::dlog!("[vessel] save profile: {error}");
            }
        });
    }
}

pub(crate) fn load_core(paths: &AppPaths) -> anyhow::Result<GuiCore> {
    let mut config = AppConfig::load(paths)?.normalized();
    vessel_core::media::cache::set_track_cache_dir(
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

    let gui_core = GuiCore {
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
        slice_hashes: StateSliceHashes::default(),
        session_revision: 1,
        state_seq: 1,
        signal: Arc::new(DriverSignal::new()),
        last_progress_at: Instant::now(),
        cached_history: Mutex::new((0, Vec::new())),
    };
    gui_core.sync_image_routing_flag();
    Ok(gui_core)
}

#[cfg(test)]
mod tests {
    use super::*;
    use vessel_core::model::{PlaybackCapability, ProviderKind, TrackOrigin, TrackRef};

    fn dummy_track(id: &str) -> TrackRef {
        TrackRef {
            provider: ProviderKind::Deezer,
            id: id.to_string(),
            title: format!("Track {id}"),
            artists: vec!["Artist".to_string()],
            duration_ms: Some(120_000),
            artwork_url: None,
            web_url: url::Url::parse("https://www.deezer.com/track/1").unwrap(),
            capability: PlaybackCapability::Full,
            genres: Vec::new(),
            explicit: false,
            drm: false,
            isrc: None,
            origin: TrackOrigin::Original,
            album_url: None,
            album_title: None,
            artist_ids: Vec::new(),
            play_count: None,
        }
    }

    struct TempTestDir(PathBuf);
    impl TempTestDir {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!("vessel-driver-test-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }
        fn path(&self) -> &std::path::Path {
            &self.0
        }
    }
    impl Drop for TempTestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn test_gui_core() -> (TempTestDir, GuiCore) {
        let tmp = TempTestDir::new();
        let paths = AppPaths::from_roots(
            tmp.path().join("config"),
            tmp.path().join("data"),
            tmp.path().join("cache"),
        );
        paths.ensure().unwrap();
        let config = AppConfig::default();
        let users = UserManager::open(tmp.path().join("users"), 500, None).unwrap();
        let storage = users.storage().clone();
        let app = App::load(&storage, &config).unwrap();
        let secrets = SecretStore::file_only_isolated(paths.secrets_file.clone());
        let runtime = Runtime::new(&config, &secrets, storage.clone());
        let core = GuiCore {
            app,
            runtime,
            config,
            paths,
            storage,
            users,
            needs_user_selection: false,
            account_state: vessel_core::user::AccountState::SignedOut,
            server_offline: false,
            migration_pending: false,
            slice_hashes: StateSliceHashes::default(),
            session_revision: 1,
            state_seq: 1,
            signal: Arc::new(DriverSignal::new()),
            last_progress_at: Instant::now(),
            cached_history: Mutex::new((0, Vec::new())),
        };
        (tmp, core)
    }

    #[test]
    fn b6_driver_splits_library_and_history_slices_with_monotonic_seq() {
        let (_tmp, mut core) = test_gui_core();
        let mut last_ext = ExternalRevisions::default();

        // Первый проход инициализирует все слайсы со строго возрастающим seq.
        let (b1, _) = collect_pending_state(&mut core, true, &mut last_ext);
        let p_seq = b1.playback.unwrap().seq;
        let q_seq = b1.queue.unwrap().seq;
        let l_seq = b1.library.unwrap().seq;
        let h_seq = b1.history.unwrap().seq;
        let pl_seq = b1.playlists.unwrap().seq;
        let s_seq = b1.session.unwrap().seq;
        assert!(p_seq < q_seq && q_seq < l_seq && l_seq < h_seq && h_seq < pl_seq && pl_seq < s_seq);
        assert_eq!(build_full_state(&core).seq, s_seq);

        // Повторный шаг без изменений и без dirty не эмитит ни одного слайса.
        let (b_idle, _) = collect_pending_state(&mut core, false, &mut last_ext);
        assert!(b_idle.playback.is_none());
        assert!(b_idle.queue.is_none());
        assert!(b_idle.library.is_none());
        assert!(b_idle.history.is_none());
        assert!(b_idle.playlists.is_none());
        assert!(b_idle.session.is_none());

        // Лайк трека обновляет ТОЛЬКО library (не history и не queue).
        core.app.library.push(dummy_track("liked_1"));
        core.signal.notify();
        let dirty = core.signal.take_dirty();
        let (b_lib, _) = collect_pending_state(&mut core, dirty, &mut last_ext);
        let lib_slice = b_lib.library.expect("library slice must emit");
        assert!(lib_slice.seq > s_seq);
        assert!(b_lib.history.is_none(), "history must NOT re-emit on library change");
        assert!(b_lib.queue.is_none());

        // Запись в историю обновляет ТОЛЬКО history (не library).
        let entry = vessel_core::storage::HistoryEntry {
            track: dummy_track("hist_1"),
            played_at_ms: 1_700_000_000_000,
            completed: true,
            skipped: false,
        };
        core.storage.record_history(&entry).unwrap();
        let (b_hist, _) = collect_pending_state(&mut core, false, &mut last_ext);
        let hist_slice = b_hist.history.expect("history slice must emit via history_version");
        assert!(hist_slice.seq > lib_slice.seq);
        assert_eq!(hist_slice.history.len(), 1);
        assert!(b_hist.library.is_none(), "library must NOT re-emit on history change");
    }

    #[test]
    fn b6_driver_signal_wakes_and_shuts_down() {
        let signal = Arc::new(DriverSignal::new());
        assert!(signal.take_dirty());
        assert!(!signal.take_dirty());
        let s2 = Arc::clone(&signal);
        let handle = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            s2.notify();
        });
        let start = Instant::now();
        signal.wait_timeout(Duration::from_secs(2));
        assert!(start.elapsed() < Duration::from_millis(500));
        assert!(signal.take_dirty());
        handle.join().unwrap();

        signal.request_shutdown();
        assert!(signal.is_shutdown());
    }

    #[test]
    fn b6_core_guard_notifies_driver_only_on_mutation() {
        let (_tmp, core) = test_gui_core();
        let signal = Arc::clone(&core.signal);
        let _ = signal.take_dirty();
        let arc = Arc::new(Mutex::new(core));

        // Read-only borrow through CoreGuard must NOT wake driver_loop.
        {
            let guard = crate::commands::common::lock_arc(&arc);
            let _ = guard.state_seq;
        }
        assert!(!signal.take_dirty(), "read-only CoreGuard must not mark dirty");

        // Mutable borrow through CoreGuard MUST mark dirty and wake driver_loop on drop.
        {
            let mut guard = crate::commands::common::lock_arc(&arc);
            guard.app.status_message = "updated".to_string();
        }
        assert!(signal.take_dirty(), "mutating CoreGuard must notify DriverSignal on drop");
    }
}
