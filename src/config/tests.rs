use super::*;

#[test]
fn config_roundtrip_preserves_values() {
    let temp = tempfile::tempdir().unwrap();
    let paths = AppPaths::from_roots(
        temp.path().join("config"),
        temp.path().join("data"),
        temp.path().join("cache"),
    );
    let config = AppConfig {
        volume_percent: 42,
        onboarding_completed: true,
        ..AppConfig::default()
    };
    config.save(&paths).unwrap();
    let loaded = AppConfig::load(&paths).unwrap();
    assert_eq!(loaded.volume_percent, 42);
    assert!(loaded.onboarding_completed);
}

#[test]
fn unsafe_config_values_are_clamped() {
    let config = AppConfig {
        volume_percent: 255,
        frame_limit: 500,
        search_debounce_ms: 1,
        ..AppConfig::default()
    }
    .normalized();
    assert_eq!(config.volume_percent, 100);
    assert_eq!(config.frame_limit, 60);
    assert_eq!(config.search_debounce_ms, 100);
}

#[test]
fn hotkey_bindings_roundtrip_and_have_cross_platform_defaults() {
    let temp = tempfile::tempdir().unwrap();
    let paths = AppPaths::from_roots(
        temp.path().join("config"),
        temp.path().join("data"),
        temp.path().join("cache"),
    );
    let mut config = AppConfig {
        global_hotkeys_enabled: true,
        ..AppConfig::default()
    };
    config.hotkeys.play_pause = "Ctrl+Alt+P".to_string();
    config.save(&paths).unwrap();
    let loaded = AppConfig::load(&paths).unwrap();
    assert!(loaded.global_hotkeys_enabled);
    assert_eq!(loaded.hotkeys.play_pause, "Ctrl+Alt+P");
    assert!(!loaded.hotkeys.next.trim().is_empty());
}

#[test]
fn discord_rpc_gif_persists_even_with_nulls_and_nested_tables_in_customization() {
    let temp = tempfile::tempdir().unwrap();
    let paths = AppPaths::from_roots(
        temp.path().join("config"),
        temp.path().join("data"),
        temp.path().join("cache"),
    );
    let gif_url = "https://media.tenor.com/8m06EkG3MXMAAAAj/hello-starfire.gif";
    let config = AppConfig {
        discord_rpc: true,
        discord_rpc_settings: DiscordRpcSettings {
            custom_artwork_url: gif_url.to_string(),
            show_paused: false,
            ..DiscordRpcSettings::default()
        },
        customization: Some(serde_json::json!({
            "a_nested_first": { "flag": true, "empty": null },
            "borderRadius": "round",
            "theme": {
                "appBgColor": "#000000",
                "wallpaperData": null,
                "customTrackArt": null
            },
            "z_scalar_after_table": 42
        })),
        user_presets: Some(serde_json::json!([
            {
                "id": "preset-1",
                "name": "Dark",
                "wallpaperData": null,
                "customTrackArt": null
            }
        ])),
        ..AppConfig::default()
    };
    config.save(&paths).unwrap();
    let loaded = AppConfig::load(&paths).unwrap();
    assert_eq!(loaded.discord_rpc_settings.custom_artwork_url, gif_url);
    assert!(!loaded.discord_rpc_settings.show_paused);
    assert!(loaded.customization.is_some());
}

#[test]
fn normalize_and_deduplicate_official_urls() {
    assert_eq!(
        normalize_server_url("  https://eu.vessel.test:7700/  "),
        "https://eu.vessel.test:7700"
    );
    assert_eq!(
        normalize_server_url("https://eu.vessel.test:7700/api/v1/"),
        "https://eu.vessel.test:7700"
    );
    assert_eq!(normalize_server_url("   "), "");

    let entries = collect_unique_entries(&[
        "https://ru.vessel.test:7700/",
        "HTTPS://RU.VESSEL.TEST:7700/api/v1",
        "",
        "https://pl.vessel.test:7700/",
        "https://eu.vessel.test:7700",
    ]);
    assert_eq!(
        entries,
        vec![
            (0, "https://ru.vessel.test:7700"),
            (3, "https://pl.vessel.test:7700"),
            (4, "https://eu.vessel.test:7700"),
        ]
    );

    let pl_only = collect_unique_entries(&["", "https://pl.vessel.test:7700/"]);
    assert_eq!(pl_only, vec![(1, "https://pl.vessel.test:7700")]);
}

