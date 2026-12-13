use super::*;
use crate::{action::Action, credentials::CredentialKind, effect::AppEffect};

#[test]
fn stale_runtime_message_never_reaches_app() {
    let (sender, receiver) = mpsc::unbounded_channel();
    let mut runtime = Runtime {
        providers: Arc::new(ProviderRegistry::default()),
        playback_source: playback_resolver::PlaybackSourceKind::YouTubeMusic,
        config: AppConfig::default(),
        secrets: SecretStore::new(std::path::PathBuf::from("unused-secrets.json")),
        audio: None,
        sender: sender.clone(),
        receiver,
        search_task: None,
        playback_task: None,
        auto_cache_task: None,
        wave_task: None,
        control_search_task: None,
        control_wave_task: None,
        import_task: None,
        onboarding_task: None,
        search_generation: 7,
        playback_generation: 3,
        playback_session_id: String::new(),
        playback_session_counter: 0,
        wave_generation: 0,
        control_search_generation: 0,
        control_wave_generation: 0,
        import_generation: 0,
        onboarding_generation: 0,
        search_delay: Duration::ZERO,
        last_audio_status: None,
        notices: Vec::new(),
        storage: Storage::new(std::path::PathBuf::from("unused.sqlite3")),
        current_track: None,
        current_track_started: false,
        stream_recovery_attempts: 0,
        telemetry_tracker: PlaybackTelemetryTracker::default(),
    };
    sender
        .send(RuntimeMessage::SearchFinished {
            generation: 6,
            query: "старьё".to_string(),
            tracks: Vec::new(),
            failures: Vec::new(),
        })
        .unwrap();
    sender
        .send(RuntimeMessage::PlaybackFailed {
            generation: 2,
            error: "старьё".to_string(),
        })
        .unwrap();
    sender
        .send(RuntimeMessage::WaveFinished {
            generation: 1,
            tracks: Vec::new(),
            failures: vec!["старьё".to_string()],
        })
        .unwrap();
    sender
        .send(RuntimeMessage::SoundCloudChecked {
            generation: 1,
            access: crate::onboarding::SoundCloudAccess::Reachable { status: 200 },
        })
        .unwrap();
    assert!(runtime.poll_actions().is_empty());
}

#[test]
fn empty_search_cancels_task_and_clears_results_immediately() {
    let (sender, receiver) = mpsc::unbounded_channel();
    let mut runtime = Runtime {
        providers: Arc::new(ProviderRegistry::default()),
        playback_source: playback_resolver::PlaybackSourceKind::YouTubeMusic,
        config: AppConfig::default(),
        secrets: SecretStore::new(std::path::PathBuf::from("unused-secrets.json")),
        audio: None,
        sender,
        receiver,
        search_task: None,
        playback_task: None,
        auto_cache_task: None,
        wave_task: None,
        control_search_task: None,
        control_wave_task: None,
        import_task: None,
        onboarding_task: None,
        search_generation: 0,
        playback_generation: 0,
        playback_session_id: String::new(),
        playback_session_counter: 0,
        wave_generation: 0,
        control_search_generation: 0,
        control_wave_generation: 0,
        import_generation: 0,
        onboarding_generation: 0,
        search_delay: Duration::from_secs(1),
        last_audio_status: None,
        notices: Vec::new(),
        storage: Storage::new(std::path::PathBuf::from("unused.sqlite3")),
        current_track: None,
        current_track_started: false,
        stream_recovery_attempts: 0,
        telemetry_tracker: PlaybackTelemetryTracker::default(),
    };
    let actions = runtime.dispatch(vec![AppEffect::Search {
        query: String::new(),
        provider: crate::model::SearchProvider::All,
        immediate: false,
    }]);
    assert!(matches!(
        actions.as_slice(),
        [Action::SearchFinished { query, tracks, failures }]
            if query.is_empty() && tracks.is_empty() && failures.is_empty()
    ));
}

