use crate::{
    config::AppConfig,
    model::ProviderKind,
    provider::ProviderRegistry,
    remote::{ServerClient, ServerProvider},
    secrets::SecretStore,
};

pub use crate::credentials::{collect_credentials, collect_credentials_for_target};

pub struct ProviderSetup {
    pub registry: ProviderRegistry,
    pub notices: Vec<String>,
}

/// Строит клиентский реестр провайдеров.
/// В режиме `server-only` (`allow_remote = true`) регистрируются ТОЛЬКО удалённые
/// провайдеры официального сервера (RU/PL/EU failover) — локальные парсеры не создаются.
pub fn build_registry(
    config: &AppConfig,
    secrets: &SecretStore,
    allow_remote: bool,
) -> ProviderSetup {
    let mut registry = ProviderRegistry::default();
    let mut notices = Vec::new();

    if !allow_remote {
        let _ = (config, secrets, &mut notices);
        return ProviderSetup { registry, notices };
    }

    register_official_server_providers(&mut registry, config, secrets, &mut notices);
    ProviderSetup { registry, notices }
}

fn spotify_preferred_source(config: &AppConfig, kind: ProviderKind) -> Option<String> {
    if kind == ProviderKind::Spotify {
        let source = config
            .spotify_playback_source
            .as_deref()
            .and_then(crate::runtime::playback_resolver::PlaybackSourceKind::from_str)
            .unwrap_or(crate::runtime::playback_resolver::PlaybackSourceKind::Auto);
        Some(source.as_str().to_string())
    } else {
        None
    }
}

/// Подключает все 6 стриминг-провайдеров строго через официальный Vessel Server
/// (не отсекая старые *_enabled = false флаги из конфига v1.8.3).
fn register_official_server_providers(
    registry: &mut ProviderRegistry,
    config: &AppConfig,
    secrets: &SecretStore,
    notices: &mut Vec<String>,
) {
    let configured_url = config
        .vessel_servers
        .iter()
        .find(|s| s.id == crate::config::OFFICIAL_SERVER_ID)
        .map(|s| s.url.as_str())
        .unwrap_or("");
    let server_url = crate::config::resolve_official_server_url(configured_url);
    if server_url.is_empty() {
        return;
    }

    let Ok(client) = ServerClient::official_with_secrets(&server_url, "", Some(secrets.clone()))
    else {
        notices.push("Официальный Vessel Server недоступен для инициализации".to_string());
        return;
    };

    for &kind in ProviderKind::STREAMING {
        let preferred = spotify_preferred_source(config, kind);
        registry.register(ServerProvider::with_preferred_source(
            kind,
            client.clone(),
            preferred,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::SecretKey;

    fn official_test_config() -> AppConfig {
        AppConfig {
            vessel_servers: vec![crate::config::VesselServerConfig {
                id: crate::config::OFFICIAL_SERVER_ID.to_string(),
                name: crate::config::OFFICIAL_SERVER_NAME.to_string(),
                url: "https://vessel.example.test".to_string(),
            }],
            provider_routing: std::collections::BTreeMap::new(),
            ..AppConfig::default()
        }
    }

    #[test]
    fn official_server_ignores_stale_disabled_flags_from_upgrade() {
        let temp = tempfile::tempdir().unwrap();
        let secrets = SecretStore::file_only(temp.path().join("secrets.json"));
        let config = AppConfig {
            soundcloud_enabled: false,
            yandex_enabled: false,
            deezer_enabled: false,
            spotify_enabled: false,
            youtube_music_enabled: false,
            ..official_test_config()
        };

        let setup = build_registry(&config, &secrets, true);
        for kind in [
            ProviderKind::SoundCloud,
            ProviderKind::YandexMusic,
            ProviderKind::Deezer,
            ProviderKind::Spotify,
            ProviderKind::YouTubeMusic,
        ] {
            let p = setup
                .registry
                .get(kind)
                .expect("все 5 официальных провайдеров обязаны регистрироваться при апгрейде с v1.8.3");
            assert!(p.is_remote());
        }
    }

    #[test]
    fn client_registry_never_registers_local_streaming_providers() {
        let temp = tempfile::tempdir().unwrap();
        let secrets = SecretStore::file_only(temp.path().join("secrets.json"));
        secrets.set(SecretKey::YandexToken, "oauth-token").unwrap();
        secrets.set(SecretKey::DeezerArl, "deezer-arl").unwrap();
        secrets.set(SecretKey::SpotifySpDc, "sp-dc").unwrap();

        let config = AppConfig {
            vessel_servers: Vec::new(),
            provider_routing: std::collections::BTreeMap::new(),
            ..AppConfig::default()
        };
        let setup = build_registry(&config, &secrets, true);
        if crate::config::active_official_server_url().is_empty() {
            assert!(setup.registry.get(ProviderKind::YouTubeMusic).is_none());
            assert!(setup.registry.get(ProviderKind::SoundCloud).is_none());
            assert!(setup.registry.get(ProviderKind::YandexMusic).is_none());
            assert!(setup.registry.get(ProviderKind::Deezer).is_none());
            assert!(setup.registry.get(ProviderKind::Spotify).is_none());
        } else {
            assert!(
                setup
                    .registry
                    .get(ProviderKind::YouTubeMusic)
                    .unwrap()
                    .is_remote()
            );
        }
    }

    #[test]
    fn official_server_registers_remote_providers_and_always_registers_spotify() {
        let temp = tempfile::tempdir().unwrap();
        let secrets = SecretStore::file_only(temp.path().join("secrets.json"));
        let config = AppConfig {
            spotify_enabled: false,
            ..official_test_config()
        };

        let setup = build_registry(&config, &secrets, true);
        let yt = setup
            .registry
            .get(ProviderKind::YouTubeMusic)
            .expect("YouTube Music должен быть зарегистрирован через сервер");
        assert!(yt.is_remote());
        let sp = setup
            .registry
            .get(ProviderKind::Spotify)
            .expect("Spotify всегда регистрируется через официальный сервер");
        assert!(sp.is_remote());
    }
}
