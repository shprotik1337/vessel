use super::*;
use crate::{
    action::Action,
    config::AppConfig,
    effect::AppEffect,
    model::{PlaybackCapability, ProviderKind},
};
use url::Url;

fn test_track() -> TrackRef {
    TrackRef {
        provider: ProviderKind::SoundCloud,
        id: "test".to_string(),
        title: "Test Track".to_string(),
        artists: vec!["Test Artist".to_string()],
        duration_ms: Some(180_000),
        artwork_url: None,
        web_url: Url::parse("https://soundcloud.com/test/track").unwrap(),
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

fn test_app() -> (tempfile::TempDir, App) {
    let temp = tempfile::tempdir().unwrap();
    let storage = crate::storage::Storage::new(temp.path().join("db.sqlite3"));
    storage.initialize().unwrap();
    let app = App::load(&storage, &AppConfig::default()).unwrap();
    (temp, app)
}

#[test]
fn queue_roundtrip_works() {
    let (_temp, mut app) = test_app();
    let track = test_track();
    app.control_play(track.clone());
    assert_eq!(app.queue, vec![track.clone()]);
    assert_eq!(app.queue_index, Some(0));
    assert_eq!(app.now_playing, Some(track.clone()));
    assert_eq!(
        app.take_effects(),
        vec![AppEffect::Play {
            track: Box::new(track),
            generation: app.playback_generation,
        }]
    );
}

#[test]
fn toggle_like_adds_and_removes_from_library() {
    let (_temp, mut app) = test_app();
    let track = test_track();
    assert!(app.gui_toggle_like_track(&track));
    assert_eq!(app.library, vec![track.clone()]);
    assert!(!app.gui_toggle_like_track(&track));
    assert!(app.library.is_empty());
}

#[test]
fn play_playlist_sets_queue_and_returns_true() {
    let (_temp, mut app) = test_app();
    let pl = Playlist::new("Test", 1);
    let id = pl.id;
    let track = test_track();
    app.playlists.push(pl);
    app.gui_add_to_playlist(id, track.clone());
    assert!(app.gui_play_playlist(id));
    assert_eq!(app.now_playing, Some(track));
}

#[test]
fn audio_progress_clamps_to_duration() {
    let (_temp, mut app) = test_app();
    app.player.duration_ms = 100_000;
    app.handle(Action::AudioProgress {
        generation: app.playback_generation,
        position_ms: 200_000,
        buffered_ms: 50_000,
        duration_ms: 0,
    });
    assert_eq!(app.player.position_ms, 100_000);
    assert_eq!(app.player.buffered_ms, 50_000);
}

#[test]
fn stale_progress_from_previous_track_ignored() {
    let (_temp, mut app) = test_app();
    let mut track_a = test_track();
    track_a.id = "track_a".to_string();
    track_a.duration_ms = Some(150_000);

    let mut track_b = test_track();
    track_b.id = "track_b".to_string();
    track_b.duration_ms = Some(240_000);

    app.control_play(track_a);
    let gen_a = app.playback_generation;
    let _ = app.take_effects();

    app.control_play(track_b.clone());
    let gen_b = app.playback_generation;
    assert_ne!(gen_a, gen_b);
    let _ = app.take_effects();

    // Устаревшее событие прогресса от трека A с duration = 10000ms
    app.handle(Action::AudioProgress {
        generation: gen_a,
        position_ms: 50_000,
        buffered_ms: 60_000,
        duration_ms: 10_000,
    });

    // Длительность и позиция трека B не должны были быть повреждены старым событием
    assert_eq!(app.player.duration_ms, 240_000);
    assert_eq!(app.player.position_ms, 0);

    // Актуальное событие поколения B применяется корректно
    app.handle(Action::AudioProgress {
        generation: gen_b,
        position_ms: 15_000,
        buffered_ms: 30_000,
        duration_ms: 240_000,
    });
    assert_eq!(app.player.position_ms, 15_000);
    assert_eq!(app.player.buffered_ms, 30_000);
}

#[test]
fn local_cache_failure_triggers_seamless_online_fallback_without_skipping() {
    let (_temp, mut app) = test_app();
    let mut track_a = test_track();
    track_a.id = "track_a".to_string();

    let mut track_b = test_track();
    track_b.id = "track_b".to_string();

    // Заполняем очередь двумя треками [A, B] и включаем трек A
    app.gui_play_tracks(vec![track_a.clone(), track_b.clone()], 0);
    assert_eq!(app.queue_index, Some(0));
    assert_eq!(
        app.now_playing.as_ref().map(|t| t.id.as_str()),
        Some("track_a")
    );
    let _ = app.take_effects();

    // Имитируем сбой открытия локального кэш-файла (типизированный AudioErrorKind::LocalCacheCorrupt)
    app.handle(Action::Audio {
        generation: app.playback_generation,
        event: crate::audio::AudioEvent::Failed(crate::audio::AudioError::new(
            crate::audio::AudioErrorKind::LocalCacheCorrupt,
            "локальный кэш-файл не найден: os error 2",
        )),
    });

    // КРИТИЧНО: очередь НЕ должна была перескочить на трек B!
    assert_eq!(app.queue_index, Some(0));
    assert_eq!(
        app.now_playing.as_ref().map(|t| t.id.as_str()),
        Some("track_a")
    );
    assert_eq!(app.player.status, PlaybackStatus::Buffering);

    // Должен быть порожден эффект PlayWithoutCache для трека A
    let effects = app.take_effects();
    assert_eq!(
        effects,
        vec![AppEffect::PlayWithoutCache {
            track: Box::new(track_a.clone()),
            generation: app.playback_generation,
        }]
    );

    // Если повторный онлайн-запуск тоже окончательно падает,
    // то бесконечный цикл не возникает — статус переходит в Error без перескока очереди
    app.handle(Action::Audio {
        generation: app.playback_generation,
        event: crate::audio::AudioEvent::Failed(crate::audio::AudioError::new(
            crate::audio::AudioErrorKind::LocalCacheCorrupt,
            "сбой локального кэша: сеть недоступна",
        )),
    });
    assert_eq!(app.player.status, PlaybackStatus::Error);
    assert_eq!(app.queue_index, Some(0));
    assert_eq!(
        app.now_playing.as_ref().map(|t| t.id.as_str()),
        Some("track_a")
    );
}

#[test]
fn fast_track_switch_prevents_stale_fallback_race() {
    let (_temp, mut app) = test_app();
    let mut track_a = test_track();
    track_a.id = "track_a".to_string();

    let mut track_b = test_track();
    track_b.id = "track_b".to_string();

    // Пользователь нажал A, а затем сразу B
    app.control_play(track_a);
    let gen_a = app.playback_generation;
    let _ = app.take_effects();

    app.control_play(track_b.clone());
    let _ = app.take_effects();

    // Устаревшая ошибка кэша от трека A НЕ должна затрагивать трек B или удалять кэш B!
    app.handle(Action::Audio {
        generation: gen_a,
        event: crate::audio::AudioEvent::Failed(crate::audio::AudioError::new(
            crate::audio::AudioErrorKind::LocalCacheCorrupt,
            "stale cache error from track A",
        )),
    });
    assert!(app.take_effects().is_empty());

    assert_eq!(
        app.now_playing.as_ref().map(|t| t.id.as_str()),
        Some("track_b")
    );

    // Успешный старт трека B очищает состояния fallback
    app.handle(Action::Audio {
        generation: app.playback_generation,
        event: crate::audio::AudioEvent::Playing,
    });
    assert_eq!(app.player.status, PlaybackStatus::Playing);
    assert_eq!(
        app.now_playing.as_ref().map(|t| t.id.as_str()),
        Some("track_b")
    );
}

#[test]
fn c4_start_track_at_oob_is_noop_and_smart_shuffle_works_at_queue_end() {
    let (_temp, mut app) = test_app();
    let mut track_a = test_track();
    track_a.id = "track_a".to_string();
    let mut track_b = test_track();
    track_b.id = "track_b".to_string();

    app.gui_play_tracks(vec![track_a.clone()], 0);
    let _ = app.take_effects();
    let gen_before = app.playback_generation;
    let status_before = app.player.status;

    // Выход за границы очереди не должен менять generation/status или сбрасывать трек.
    app.start_track_at(99, true);
    assert_eq!(app.playback_generation, gen_before);
    assert_eq!(app.player.status, status_before);
    assert_eq!(
        app.now_playing.as_ref().map(|t| t.id.as_str()),
        Some("track_a")
    );

    // Smart Shuffle на последнем (единственном) треке очереди должен включить shuffle
    // и добавить рекомендованный трек после текущего.
    app.player.shuffle = false;
    app.gui_apply_smart_shuffle(vec![track_b.clone()]);
    assert!(app.player.shuffle, "smart shuffle must enable player.shuffle");
    assert_eq!(app.queue.len(), 2);
    assert_eq!(app.queue[1].id, "track_b");
    assert_eq!(app.queue_index, Some(0));
}

fn tracks_with_ids(ids: &[&str]) -> Vec<TrackRef> {
    ids.iter()
        .map(|id| TrackRef {
            id: id.to_string(),
            ..test_track()
        })
        .collect()
}

fn ids(tracks: &[TrackRef]) -> Vec<&str> {
    tracks.iter().map(|t| t.id.as_str()).collect()
}

#[test]
fn removing_current_track_plays_the_next_one() {
    let (_temp, mut app) = test_app();
    app.gui_play_tracks(tracks_with_ids(&["a", "b", "c"]), 1);
    let _ = app.take_effects();

    app.gui_remove_from_queue(1);
    assert_eq!(ids(&app.queue), ["a", "c"]);
    assert_eq!(app.queue_index, Some(1));
    assert_eq!(app.now_playing.as_ref().map(|t| t.id.as_str()), Some("c"));
    assert_eq!(app.player.status, PlaybackStatus::Buffering);
    assert!(
        matches!(app.take_effects().as_slice(), [AppEffect::Play { track, .. }] if track.id == "c")
    );

    // Был последним — играет предыдущий
    app.gui_remove_from_queue(1);
    assert_eq!(app.queue_index, Some(0));
    assert_eq!(app.now_playing.as_ref().map(|t| t.id.as_str()), Some("a"));

    app.gui_remove_from_queue(0);
    assert_eq!(app.queue_index, None);
    assert_eq!(app.now_playing, None);
    assert_eq!(app.player.status, PlaybackStatus::Stopped);
}

#[test]
fn removing_paused_current_track_keeps_silence_until_play() {
    let (_temp, mut app) = test_app();
    app.gui_play_tracks(tracks_with_ids(&["a", "b"]), 0);
    app.control_pause().unwrap();
    let _ = app.take_effects();

    app.gui_remove_from_queue(0);
    assert_eq!(app.queue_index, Some(0));
    assert_eq!(app.now_playing.as_ref().map(|t| t.id.as_str()), Some("b"));
    assert!(matches!(
        app.take_effects().as_slice(),
        [AppEffect::Stop { .. }]
    ));

    app.control_toggle().unwrap();
    assert!(
        matches!(app.take_effects().as_slice(), [AppEffect::Play { track, .. }] if track.id == "b")
    );
}

#[test]
fn restoring_cleared_queue_keeps_shuffled_and_original_order() {
    let (_temp, mut app) = test_app();
    let original = ["a", "b", "c", "d", "e", "f", "g", "h"];
    app.gui_play_tracks(tracks_with_ids(&original), 2);
    app.gui_set_shuffle(true);
    let shuffled = app.queue.clone();

    app.control_queue_clear();
    assert!(app.gui_play_tracks_in_order(shuffled.clone(), 2));
    assert_eq!(app.queue, shuffled);
    assert_eq!(app.queue_index, Some(2));

    app.gui_set_shuffle(false);
    assert_eq!(ids(&app.queue), original);
    assert_eq!(app.queue_index, Some(2));
}

#[test]
fn switching_platform_replaces_track_without_reshuffle() {
    let (_temp, mut app) = test_app();
    app.gui_play_tracks(tracks_with_ids(&["a", "b", "c", "d"]), 1);
    app.gui_set_shuffle(true);
    let mut switched = app.queue.clone();
    switched[1].id = "b-other".to_string();

    assert!(app.gui_play_tracks_in_order(switched.clone(), 1));
    assert_eq!(app.queue, switched);

    app.gui_set_shuffle(false);
    assert_eq!(ids(&app.queue), ["a", "b-other", "c", "d"]);
}
