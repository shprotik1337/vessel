#[cfg(feature = "desktop-client")]
mod credentials;
#[cfg(feature = "desktop-client")]
mod dispatch;
#[cfg(feature = "desktop-client")]
mod message;
#[cfg(feature = "desktop-client")]
pub(crate) mod playback;
pub mod playback_resolver {
    pub use vessel_protocol::model::PlaybackSourceKind;
}
#[cfg(feature = "desktop-client")]
mod poll;
pub mod providers;
#[cfg(feature = "desktop-client")]
mod search;
#[cfg(all(test, feature = "desktop-client"))]
mod tests;

#[cfg(feature = "desktop-client")]
pub use search::merge_pages;

#[cfg(feature = "desktop-client")]
use std::{sync::Arc, time::SystemTime};

#[cfg(feature = "desktop-client")]
use tokio::{sync::mpsc, task::JoinHandle};

#[cfg(feature = "desktop-client")]
use crate::{
    audio::{AudioEngine, AudioStatus},
    config::AppConfig,
    provider::ProviderRegistry,
    secrets::SecretStore,
    storage::Storage,
};

#[cfg(feature = "desktop-client")]
use message::RuntimeMessage;
#[cfg(feature = "desktop-client")]
use providers::build_registry;

#[cfg(feature = "desktop-client")]
pub struct Runtime {
    pub(super) providers: Arc<ProviderRegistry>,
    /// Предпочитаемый источник звука для Spotify (передаётся на сервер).
    pub(super) playback_source: playback_resolver::PlaybackSourceKind,
    pub(super) config: AppConfig,
    pub(super) secrets: SecretStore,
    pub(super) audio: Option<AudioEngine>,
    pub(super) sender: mpsc::UnboundedSender<RuntimeMessage>,
    pub(super) receiver: mpsc::UnboundedReceiver<RuntimeMessage>,
    pub(super) playback_task: Option<JoinHandle<()>>,
    /// Отменяемая фоновая задача `auto_cache` (не конкурирует со стартом плеера и старым треком).
    pub(super) auto_cache_task: Option<JoinHandle<()>>,
    /// Поколение воспроизведения, переданное от `App` (единый источник правды — A4-1).
    pub(super) playback_generation: u64,
    /// Идентификатор активной playback-сессии для логов [Playback][id].
    pub(super) playback_session_id: String,
    /// Счётчик сессий (для генерации коротких id).
    pub(super) playback_session_counter: u64,
    pub(super) last_audio_status: Option<AudioStatus>,
    pub(super) notices: Vec<String>,
    pub(super) storage: Storage,
    pub(super) current_track: Option<crate::model::TrackRef>,
    pub(super) current_track_started: bool,
    pub(super) current_track_started_at_ms: Option<i64>,
    /// Счётчик авто-восстановлений протухшего relay/YouTube потока для текущего трека (BUG-3).
    pub(super) stream_recovery_attempts: u8,
    pub(super) telemetry_tracker: PlaybackTelemetryTracker,
    pub(super) providers_revision: u64,
}

#[cfg(feature = "desktop-client")]
#[derive(Clone, Debug, Default)]
pub(super) struct PlaybackTelemetryTracker {
    pub context: crate::protocol::TelemetryContext,
    pub wave_session_id: Option<String>,
    pub collection: Option<crate::protocol::PlaybackCollectionContext>,
    pub active_accumulated_ms: u64,
    pub playing_since: Option<std::time::Instant>,
}

#[cfg(feature = "desktop-client")]
impl PlaybackTelemetryTracker {
    pub fn reset_track(&mut self) {
        self.active_accumulated_ms = 0;
        self.playing_since = None;
    }

    pub fn on_playing(&mut self) {
        if self.playing_since.is_none() {
            self.playing_since = Some(std::time::Instant::now());
        }
    }

    pub fn on_paused(&mut self) {
        if let Some(since) = self.playing_since.take() {
            self.active_accumulated_ms = self
                .active_accumulated_ms
                .saturating_add(since.elapsed().as_millis() as u64);
        }
    }

    pub fn peek_active_ms(&self) -> u64 {
        let running = self
            .playing_since
            .map(|since| since.elapsed().as_millis() as u64)
            .unwrap_or(0);
        self.active_accumulated_ms.saturating_add(running)
    }

    pub fn take_active_ms(&mut self) -> u64 {
        self.on_paused();
        let ms = self.active_accumulated_ms;
        self.active_accumulated_ms = 0;
        ms
    }
}