#[tokio::test]
async fn parallel_probe_prefers_primary_within_grace_window() {
    let candidates = [(0, "https://ru"), (1, "https://eu")];
    let winner = select_best_candidate_with_probe(
        &candidates,
        0,
        std::time::Duration::from_millis(200),
        |url| async move {
            if url == "https://eu" {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            } else {
                tokio::time::sleep(std::time::Duration::from_millis(80)).await;
            }
            true
        },
    )
    .await;
    assert_eq!(winner, Some((0, "https://ru")));
}

#[tokio::test]
async fn parallel_probe_switches_immediately_on_primary_rst() {
    let candidates = [(0, "https://ru"), (1, "https://eu")];
    let started = std::time::Instant::now();
    let winner = select_best_candidate_with_probe(
        &candidates,
        0,
        std::time::Duration::from_millis(500),
        |url| async move {
            if url == "https://ru" {
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                false
            } else {
                tokio::time::sleep(std::time::Duration::from_millis(40)).await;
                true
            }
        },
    )
    .await;
    assert_eq!(winner, Some((1, "https://eu")));
    assert!(started.elapsed() < std::time::Duration::from_millis(300));
}

#[tokio::test]
async fn parallel_probe_switches_to_eu_when_primary_blackholed() {
    let candidates = [(0, "https://ru"), (1, "https://eu")];
    let started = std::time::Instant::now();
    let winner = select_best_candidate_with_probe(
        &candidates,
        0,
        std::time::Duration::from_millis(120),
        |url| async move {
            if url == "https://ru" {
                std::future::pending::<bool>().await
            } else {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                true
            }
        },
    )
    .await;
    assert_eq!(winner, Some((1, "https://eu")));
    assert!(started.elapsed() < std::time::Duration::from_millis(400));
}

#[tokio::test]
async fn probe_official_health_rejects_isp_html_block_page() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    async fn spawn_one_shot(response: &'static str) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0u8; 512];
                let _ = sock.read(&mut buf).await;
                let _ = sock.write_all(response.as_bytes()).await;
                let _ = sock.shutdown().await;
            }
        });
        format!("http://{addr}")
    }

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(2))
        .build()
        .unwrap();

    let ok_url = spawn_one_shot(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"ok\":true}",
    )
    .await;
    assert!(probe_official_health(&client, &ok_url).await);

    let html_block_url = spawn_one_shot(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 21\r\nConnection: close\r\n\r\n<html>Blocked!</html>",
    )
    .await;
    assert!(!probe_official_health(&client, &html_block_url).await);

    let false_url = spawn_one_shot(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 12\r\nConnection: close\r\n\r\n{\"ok\":false}",
    )
    .await;
    assert!(!probe_official_health(&client, &false_url).await);
}

#[test]
fn forbidden_ip_blocks_private_link_local_and_loopback() {
    use std::net::IpAddr;
    for addr in [
        "127.0.0.1",
        "10.0.0.1",
        "172.16.0.1",
        "192.168.1.1",
        "169.254.169.254",
        "100.64.0.1",
        "::1",
        "fe80::1",
        "fc00::1",
        "::ffff:127.0.0.1",
        "::ffff:169.254.169.254",
    ] {
        let ip: IpAddr = addr.parse().unwrap();
        assert!(is_forbidden_ip(ip, false), "must block {addr}");
    }
    assert!(!is_forbidden_ip("127.0.0.1".parse().unwrap(), true));
    assert!(is_forbidden_ip("192.168.1.1".parse().unwrap(), true));
    assert!(!is_forbidden_ip("1.1.1.1".parse().unwrap(), false));
    assert!(!is_forbidden_ip("2606:4700::1111".parse().unwrap(), false));
}