#[test]
fn saved_credential_rebuilds_provider_without_restart() {
    let temp = tempfile::tempdir().unwrap();
    let (sender, receiver) = mpsc::unbounded_channel();
    let mut config = AppConfig::default();
    config.vessel_servers = vec![crate::config::VesselServerConfig {
        id: crate::config::OFFICIAL_SERVER_ID.to_string(),
        name: "Vessel".to_string(),
        url: "https://vessel.example".to_string(),
    }];
    config.soundcloud_enabled = true;
    let mut runtime = Runtime {
        providers: Arc::new(ProviderRegistry::default()),
        playback_source: playback_resolver::PlaybackSourceKind::YouTubeMusic,
        config,
        secrets: SecretStore::file_only(temp.path().join("secrets.json")),
        audio: None,
        sender,
        receiver,
        search_task: None,
        playback_task: None,
        auto_cache_task: None,
        wave_task: None,
        control_search_task: None,
        control_wave_task: None,
        import_task: None,
        onboarding_task: None,
        search_generation: 0,
        playback_generation: 0,
        playback_session_id: String::new(),
        playback_session_counter: 0,
        wave_generation: 0,
        control_search_generation: 0,
        control_wave_generation: 0,
        import_generation: 0,
        onboarding_generation: 0,
        search_delay: Duration::ZERO,
        last_audio_status: None,
        notices: Vec::new(),
        storage: Storage::new(std::path::PathBuf::from("unused.sqlite3")),
        current_track: None,
        current_track_started: false,
        stream_recovery_attempts: 0,
        telemetry_tracker: PlaybackTelemetryTracker::default(),
    };

    let actions = runtime.dispatch(vec![AppEffect::SaveCredential {
        kind: CredentialKind::SoundCloudClientId,
        value: "client-id".to_string(),
    }]);

    assert!(matches!(
        actions.as_slice(),
        [Action::CredentialSaved {
            kind: CredentialKind::SoundCloudClientId,
            result: Ok(())
        }]
    ));
    assert!(
        runtime
            .providers
            .get(crate::model::ProviderKind::SoundCloud)
            .is_some()
    );
}

#[test]
fn wave_without_configured_provider_finishes_instead_of_hanging() {
    let (sender, receiver) = mpsc::unbounded_channel();
    let mut runtime = Runtime {
        providers: Arc::new(ProviderRegistry::default()),
        playback_source: playback_resolver::PlaybackSourceKind::YouTubeMusic,
        config: AppConfig::default(),
        secrets: SecretStore::new(std::path::PathBuf::from("unused-secrets.json")),
        audio: None,
        sender,
        receiver,
        search_task: None,
        playback_task: None,
        auto_cache_task: None,
        wave_task: None,
        control_search_task: None,
        control_wave_task: None,
        import_task: None,
        onboarding_task: None,
        search_generation: 0,
        playback_generation: 0,
        playback_session_id: String::new(),
        playback_session_counter: 0,
        wave_generation: 0,
        control_search_generation: 0,
        control_wave_generation: 0,
        import_generation: 0,
        onboarding_generation: 0,
        search_delay: Duration::ZERO,
        last_audio_status: None,
        notices: Vec::new(),
        storage: Storage::new(std::path::PathBuf::from("unused.sqlite3")),
        current_track: None,
        current_track_started: false,
        stream_recovery_attempts: 0,
        telemetry_tracker: PlaybackTelemetryTracker::default(),
    };
    let actions = runtime.dispatch(vec![AppEffect::GenerateWave]);
    assert!(matches!(
        actions.as_slice(),
        [Action::WaveFinished { tracks, failures }]
            if tracks.is_empty() && failures.len() == 1
    ));
}

#[test]
fn finished_track_reaches_wave_history_once() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::new(temp.path().join("history.sqlite3"));
    storage.initialize().unwrap();
    let (sender, receiver) = mpsc::unbounded_channel();
    let mut runtime = Runtime {
        providers: Arc::new(ProviderRegistry::default()),
        playback_source: playback_resolver::PlaybackSourceKind::YouTubeMusic,
        config: AppConfig::default(),
        secrets: SecretStore::new(std::path::PathBuf::from("unused-secrets.json")),
        audio: None,
        sender,
        receiver,
        search_task: None,
        playback_task: None,
        auto_cache_task: None,
        wave_task: None,
        control_search_task: None,
        control_wave_task: None,
        import_task: None,
        onboarding_task: None,
        search_generation: 0,
        playback_generation: 0,
        playback_session_id: String::new(),
        playback_session_counter: 0,
        wave_generation: 0,
        control_search_generation: 0,
        control_wave_generation: 0,
        import_generation: 0,
        onboarding_generation: 0,
        search_delay: Duration::ZERO,
        last_audio_status: None,
        notices: Vec::new(),
        storage: storage.clone(),
        current_track: Some(history_track()),
        current_track_started: true,
        stream_recovery_attempts: 0,
        telemetry_tracker: PlaybackTelemetryTracker::default(),
    };
    runtime.record_current(true, false);
    runtime.record_current(true, false);
    let mut history = Vec::new();
    for _ in 0..50 {
        history = storage.recent_history(10).unwrap();
        if !history.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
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
    }
}