#[cfg(feature = "desktop-client")]
impl Runtime {
    pub fn new(config: &AppConfig, secrets: &SecretStore, storage: Storage) -> Self {
        let setup = build_registry(config, secrets, true);
        let mut notices = setup.notices;
        let audio = match AudioEngine::new(config.audio_output.as_deref(), config.volume_percent) {
            Ok(audio) => Some(audio),
            Err(error) => {
                notices.push(format!("Аудиовыход недоступен: {error}"));
                None
            }
        };
        let (sender, receiver) = mpsc::unbounded_channel();
        let providers_arc = Arc::new(setup.registry);
        let playback_source = config
            .spotify_playback_source
            .as_deref()
            .and_then(playback_resolver::PlaybackSourceKind::from_str)
            .unwrap_or(playback_resolver::PlaybackSourceKind::Auto);
        Self {
            providers: providers_arc,
            playback_source,
            config: config.clone(),
            secrets: secrets.clone(),
            audio,
            sender,
            receiver,
            playback_task: None,
            auto_cache_task: None,
            playback_generation: 0,
            playback_session_id: String::new(),
            playback_session_counter: 0,
            last_audio_status: None,
            notices,
            storage,
            current_track: None,
            current_track_started: false,
            current_track_started_at_ms: None,
            stream_recovery_attempts: 0,
            telemetry_tracker: PlaybackTelemetryTracker::default(),
            providers_revision: 1,
        }
    }

    pub fn providers_revision(&self) -> u64 {
        self.providers_revision
    }

    pub fn take_notices(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notices)
    }

    pub fn playback_generation(&self) -> u64 {
        self.playback_generation
    }

    pub fn provider_registry(&self) -> Arc<ProviderRegistry> {
        Arc::clone(&self.providers)
    }

    pub fn set_storage(&mut self, storage: Storage) {
        self.storage = storage;
    }

    /// Синхронизирует конфиг приложения и пересобирает реестр провайдеров на лету.
    pub fn sync_config(&mut self, config: &AppConfig) {
        self.config = config.clone();
        self.playback_source = config
            .spotify_playback_source
            .as_deref()
            .and_then(playback_resolver::PlaybackSourceKind::from_str)
            .unwrap_or(playback_resolver::PlaybackSourceKind::Auto);
        self.reload_providers();
    }

    pub fn set_auto_cache(&mut self, enabled: bool) {
        self.config.auto_cache = enabled;
    }

    pub fn set_playback_context(
        &mut self,
        context: crate::protocol::TelemetryContext,
        wave_session_id: Option<String>,
    ) {
        self.telemetry_tracker.context = context;
        self.telemetry_tracker.wave_session_id = wave_session_id
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if !matches!(
            context,
            crate::protocol::TelemetryContext::Playlist | crate::protocol::TelemetryContext::Album
        ) {
            self.telemetry_tracker.collection = None;
        }
    }

    pub fn set_playback_collection_context(
        &mut self,
        collection: Option<crate::protocol::PlaybackCollectionContext>,
    ) {
        self.telemetry_tracker.collection = collection;
    }

    /// Сбрасывает контекст коллекции/волны в телеметрии (обязательно при logout / смене аккаунта).
    pub fn clear_playback_context(&mut self) {
        self.telemetry_tracker.context = crate::protocol::TelemetryContext::Other;
        self.telemetry_tracker.wave_session_id = None;
        self.telemetry_tracker.collection = None;
    }

    pub fn set_auto_fallback(&mut self, enabled: bool) {
        self.config.auto_fallback = enabled;
    }

    pub fn auto_fallback(&self) -> bool {
        self.config.auto_fallback
    }

    pub fn reload_providers(&mut self) {
        let setup = build_registry(&self.config, &self.secrets, true);
        if setup.registry.is_empty() && !self.providers.is_empty() {
            crate::dlog!("[providers] reload_providers returned empty registry, keeping existing providers");
        } else {
            self.providers = Arc::new(setup.registry);
            self.providers_revision = self.providers_revision.wrapping_add(1);
        }
        const MAX_NOTICES: usize = 64;
        for notice in setup.notices {
            if !self.notices.contains(&notice) {
                if self.notices.len() >= MAX_NOTICES {
                    self.notices.remove(0);
                }
                self.notices.push(notice);
            }
        }
    }

    pub(super) fn set_liked(&self, track: &crate::model::TrackRef, liked: bool) -> Result<(), String> {
        let expected_gen = crate::session_guard::current_account_generation();
        if liked {
            let liked_at_ms = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map(|duration| duration.as_millis().min(i64::MAX as u128) as i64)
                .unwrap_or_default();
            self.storage
                .like_track_if_gen(expected_gen, track, liked_at_ms)
                .map(|_| ())
                .map_err(|error| error.to_string())
        } else {
            self.storage
                .unlike_track_if_gen(expected_gen, track)
                .map(|_| ())
                .map_err(|error| error.to_string())
        }
    }
}

#[cfg(feature = "desktop-client")]
impl Drop for Runtime {
    fn drop(&mut self) {
        if let Some(task) = self.playback_task.take() {
            task.abort();
        }
        if let Some(task) = self.auto_cache_task.take() {
            task.abort();
        }
    }
}
