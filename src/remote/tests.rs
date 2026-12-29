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
        artist_ids: Vec::new(),
        play_count: None,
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
    assert!(
        err.downcast_ref::<RemoteError>()
            .is_some_and(RemoteError::is_unauthorized),
        "missing session must produce typed RemoteError::Unauthorized"
    );
    assert!(crate::session_hydration::is_unauthorized_error(&err));
    assert!(!crate::session_hydration::is_probable_network_anyhow(&err));
}

#[test]
fn b5_remote_error_maps_401_to_vault_unauthorized_not_network() {
    let err = anyhow::anyhow!(RemoteError::Unauthorized {
        path: "/user/credentials".to_string(),
        detail: "Требуется вход".to_string(),
    });
    assert_eq!(
        super::map_remote_err_to_vault(err),
        VaultTransportError::Unauthorized
    );

    let net_err = anyhow::anyhow!(RemoteError::Network("connection reset".to_string()));
    assert!(matches!(
        super::map_remote_err_to_vault(net_err),
        VaultTransportError::Network(_)
    ));
}

#[tokio::test]
async fn c4_refresh_403_preserves_local_tokens_and_missing_secrets_is_unauthorized() {
    let temp = tempfile::tempdir().unwrap();

    // 1. Клиент официального сервера без активной сессии должен возвращать типизированный RemoteError::Unauthorized.
    let empty_secrets = SecretStore::file_only_isolated(temp.path().join("empty_secrets.json"));
    let unauth_client = ServerClient::official_with_secrets(
        "https://vessel.example.test",
        "",
        Some(empty_secrets),
    )
    .unwrap();
    let err = unauth_client
        .search(ProviderKind::Deezer, "test", None)
        .await
        .unwrap_err();
    assert!(
        err.downcast_ref::<RemoteError>()
            .is_some_and(RemoteError::is_unauthorized),
        "missing user session must return typed RemoteError::Unauthorized, got: {err:#}"
    );

    #[cfg(not(feature = "desktop-client"))]
    {
        let no_secrets_client =
            ServerClient::official_with_secrets("https://vessel.example.test", "", None).unwrap();
        let err = no_secrets_client
            .search(ProviderKind::Deezer, "test", None)
            .await
            .unwrap_err();
        assert!(
            err.downcast_ref::<RemoteError>()
                .is_some_and(RemoteError::is_unauthorized),
            "resolve_secrets() == None must return typed RemoteError::Unauthorized, got: {err:#}"
        );
    }

    // 2. 403 Forbidden на /auth/refresh (например, временная блокировка WAF/прокси) НЕ должен стирать локальные токены.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        if let Ok((mut sock, _)) = listener.accept().await {
            let mut buf = [0u8; 4096];
            let _ = sock.read(&mut buf).await;
            let body = r#"{"detail":"forbidden by proxy"}"#;
            let resp = format!(
                "HTTP/1.1 403 Forbidden\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = sock.write_all(resp.as_bytes()).await;
            let _ = sock.shutdown().await;
        }
    });

    let secrets = SecretStore::file_only_isolated(temp.path().join("secrets.json"));
    secrets.set_named("vessel-user-session", "vsl_acc_keep_me").unwrap();
    secrets.set_named("vessel-user-refresh", "vsl_ref_keep_me").unwrap();
    secrets.set_named("vessel-user-access-exp", "1").unwrap();

    let client = ServerClient::official_with_secrets(
        &format!("http://{addr}"),
        "",
        Some(secrets.clone()),
    )
    .unwrap();

    let refresh_res = client.refresh_user_tokens_locked(&secrets, true, None).await;
    assert!(refresh_res.is_err(), "403 refresh must fail");
    assert_eq!(
        secrets.get_named("vessel-user-session").unwrap().as_deref(),
        Some("vsl_acc_keep_me"),
        "403 Forbidden on /auth/refresh must NOT wipe user session token"
    );
    assert_eq!(
        secrets.get_named("vessel-user-refresh").unwrap().as_deref(),
        Some("vsl_ref_keep_me"),
        "403 Forbidden on /auth/refresh must NOT wipe user refresh token"
    );
    server.abort();
}