#[tokio::test]
async fn drop_aborts_all_runtime_tasks() {
    let (sender, receiver) = mpsc::unbounded_channel();
    let t1 = tokio::spawn(async {
        tokio::time::sleep(Duration::from_secs(60)).await;
    });
    let t2 = tokio::spawn(async {
        tokio::time::sleep(Duration::from_secs(60)).await;
    });
    let t3 = tokio::spawn(async {
        tokio::time::sleep(Duration::from_secs(60)).await;
    });
    let t4 = tokio::spawn(async {
        tokio::time::sleep(Duration::from_secs(60)).await;
    });
    let t5 = tokio::spawn(async {
        tokio::time::sleep(Duration::from_secs(60)).await;
    });
    let t6 = tokio::spawn(async {
        tokio::time::sleep(Duration::from_secs(60)).await;
    });
    let t7 = tokio::spawn(async {
        tokio::time::sleep(Duration::from_secs(60)).await;
    });

    let runtime = Runtime {
        providers: Arc::new(ProviderRegistry::default()),
        playback_source: playback_resolver::PlaybackSourceKind::YouTubeMusic,
        config: AppConfig::default(),
        secrets: SecretStore::new(std::path::PathBuf::from("unused-secrets.json")),
        audio: None,
        sender,
        receiver,
        search_task: Some(t1),
        control_search_task: Some(t2),
        playback_task: Some(t3),
        auto_cache_task: None,
        wave_task: Some(t4),
        control_wave_task: Some(t5),
        onboarding_task: Some(t6),
        import_task: Some(t7),
        search_generation: 0,
        playback_generation: 0,
        playback_session_id: String::new(),
        playback_session_counter: 0,
        wave_generation: 0,
        control_search_generation: 0,
        control_wave_generation: 0,
        import_generation: 0,
        onboarding_generation: 0,
        search_delay: Duration::ZERO,
        last_audio_status: None,
        notices: Vec::new(),
        storage: Storage::new(std::path::PathBuf::from("unused.sqlite3")),
        current_track: None,
        current_track_started: false,
        stream_recovery_attempts: 0,
        telemetry_tracker: PlaybackTelemetryTracker::default(),
    };

    drop(runtime);
}

#[test]
fn set_liked_saves_and_unlikes_track() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::new(temp.path().join("likes.sqlite3"));
    storage.initialize().unwrap();
    let (sender, receiver) = mpsc::unbounded_channel();
    let runtime = Runtime {
        providers: Arc::new(ProviderRegistry::default()),
        playback_source: playback_resolver::PlaybackSourceKind::YouTubeMusic,
        config: AppConfig::default(),
        secrets: SecretStore::new(std::path::PathBuf::from("unused-secrets.json")),
        audio: None,
        sender,
        receiver,
        search_task: None,
        control_search_task: None,
        playback_task: None,
        auto_cache_task: None,
        wave_task: None,
        control_wave_task: None,
        onboarding_task: None,
        import_task: None,
        search_generation: 0,
        playback_generation: 0,
        playback_session_id: String::new(),
        playback_session_counter: 0,
        wave_generation: 0,
        control_search_generation: 0,
        control_wave_generation: 0,
        import_generation: 0,
        onboarding_generation: 0,
        search_delay: Duration::ZERO,
        last_audio_status: None,
        notices: Vec::new(),
        storage: storage.clone(),
        current_track: None,
        current_track_started: false,
        stream_recovery_attempts: 0,
        telemetry_tracker: PlaybackTelemetryTracker::default(),
    };

    let t = history_track();
    assert!(runtime.set_liked(&t, true).is_ok());
    assert_eq!(storage.liked_tracks_with_time().unwrap().len(), 1);

    assert!(runtime.set_liked(&t, false).is_ok());
    assert_eq!(storage.liked_tracks_with_time().unwrap().len(), 0);
}
