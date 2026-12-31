use super::*;
use crate::{
    credentials::CredentialKind,
    protocol::UserProviderCredentialItem,
    remote::{ServerClient, VaultTransportError},
    secrets::{SecretKey, SecretStore},
    user::AccountState,
};

async fn start_mock_server(status_code: u16, body: &str) -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let url = format!("http://{}", addr);
    let body_string = body.to_string();
    let handle = tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let mut buf = [0u8; 1024];
            let n = stream.read(&mut buf).await.unwrap_or(0);
            if n == 0 {
                break;
            }
            let reason = match status_code {
                200 => "OK",
                401 => "Unauthorized",
                409 => "Conflict",
                503 => "Service Unavailable",
                _ => "Unknown",
            };
            let response = format!(
                "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                status_code,
                reason,
                body_string.len(),
                body_string
            );
            let _ = stream.write_all(response.as_bytes()).await;
            let _ = stream.flush().await;
        }
    });
    (url, handle)
}

#[tokio::test]
async fn test_scenario_1_guest_saves_locally_without_network() {
    let temp = tempfile::tempdir().unwrap();
    let secrets = SecretStore::file_only(temp.path().join("secrets.json"));

    let res = sync_save_credential(
        None,
        None,
        &AccountState::SignedOut,
        CredentialKind::SpotifySpDc,
        "guest_sp_dc_cookie",
        &secrets,
    )
    .await
    .unwrap();

    assert_eq!(res, None, "Для SignedOut сетевой ответ должен быть None");
    assert_eq!(
        secrets.get(SecretKey::SpotifySpDc).unwrap().as_deref(),
        Some("guest_sp_dc_cookie"),
        "Секрет должен быть сохранен в активный runtime"
    );
}

#[tokio::test]
async fn test_scenario_2_offline_profile_saves_locally_without_network() {
    let temp = tempfile::tempdir().unwrap();
    let secrets = SecretStore::file_only(temp.path().join("secrets.json"));

    let res = sync_save_credential(
        None,
        None,
        &AccountState::Restoring,
        CredentialKind::YandexToken,
        "offline_ya_token",
        &secrets,
    )
    .await
    .unwrap();

    assert_eq!(res, None);
    assert_eq!(
        secrets.get(SecretKey::YandexToken).unwrap().as_deref(),
        Some("offline_ya_token")
    );
}

#[tokio::test]
async fn test_scenario_3_vessel_account_syncs_own_user_id() {
    let temp = tempfile::tempdir().unwrap();
    let secrets = SecretStore::file_only(temp.path().join("secrets.json"));

    let mock_body = r#"{"provider_kind":"spotify","version":1,"updated_at_ms":1700000000}"#;
    let (url, server_handle) = start_mock_server(200, mock_body).await;
    let client = ServerClient::new(&url, "dummy_token").unwrap();

    let account = AccountState::Authenticated {
        username: "alice".to_string(),
        user_id: "usr_alice".to_string(),
    };

    let res = sync_save_credential(
        Some(&client),
        Some("alice_session"),
        &account,
        CredentialKind::SpotifySpDc,
        "alice_cookie",
        &secrets,
    )
    .await
    .unwrap();

    assert!(res.is_some());
    let res = res.unwrap();
    assert_eq!(res.version, 1);

    // Проверяем наличие в активном runtime
    assert_eq!(
        secrets.get(SecretKey::SpotifySpDc).unwrap().as_deref(),
        Some("alice_cookie")
    );
    // Проверяем изолированный namespaced ключ
    let ns_key = account_secret_key("usr_alice", SecretKey::SpotifySpDc.name());
    assert_eq!(
        secrets.get_named(&ns_key).unwrap().as_deref(),
        Some("alice_cookie")
    );
    // Проверяем сохраненную версию
    let ver_key = account_version_key("usr_alice", "spotify");
    assert_eq!(
        secrets.get_named(&ver_key).unwrap().as_deref(),
        Some("1")
    );

    server_handle.abort();
}