#[tokio::test]
async fn validate_public_url_rejects_ssrf_targets() {
    assert!(validate_public_url("http://127.0.0.1:7700", false, false).await.is_err());
    assert!(validate_public_url("http://169.254.169.254/latest/meta-data", false, false).await.is_err());
    assert!(validate_public_url("https://192.168.1.10", true, false).await.is_err());
    assert!(validate_public_url("http://localhost:8080", true, false).await.is_err());
    assert!(validate_public_url("file:///etc/passwd", false, false).await.is_err());
    assert!(validate_public_url("https://user:pass@1.1.1.1", true, false).await.is_err());
    assert!(validate_public_url("https://1.1.1.1/image.png", true, false).await.is_ok());
}

#[tokio::test]
async fn h9_public_only_dns_resolver_and_expanded_ip_blocklist() {
    use std::net::IpAddr;
    // Expanded IPv4 & IPv6 SSRF ranges
    for addr in [
        "240.0.0.1",
        "192.0.0.1",
        "fec0::1",
        "::ffff:0:1.1.1.1",
        "100::1",
        "2001:2::1",
        "2001:100::1",
        "64:ff9b:1::1.1.1.1",
    ] {
        let ip: IpAddr = addr.parse().unwrap();
        assert!(is_forbidden_ip(ip, false), "must block {addr}");
    }

    let strict = PublicOnlyDnsResolver::strict();
    assert!(strict.resolve_host("127.0.0.1").await.is_err());
    assert!(strict.resolve_host("localhost").await.is_err());
    assert!(strict.resolve_host("internal.local").await.is_err());
    assert!(strict.resolve_host("169.254.169.254").await.is_err());
    assert!(strict.resolve_host("1.1.1.1").await.is_ok());
}

#[tokio::test]
async fn fake_ip_vpn_allowed_only_for_client_domain_dns_results() {
    use std::net::IpAddr;

    let fake_ip_1: IpAddr = "198.18.0.2".parse().unwrap();
    let fake_ip_2: IpAddr = "198.19.0.181".parse().unwrap();

    // Прямой доступ к IP-литералам 198.18.0.0/15 запрещён всегда
    assert!(is_forbidden_ip(fake_ip_1, false));
    assert!(is_forbidden_ip(fake_ip_2, false));
    assert!(PublicOnlyDnsResolver::strict()
        .resolve_host("198.19.0.181")
        .await
        .is_err());
    assert!(PublicOnlyDnsResolver::server_strict()
        .resolve_host("198.19.0.181")
        .await
        .is_err());
    assert!(validate_public_url("https://198.19.0.181/cover.jpg", true, false)
        .await
        .is_err());

    // В клиентском режиме FakeIP (198.18.0.0/15) разрешён как результат DNS для домена,
    // а серверный strict-режим продолжает блокировать его.
    assert!(!is_forbidden_dns_result_ip(fake_ip_1, false, true));
    assert!(!is_forbidden_dns_result_ip(fake_ip_2, false, true));
    assert!(is_forbidden_dns_result_ip(fake_ip_1, false, false));
    assert!(is_forbidden_dns_result_ip(fake_ip_2, false, false));

    // Все настоящие приватные/локальные/метаданные сети остаются под запретом
    for addr in ["127.0.0.1", "10.0.0.1", "172.16.0.1", "192.168.1.1", "169.254.169.254", "100.64.0.1"] {
        let ip: IpAddr = addr.parse().unwrap();
        assert!(is_forbidden_dns_result_ip(ip, false, true));
    }
}
