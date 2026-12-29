use std::time::Duration;

use super::*;
use crate::credentials::CredentialKind;

fn test_runtime(
    config: AppConfig,
    secrets: SecretStore,
    storage: Storage,
    playback_generation: u64,
) -> (Runtime, mpsc::UnboundedSender<RuntimeMessage>) {
    let (sender, receiver) = mpsc::unbounded_channel();
    let runtime = Runtime {
        providers: Arc::new(ProviderRegistry::default()),
        playback_source: playback_resolver::PlaybackSourceKind::YouTubeMusic,
        config,
        secrets,
        audio: None,
        sender: sender.clone(),
        receiver,
        playback_task: None,
        auto_cache_task: None,
        playback_generation,
        playback_session_id: String::new(),
        playback_session_counter: 0,
        last_audio_status: None,
        notices: Vec::new(),
        storage,
        current_track: None,
        current_track_started: false,
        current_track_started_at_ms: None,
        stream_recovery_attempts: 0,
        telemetry_tracker: PlaybackTelemetryTracker::default(),
        providers_revision: 1,
    };
    (runtime, sender)
}

#[test]
fn stale_runtime_message_never_reaches_app() {
    let (mut runtime, sender) = test_runtime(
        AppConfig::default(),
        SecretStore::new(std::path::PathBuf::from("unused-secrets.json")),
        Storage::new(std::path::PathBuf::from("unused.sqlite3")),
        3,
    );
    sender
        .send(RuntimeMessage::PlaybackFailed {
            generation: 2,
            error: "старьё".to_string(),
        })
        .unwrap();
    sender
        .send(RuntimeMessage::PlaybackNotice {
            generation: 1,
            message: "старое уведомление".to_string(),
        })
        .unwrap();
    assert!(runtime.poll_actions().is_empty());
}

#[test]
fn saved_credential_rebuilds_provider_without_restart() {
    let temp = tempfile::tempdir().unwrap();
    let mut config = AppConfig::default();
    config.vessel_servers = vec![crate::config::VesselServerConfig {
        id: crate::config::OFFICIAL_SERVER_ID.to_string(),
        name: "Vessel".to_string(),
        url: "https://vessel.example".to_string(),
    }];
    config.soundcloud_enabled = true;
    let (mut runtime, _sender) = test_runtime(
        config,
        SecretStore::file_only(temp.path().join("secrets.json")),
        Storage::new(std::path::PathBuf::from("unused.sqlite3")),
        0,
    );

    assert_eq!(
        runtime.save_credential(CredentialKind::SoundCloudClientId, "client-id"),
        Ok(())
    );
    assert!(
        runtime
            .providers
            .get(crate::model::ProviderKind::SoundCloud)
            .is_some()
    );
}

#[test]
fn finished_track_reaches_wave_history_once() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::new(temp.path().join("history.sqlite3"));
    storage.initialize().unwrap();
    let (mut runtime, _sender) = test_runtime(
        AppConfig::default(),
        SecretStore::new(std::path::PathBuf::from("unused-secrets.json")),
        storage.clone(),
        0,
    );
    runtime.current_track = Some(history_track());
    runtime.current_track_started = true;
    runtime.record_current(true, false);
    runtime.record_current(true, false);
    let mut history = Vec::new();
    for _ in 0..50 {
        history = storage.recent_history(10).unwrap();
        if !history.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(history.len(), 1);
    assert!(history[0].completed);
    assert!(!history[0].skipped);
}

fn history_track() -> crate::model::TrackRef {
    crate::model::TrackRef {
        provider: crate::model::ProviderKind::SoundCloud,
        id: "history".to_string(),
        title: "History".to_string(),
        artists: vec!["Artist".to_string()],
        duration_ms: Some(180_000),
        artwork_url: None,
        web_url: url::Url::parse("https://soundcloud.com/test/history").unwrap(),
        capability: crate::model::PlaybackCapability::Full,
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

#[tokio::test]
async fn drop_aborts_all_runtime_tasks() {
    let t1 = tokio::spawn(async {
        tokio::time::sleep(Duration::from_secs(60)).await;
    });
    let t2 = tokio::spawn(async {
        tokio::time::sleep(Duration::from_secs(60)).await;
    });
    let (mut runtime, _sender) = test_runtime(
        AppConfig::default(),
        SecretStore::new(std::path::PathBuf::from("unused-secrets.json")),
        Storage::new(std::path::PathBuf::from("unused.sqlite3")),
        0,
    );
    runtime.playback_task = Some(t1);
    runtime.auto_cache_task = Some(t2);
    drop(runtime);
}

#[test]
fn set_liked_saves_and_unlikes_track() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::new(temp.path().join("likes.sqlite3"));
    storage.initialize().unwrap();
    let (runtime, _sender) = test_runtime(
        AppConfig::default(),
        SecretStore::new(std::path::PathBuf::from("unused-secrets.json")),
        storage.clone(),
        0,
    );

    let t = history_track();
    assert!(runtime.set_liked(&t, true).is_ok());
    assert_eq!(storage.liked_tracks_with_time().unwrap().len(), 1);

    assert!(runtime.set_liked(&t, false).is_ok());
    assert_eq!(storage.liked_tracks_with_time().unwrap().len(), 0);
}
