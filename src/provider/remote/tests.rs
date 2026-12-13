use super::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use url::Url;

use crate::{
    model::{PlaybackSource, ProviderKind, TrackRef},
    protocol::ResolveSourceResponse,
    secrets::SecretStore,
};

#[test]
fn official_client_stays_official_without_compile_time_env() {
    let client =
        ServerClient::official_with_secrets("https://local-official.example.test", "", None)
            .unwrap();
    assert!(client.is_official());
}

#[tokio::test]
async fn failover_retries_playback_resolve_and_rewrites_relay_to_fallback_base() {
    // Занимаем и сразу освобождаем локальный порт — имитация недоступного primary-сервера (RST/refused).
    let dead_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let dead_addr = dead_listener.local_addr().unwrap();
    drop(dead_listener);

    let fallback_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let fallback_addr = fallback_listener.local_addr().unwrap();
    let fallback_base = format!("http://{fallback_addr}");

    let response_payload = serde_json::to_string(&ResolveSourceResponse {
        source: PlaybackSource {
            url: Url::parse("https://cdn.example.com/audio.mp3").unwrap(),
            headers: Default::default(),
            mime_type: Some("audio/mpeg".to_string()),
            supports_range: true,
            expires_at_ms: None,
            capability: crate::model::PlaybackCapability::Full,
            duration_ms: Some(180_000),
            content_length: None,
        },
        relay_path: Some("/api/v1/s/eu-relay-token".to_string()),
    })
    .unwrap();

    tokio::spawn(async move {
        if let Ok((mut sock, _)) = fallback_listener.accept().await {
            let mut buf = [0u8; 4096];
            let _ = sock.read(&mut buf).await;
            let http_resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                response_payload.len(),
                response_payload
            );
            let _ = sock.write_all(http_resp.as_bytes()).await;
            let _ = sock.shutdown().await;
        }
    });

    let mut client = ServerClient::new(&format!("http://{dead_addr}"), "test-token").unwrap();
    client.test_fallback_base = Some(fallback_base.clone());

    let track = TrackRef {
        provider: ProviderKind::Deezer,
        id: "123".to_string(),
        title: "Test".to_string(),
        artists: vec!["Artist".to_string()],
        duration_ms: Some(180_000),
        artwork_url: None,
        web_url: Url::parse("https://www.deezer.com/track/123").unwrap(),
        capability: crate::model::PlaybackCapability::Full,
        genres: Vec::new(),
        explicit: false,
        drm: false,
        isrc: None,
        origin: crate::model::TrackOrigin::Original,
        album_url: None,
        album_title: None,
    };

    let resolved = client.playback_source(&track, true).await.unwrap();
    assert_eq!(
        resolved.url.as_str(),
        format!("{fallback_base}/api/v1/s/eu-relay-token")
    );
    assert_eq!(
        resolved.headers.get("Authorization").map(String::as_str),
        Some("Bearer test-token")
    );
}

#[tokio::test]
async fn official_client_blocks_device_token_on_streaming_routes() {
    assert!(ServerClient::is_pre_auth_path("/capabilities"));
    assert!(ServerClient::is_pre_auth_path("/auth/captcha"));
    assert!(ServerClient::is_pre_auth_path("/auth/login"));
    assert!(ServerClient::is_pre_auth_path("/auth/register"));
    assert!(!ServerClient::is_pre_auth_path("/providers/youtube_music/search"));
    assert!(!ServerClient::is_pre_auth_path("/providers/spotify/probe"));
    assert!(!ServerClient::is_pre_auth_path("/s/abc"));
    assert!(!ServerClient::is_pre_auth_path("/lyrics"));

    let temp = tempfile::tempdir().unwrap();
    let secrets = SecretStore::file_only(temp.path().join("secrets.json"));
    // Эмулируем наличие только device-токена vsl_dev_ (без vsl_acc_ сессии).
    secrets.save_device_token("vsl_dev_fake_token", i64::MAX / 2);
    let client = ServerClient::official_with_secrets(
        "https://vessel.example.test",
        "",
        Some(secrets),
    )
    .unwrap();

    let err = client
        .search(ProviderKind::YouTubeMusic, "test", None)
        .await
        .unwrap_err();
    assert!(
        format!("{err:#}").contains("Требуется вход в аккаунт Vessel"),
        "unexpected error: {err:#}"
    );
}