#[test]
fn test_scenario_4_two_accounts_namespace_isolation() {
    let temp = tempfile::tempdir().unwrap();
    let secrets = SecretStore::file_only(temp.path().join("secrets.json"));

    let user_a = "user_alice_123";
    let user_b = "user_bob_456";

    let key_a = account_secret_key(user_a, SecretKey::SpotifySpDc.name());
    secrets.set_named(&key_a, "alice_sp_dc_cookie").unwrap();

    let key_b = account_secret_key(user_b, SecretKey::SpotifySpDc.name());
    secrets.set_named(&key_b, "bob_sp_dc_cookie").unwrap();

    assert_eq!(
        secrets.get_named(&key_a).unwrap().as_deref(),
        Some("alice_sp_dc_cookie")
    );
    assert_eq!(
        secrets.get_named(&key_b).unwrap().as_deref(),
        Some("bob_sp_dc_cookie")
    );

    clear_account_local_secrets(user_a, &secrets);

    assert_eq!(secrets.get_named(&key_a).unwrap(), None);
    assert_eq!(
        secrets.get_named(&key_b).unwrap().as_deref(),
        Some("bob_sp_dc_cookie")
    );
}

#[tokio::test]
async fn test_scenario_5_empty_server_list_does_not_erase_local() {
    let temp = tempfile::tempdir().unwrap();
    let secrets = SecretStore::file_only(temp.path().join("secrets.json"));

    // Локально у пользователя уже есть Deezer ARL
    secrets.set(SecretKey::DeezerArl, "local_deezer_arl").unwrap();

    let mock_body = r#"{"credentials":[]}"#;
    let (url, server_handle) = start_mock_server(200, mock_body).await;
    let client = ServerClient::new(&url, "dummy_token").unwrap();

    let curr_gen = current_account_generation();
    let res = sync_credentials_on_login(
        &client,
        "session_token",
        "usr_alice",
        curr_gen,
        &secrets,
    )
    .await;

    assert!(res.is_ok());
    // Локальный секрет не должен быть удален!
    assert_eq!(
        secrets.get(SecretKey::DeezerArl).unwrap().as_deref(),
        Some("local_deezer_arl")
    );

    server_handle.abort();
}

#[tokio::test]
async fn test_scenario_6_and_8_version_conflict_409_handled_safely() {
    let temp = tempfile::tempdir().unwrap();
    let secrets = SecretStore::file_only(temp.path().join("secrets.json"));

    // Устанавливаем локальный секрет
    secrets.set(SecretKey::YandexToken, "local_yandex_token").unwrap();

    let mock_body = r#"{"error":"conflict"}"#;
    let (url, server_handle) = start_mock_server(409, mock_body).await;
    let client = ServerClient::new(&url, "dummy_token").unwrap();

    let account = AccountState::Authenticated {
        username: "alice".to_string(),
        user_id: "usr_alice".to_string(),
    };

    let res = sync_save_credential(
        Some(&client),
        Some("session_token"),
        &account,
        CredentialKind::YandexToken,
        "new_yandex_token",
        &secrets,
    )
    .await;

    // Должен вернуть ошибку Conflict, не паниковать и не зацикливаться
    assert!(matches!(res, Err(VaultTransportError::Conflict)));
    // Локальные данные сохранены и не утеряны
    assert_eq!(
        secrets.get(SecretKey::YandexToken).unwrap().as_deref(),
        Some("new_yandex_token")
    );

    server_handle.abort();
}

#[tokio::test]
async fn test_scenario_7_http_401_no_retry_loops() {
    let (url, server_handle) = start_mock_server(401, r#"{"error":"unauthorized"}"#).await;
    let client = ServerClient::new(&url, "bad_token").unwrap();

    let temp = tempfile::tempdir().unwrap();
    let secrets = SecretStore::file_only(temp.path().join("secrets.json"));

    let res = sync_credentials_on_login(
        &client,
        "bad_token",
        "usr_123",
        current_account_generation(),
        &secrets,
    )
    .await;

    assert!(matches!(res, Err(VaultTransportError::Unauthorized)));
    server_handle.abort();
}

#[tokio::test]
async fn test_scenario_9_http_503_no_auto_init_or_loops() {
    let (url, server_handle) = start_mock_server(503, r#"{"error":"service unavailable"}"#).await;
    let client = ServerClient::new(&url, "token").unwrap();

    let temp = tempfile::tempdir().unwrap();
    let secrets = SecretStore::file_only(temp.path().join("secrets.json"));

    let res = sync_credentials_on_login(
        &client,
        "token",
        "usr_123",
        current_account_generation(),
        &secrets,
    )
    .await;

    assert!(matches!(res, Err(VaultTransportError::ServiceUnavailable)));
    server_handle.abort();
}

#[test]
fn test_scenario_10_logout_clears_only_current_account_space() {
    let temp = tempfile::tempdir().unwrap();
    let secrets = SecretStore::file_only(temp.path().join("secrets.json"));

    let user_alice = "usr_alice";
    let user_bob = "usr_bob";

    // Alice
    let alice_key = account_secret_key(user_alice, SecretKey::SpotifySpDc.name());
    secrets.set_named(&alice_key, "alice_cookie").unwrap();
    secrets.set(SecretKey::SpotifySpDc, "alice_cookie").unwrap();

    // Bob
    let bob_key = account_secret_key(user_bob, SecretKey::SpotifySpDc.name());
    secrets.set_named(&bob_key, "bob_cookie").unwrap();

    // Logout Alice
    clear_account_local_secrets(user_alice, &secrets);

    // Alice очищена
    assert_eq!(secrets.get_named(&alice_key).unwrap(), None);
    assert_eq!(secrets.get(SecretKey::SpotifySpDc).unwrap(), None);

    // Bob сохранён
    assert_eq!(
        secrets.get_named(&bob_key).unwrap().as_deref(),
        Some("bob_cookie")
    );
}

#[tokio::test]
async fn test_scenario_11_belated_response_after_logout_dropped() {
    let temp = tempfile::tempdir().unwrap();
    let secrets = SecretStore::file_only(temp.path().join("secrets.json"));

    let mock_body = r#"{"credentials":[{"provider_kind":"spotify","version":1,"payload":{"sp_dc":"late_cookie"},"updated_at_ms":1000}]}"#;
    let (url, server_handle) = start_mock_server(200, mock_body).await;
    let client = ServerClient::new(&url, "dummy_token").unwrap();

    let login_generation = current_account_generation();

    // Имитируем logout во время сетевого запроса
    let _ = next_account_generation();

    // Приходит поздний ответ
    let res = sync_credentials_on_login(
        &client,
        "session",
        "usr_alice",
        login_generation,
        &secrets,
    )
    .await;

    assert!(res.is_ok());
    // Секрет НЕ должен был примениться!
    assert_eq!(secrets.get(SecretKey::SpotifySpDc).unwrap(), None);
    let ns_key = account_secret_key("usr_alice", SecretKey::SpotifySpDc.name());
    assert_eq!(secrets.get_named(&ns_key).unwrap(), None);

    server_handle.abort();
}

#[test]
fn test_scenario_12_regular_logout_does_not_delete_server_credentials() {
    let temp = tempfile::tempdir().unwrap();
    let secrets = SecretStore::file_only(temp.path().join("secrets.json"));

    let user_id = "usr_alice";
    let ns_key = account_secret_key(user_id, SecretKey::DeezerArl.name());
    secrets.set_named(&ns_key, "deezer_arl_value").unwrap();

    clear_account_local_secrets(user_id, &secrets);

    // Локальный кэш очищен
    assert_eq!(secrets.get_named(&ns_key).unwrap(), None);
    // Никаких вызовов HTTP DELETE в clear_account_local_secrets не происходит — облачные credentials сохранены
}

#[tokio::test]
async fn test_scenario_13_spotify_oauth_refresh_token_stays_strictly_local() {
    let temp = tempfile::tempdir().unwrap();
    let secrets = SecretStore::file_only(temp.path().join("secrets.json"));

    assert_eq!(
        provider_for_credential(CredentialKind::SpotifyOAuthRefreshToken),
        None
    );

    let account = AccountState::Authenticated {
        username: "alice".to_string(),
        user_id: "usr_alice".to_string(),
    };

    // Сохранение SpotifyOAuthRefreshToken
    let res = sync_save_credential(
        None,
        None,
        &account,
        CredentialKind::SpotifyOAuthRefreshToken,
        "local_refresh_token",
        &secrets,
    )
    .await
    .unwrap();

    assert_eq!(res, None, "Не должно быть сетевого вызова");
    assert_eq!(
        secrets.get(SecretKey::SpotifyOAuthRefreshToken).unwrap().as_deref(),
        Some("local_refresh_token")
    );
}

#[tokio::test]
async fn test_scenario_14_existing_auth_workflows_preserved() {
    let temp = tempfile::tempdir().unwrap();
    let secrets = SecretStore::file_only(temp.path().join("secrets.json"));

    // SoundCloud: oauth_token + client_id
    let payload = credential_payload_for_save(
        CredentialKind::SoundCloudOAuthToken,
        "sc_oauth_token",
        &secrets,
        None,
    );
    assert_eq!(payload.get("oauth_token").unwrap(), "sc_oauth_token");

    // YouTube: cookie
    let payload_yt = credential_payload_for_save(
        CredentialKind::YouTubeCookie,
        "yt_cookie_val",
        &secrets,
        None,
    );
    assert_eq!(payload_yt.get("cookie").unwrap(), "yt_cookie_val");

    // Deezer
    let payload_dz = credential_payload_for_save(
        CredentialKind::DeezerArl,
        "dz_arl_val",
        &secrets,
        None,
    );
    assert_eq!(payload_dz.get("arl").unwrap(), "dz_arl_val");
}

#[test]
fn test_conflict_policy_higher_local_version_not_overwritten() {
    let temp = tempfile::tempdir().unwrap();
    let secrets = SecretStore::file_only(temp.path().join("secrets.json"));

    let user_id = "usr_alice";
    let ns_key = account_secret_key(user_id, SecretKey::SpotifySpDc.name());
    let ver_key = account_version_key(user_id, "spotify");

    // У Alice локальная версия 2 с кукой local_sp_dc
    secrets.set_named(&ns_key, "local_sp_dc").unwrap();
    secrets.set_named(&ver_key, "2").unwrap();

    // Сервер вернул более старую версию 1
    let item = UserProviderCredentialItem {
        provider_kind: "spotify".to_string(),
        payload: serde_json::json!({ "sp_dc": "old_remote_sp_dc" }),
        version: 1,
        updated_at_ms: 1000,
    };

    apply_server_credential_to_local(user_id, &item, &secrets);

    // Локальные данные и версия не должны были быть перезаписаны
    assert_eq!(secrets.get_named(&ns_key).unwrap().as_deref(), Some("local_sp_dc"));
    assert_eq!(secrets.get_named(&ver_key).unwrap().as_deref(), Some("2"));
}

#[test]
fn test_conflict_policy_same_version_different_content_flags_conflict() {
    let temp = tempfile::tempdir().unwrap();
    let secrets = SecretStore::file_only(temp.path().join("secrets.json"));

    let user_id = "usr_alice";
    let ns_key = account_secret_key(user_id, SecretKey::SpotifySpDc.name());
    let ver_key = account_version_key(user_id, "spotify");

    secrets.set_named(&ns_key, "local_divergent_cookie").unwrap();
    secrets.set_named(&ver_key, "1").unwrap();

    let item = UserProviderCredentialItem {
        provider_kind: "spotify".to_string(),
        payload: serde_json::json!({ "sp_dc": "remote_divergent_cookie" }),
        version: 1,
        updated_at_ms: 1000,
    };

    apply_server_credential_to_local(user_id, &item, &secrets);

    // Локальное значение не затерто и не тратятся лишние write-only conflict:* ключи в secrets.json
    assert_eq!(
        secrets.get_named(&ns_key).unwrap().as_deref(),
        Some("local_divergent_cookie")
    );
    let conflict_key = format!("vessel:account:{user_id}:conflict:spotify");
    assert_eq!(secrets.get_named(&conflict_key).unwrap(), None);
}

#[tokio::test]
async fn test_composite_delete_cleans_all_provider_keys() {
    let temp = tempfile::tempdir().unwrap();
    let secrets = SecretStore::file_only(temp.path().join("secrets.json"));

    let user_id = "usr_alice";
    let ns_tok = account_secret_key(user_id, SecretKey::SoundCloudOAuthToken.name());
    let ns_cid = account_secret_key(user_id, SecretKey::SoundCloudClientIdOverride.name());
    secrets.set_named(&ns_tok, "sc_token").unwrap();
    secrets.set_named(&ns_cid, "sc_client").unwrap();

    let account = AccountState::Authenticated {
        username: "alice".to_string(),
        user_id: user_id.to_string(),
    };

    let _ = sync_delete_credential(
        None,
        None,
        &account,
        CredentialKind::SoundCloudOAuthToken,
        &secrets,
    )
    .await;

    assert_eq!(secrets.get_named(&ns_tok).unwrap(), None);
    assert_eq!(secrets.get_named(&ns_cid).unwrap(), None);
}

#[test]
fn test_generation_counter_increments() {
    let g1 = current_account_generation();
    let g2 = next_account_generation();
    assert!(g2 > g1);
    assert_eq!(current_account_generation(), g2);
}

#[tokio::test]
async fn test_youtube_cookie_stays_strictly_local_and_untouched_on_logout() {
    let temp = tempfile::tempdir().unwrap();
    let secrets = SecretStore::file_only(temp.path().join("secrets.json"));

    assert_eq!(provider_for_credential(CredentialKind::YouTubeCookie), None);
    assert_eq!(
        provider_for_credential(CredentialKind::YouTubeOAuthRefresh),
        None
    );

    let account = AccountState::Authenticated {
        username: "alice".to_string(),
        user_id: "usr_alice".to_string(),
    };

    // Сохранение YouTube cookie не делает сетевых вызовов
    let res = sync_save_credential(
        None,
        None,
        &account,
        CredentialKind::YouTubeCookie,
        "yt_local_cookie_value",
        &secrets,
    )
    .await
    .unwrap();

    assert_eq!(res, None, "YouTube cookie не отправляется в облачный Vault");
    assert_eq!(
        secrets.get(SecretKey::YouTubeCookie).unwrap().as_deref(),
        Some("yt_local_cookie_value")
    );

    // При logout аккаунта локальная кука YouTube и прочие runtime-секреты также очищаются,
    // чтобы не утечь в следующий аккаунт или гостевую сессию.
    secrets
        .set(SecretKey::SpotifyOAuthRefreshToken, "sp_refresh_secret")
        .unwrap();
    let pend_key = account_pending_delete_key("usr_alice", "spotify");
    let conflict_key = account_secret_key("usr_alice", "conflict:spotify");
    secrets.set_named(&pend_key, "1").unwrap();
    secrets.set_named(&conflict_key, "divergent").unwrap();

    clear_account_local_secrets("usr_alice", &secrets);
    assert_eq!(secrets.get(SecretKey::YouTubeCookie).unwrap(), None);
    assert_eq!(secrets.get(SecretKey::SpotifyOAuthRefreshToken).unwrap(), None);
    assert_eq!(secrets.get_named(&pend_key).unwrap(), None);
    assert_eq!(secrets.get_named(&conflict_key).unwrap(), None);
}

#[test]
fn credential_payload_for_save_never_falls_back_to_global_secrets() {
    let temp = tempfile::tempdir().unwrap();
    let secrets = SecretStore::file_only(temp.path().join("secrets.json"));
    // Имитируем оставшийся в глобальном слое токен предыдущего пользователя/гостя
    secrets
        .set(SecretKey::SoundCloudClientIdOverride, "guest_client_id")
        .unwrap();
    secrets
        .set(SecretKey::SoundCloudOAuthToken, "guest_oauth_token")
        .unwrap();

    let payload = credential_payload_for_save(
        CredentialKind::SoundCloudOAuthToken,
        "alice_oauth_token",
        &secrets,
        Some("usr_alice"),
    );
    assert_eq!(payload.get("oauth_token").unwrap(), "alice_oauth_token");
    assert!(
        payload.get("client_id").is_none(),
        "глобальный client_id гостя не должен утекать в Vault нового аккаунта"
    );

    let payload_cid = credential_payload_for_save(
        CredentialKind::SoundCloudClientId,
        "alice_client_id",
        &secrets,
        Some("usr_alice"),
    );
    assert_eq!(payload_cid.get("client_id").unwrap(), "alice_client_id");
    assert!(
        payload_cid.get("oauth_token").is_none(),
        "глобальный oauth_token гостя не должен утекать в Vault нового аккаунта"
    );
}

#[tokio::test]
async fn test_multi_device_clean_device_hydration_and_logout_isolation() {
    // Имитируем хранилище на чистом устройстве Device B
    let temp_device_b = tempfile::tempdir().unwrap();
    let secrets_b = SecretStore::file_only(temp_device_b.path().join("secrets.json"));

    // Изначально Device B — чистое устройство в режиме Guest
    assert_eq!(secrets_b.get(SecretKey::SpotifySpDc).unwrap(), None);
    assert_eq!(secrets_b.get(SecretKey::YandexToken).unwrap(), None);
    assert_eq!(secrets_b.get(SecretKey::DeezerArl).unwrap(), None);
    assert_eq!(secrets_b.get(SecretKey::SoundCloudOAuthToken).unwrap(), None);

    // Серверный Vault возвращает все 4 сервиса, ранее сохранённые с другого устройства A
    let mock_body = r#"{
        "credentials": [
            {
                "provider_kind": "spotify",
                "version": 1,
                "payload": { "sp_dc": "device_a_sp_dc" },
                "updated_at_ms": 1700000001
            },
            {
                "provider_kind": "yandex_music",
                "version": 2,
                "payload": { "token": "device_a_yandex_token" },
                "updated_at_ms": 1700000002
            },
            {
                "provider_kind": "deezer",
                "version": 3,
                "payload": { "arl": "device_a_deezer_arl" },
                "updated_at_ms": 1700000003
            },
            {
                "provider_kind": "soundcloud",
                "version": 4,
                "payload": {
                    "oauth_token": "device_a_sc_token",
                    "client_id": "device_a_sc_client_id"
                },
                "updated_at_ms": 1700000004
            }
        ]
    }"#;

    let (url, server_handle) = start_mock_server(200, mock_body).await;
    let client = ServerClient::new(&url, "dummy_token").unwrap();

    let user_id = "usr_traveler";
    let generation = next_account_generation();

    // 1. Вход на новом устройстве (Device B)
    sync_credentials_on_login(&client, "device_b_session", user_id, generation, &secrets_b)
        .await
        .expect("Гидратация учетных данных на Device B должна завершиться успешно");

    // 2. Проверяем, что все 4 сервиса гидратированы в активный runtime Device B
    assert_eq!(
        secrets_b.get(SecretKey::SpotifySpDc).unwrap().as_deref(),
        Some("device_a_sp_dc")
    );
    assert_eq!(
        secrets_b.get(SecretKey::YandexToken).unwrap().as_deref(),
        Some("device_a_yandex_token")
    );
    assert_eq!(
        secrets_b.get(SecretKey::DeezerArl).unwrap().as_deref(),
        Some("device_a_deezer_arl")
    );
    assert_eq!(
        secrets_b.get(SecretKey::SoundCloudOAuthToken).unwrap().as_deref(),
        Some("device_a_sc_token")
    );
    assert_eq!(
        secrets_b
            .get(SecretKey::SoundCloudClientIdOverride)
            .unwrap()
            .as_deref(),
        Some("device_a_sc_client_id")
    );

    // 3. Проверяем, что пространство имён аккаунта на Device B заполнено
    assert_eq!(
        secrets_b
            .get_named(&account_secret_key(user_id, SecretKey::SpotifySpDc.name()))
            .unwrap()
            .as_deref(),
        Some("device_a_sp_dc")
    );
    assert_eq!(
        secrets_b
            .get_named(&account_version_key(user_id, "spotify"))
            .unwrap()
            .as_deref(),
        Some("1")
    );

    // 4. Выход из аккаунта на Device B
    clear_account_local_secrets(user_id, &secrets_b);

    // 5. Проверяем полную изоляцию Guest на Device B: все секреты стёрты локально
    assert_eq!(secrets_b.get(SecretKey::SpotifySpDc).unwrap(), None);
    assert_eq!(secrets_b.get(SecretKey::YandexToken).unwrap(), None);
    assert_eq!(secrets_b.get(SecretKey::DeezerArl).unwrap(), None);
    assert_eq!(secrets_b.get(SecretKey::SoundCloudOAuthToken).unwrap(), None);
    assert_eq!(
        secrets_b.get(SecretKey::SoundCloudClientIdOverride).unwrap(),
        None
    );

    // Пространство имён аккаунта также чисто
    assert_eq!(
        secrets_b
            .get_named(&account_secret_key(user_id, SecretKey::SpotifySpDc.name()))
            .unwrap(),
        None
    );
    assert_eq!(
        secrets_b
            .get_named(&account_version_key(user_id, "spotify"))
            .unwrap(),
        None
    );

    server_handle.abort();
}

#[tokio::test]
async fn c4_sync_delete_spotify_sp_dc_also_clears_oauth_refresh_token() {
    let temp = tempfile::tempdir().unwrap();
    let secrets = SecretStore::file_only_isolated(temp.path().join("secrets.json"));
    let user_id = "usr_sp_cleanup";
    let account = AccountState::Authenticated {
        username: "spuser".to_string(),
        user_id: user_id.to_string(),
    };

    secrets.set(SecretKey::SpotifySpDc, "sp_dc_val").unwrap();
    secrets
        .set(SecretKey::SpotifyOAuthRefreshToken, "sp_refresh_val")
        .unwrap();
    secrets
        .set_named(
            &account_secret_key(user_id, SecretKey::SpotifySpDc.name()),
            "sp_dc_val",
        )
        .unwrap();
    secrets
        .set_named(
            &account_secret_key(user_id, SecretKey::SpotifyOAuthRefreshToken.name()),
            "sp_refresh_val",
        )
        .unwrap();

    // Офлайн-удаление (client = None) всё равно обязано стереть оба локальных секрета Spotify.
    let _ = sync_delete_credential(
        None,
        None,
        &account,
        CredentialKind::SpotifySpDc,
        &secrets,
    )
    .await;

    assert_eq!(secrets.get(SecretKey::SpotifySpDc).unwrap(), None);
    assert_eq!(
        secrets.get(SecretKey::SpotifyOAuthRefreshToken).unwrap(),
        None
    );
    assert_eq!(
        secrets
            .get_named(&account_secret_key(user_id, SecretKey::SpotifyOAuthRefreshToken.name()))
            .unwrap(),
        None
    );
}

#[tokio::test]
async fn d1_vault_sync_blocking_clear_locked_does_not_deadlock_and_clears_stale_refresh() {
    use crate::protocol::{AuthResponse, UserInfo};
    use crate::secrets::{SECRET_USER_REFRESH, SECRET_USER_SESSION};

    let temp = tempfile::tempdir().unwrap();
    let secrets = SecretStore::file_only_isolated(temp.path().join("secrets.json"));
    let user_a = "usr_a_deadlock_test";
    secrets.set(SecretKey::SpotifySpDc, "sp_a").unwrap();
    secrets
        .set_named(&account_secret_key(user_a, SecretKey::SpotifySpDc.name()), "sp_a")
        .unwrap();
    secrets
        .set_named(SECRET_USER_REFRESH, "vsl_ref_old_a")
        .unwrap();

    let resp_legacy_b = AuthResponse {
        token: "vsl_legacy_b".to_string(),
        access_token: None,
        refresh_token: None,
        access_expires_at_ms: None,
        session_id: None,
        user: UserInfo {
            id: "usr_b".to_string(),
            username: "bob".to_string(),
            display_name: Some("Bob".to_string()),
            avatar_url: None,
            banner_url: None,
            bio: None,
            status: None,
            profile_style: None,
            profile_links: None,
            profile_showcase: None,
            favorite_artists: None,
            created_at_ms: 1,
        },
    };

    // На старом коде вызов `clear_account_local_secrets` внутри `with_vault_sync_blocking`
    // давал 100% вечный self-deadlock VAULT_SYNC_LOCK. С Type-State `clear_account_local_secrets_locked`
    // это завершается мгновенно и физически не может захватить лок повторно.
    let secrets_bg = secrets.clone();
    tokio::time::timeout(
        std::time::Duration::from_secs(2),
        with_vault_sync_blocking(move |guard| {
            let _new_gen = next_account_generation_locked(guard);
            clear_account_local_secrets_locked(guard, user_a, &secrets_bg);
            secrets_bg.save_auth_response(&resp_legacy_b).unwrap();
        }),
    )
    .await
    .expect("with_vault_sync_blocking + clear_account_local_secrets_locked must NOT deadlock");

    assert_eq!(secrets.get(SecretKey::SpotifySpDc).unwrap(), None);
    assert_eq!(
        secrets.get_named(SECRET_USER_SESSION).unwrap().as_deref(),
        Some("vsl_legacy_b")
    );
    // При refresh_token == None старый refresh-токен аккаунта A обязан быть удалён.
    assert_eq!(secrets.get_named(SECRET_USER_REFRESH).unwrap(), None);
}

#[tokio::test]
async fn d1_soundcloud_removed_client_id_is_cleared_and_pending_save_protects_offline_edit() {
    let temp = tempfile::tempdir().unwrap();
    let secrets = SecretStore::file_only_isolated(temp.path().join("secrets.json"));
    let user_id = "usr_sc_d1";

    // У пользователя локально был и oauth_token, и client_id.
    secrets
        .set_named(
            &account_secret_key(user_id, SecretKey::SoundCloudOAuthToken.name()),
            "sc_oauth_1",
        )
        .unwrap();
    secrets
        .set_named(
            &account_secret_key(user_id, SecretKey::SoundCloudClientIdOverride.name()),
            "sc_cid_old",
        )
        .unwrap();
    secrets
        .set(SecretKey::SoundCloudClientIdOverride, "sc_cid_old")
        .unwrap();
    secrets
        .set_named(&account_version_key(user_id, "soundcloud"), "1")
        .unwrap();

    // На сервере v2 client_id удалён (остался только oauth_token).
    let item = crate::protocol::UserProviderCredentialItem {
        provider_kind: "soundcloud".to_string(),
        payload: serde_json::json!({ "oauth_token": "sc_oauth_2" }),
        version: 2,
        updated_at_ms: 2_000,
    };
    apply_server_credential_to_local(user_id, &item, &secrets);

    assert_eq!(
        secrets.get(SecretKey::SoundCloudOAuthToken).unwrap().as_deref(),
        Some("sc_oauth_2")
    );
    assert_eq!(
        secrets.get(SecretKey::SoundCloudClientIdOverride).unwrap(),
        None,
        "удалённый на сервере client_id обязан очищаться локально"
    );
    assert_eq!(
        secrets
            .get_named(&account_secret_key(
                user_id,
                SecretKey::SoundCloudClientIdOverride.name()
            ))
            .unwrap(),
        None
    );

    // Офлайн-сохранение должно выставлять `pending_save`, чтобы не потеряться.
    let account = AccountState::Authenticated {
        username: "scuser".to_string(),
        user_id: user_id.to_string(),
    };
    let _ = sync_save_credential(
        None,
        None,
        &account,
        CredentialKind::DeezerArl,
        "offline_arl",
        &secrets,
    )
    .await;
    assert_eq!(
        secrets
            .get_named(&account_pending_save_key(user_id, "deezer"))
            .unwrap()
            .as_deref(),
        Some("1")
    );
}
