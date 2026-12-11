use crate::{
    config::AppConfig,
    model::ProviderKind,
    protocol::UserCredentials,
    provider::{
        ProviderRegistry,
        remote::{ServerClient, ServerProvider},
    },
    secrets::{SecretKey, SecretStore},
};

#[cfg(feature = "server-providers")]
use crate::provider::{
    MusicProvider, deezer::DeezerProvider, soundcloud::SoundCloudProvider,
    spotify::SpotifyProvider, yandex::YandexProvider, youtube::YouTubeMusicProvider,
};

pub struct ProviderSetup {
    pub registry: ProviderRegistry,
    pub notices: Vec<String>,
}

/// Собирает учётные данные пользователя из SecretStore клиента — их клиент
/// передаёт Vessel Server заголовком, чтобы сервер работал под аккаунтом
/// пользователя, а не под своими сохранёнными аккаунтами.
/// Чисто локальные refresh-токены Spotify никогда не передаются на удалённый сервер.
pub fn collect_credentials(secrets: &SecretStore) -> UserCredentials {
    UserCredentials {
        soundcloud_client_id: load_secret(
            secrets,
            SecretKey::SoundCloudClientIdOverride,
            &mut Vec::new(),
        )
        .filter(|value| !value.trim().is_empty()),
        soundcloud_oauth_token: load_secret(
            secrets,
            SecretKey::SoundCloudOAuthToken,
            &mut Vec::new(),
        )
        .filter(|value| !value.trim().is_empty()),
        yandex_token: load_secret(secrets, SecretKey::YandexToken, &mut Vec::new())
            .filter(|value| !value.trim().is_empty()),
        deezer_arl: load_secret(secrets, SecretKey::DeezerArl, &mut Vec::new())
            .filter(|value| !value.trim().is_empty()),
        spotify_sp_dc: load_secret(secrets, SecretKey::SpotifySpDc, &mut Vec::new())
            .filter(|value| !value.trim().is_empty()),
        spotify_oauth_refresh: None,
        youtube_cookie: load_secret(secrets, SecretKey::YouTubeCookie, &mut Vec::new())
            .filter(|value| !value.trim().is_empty()),
        youtube_oauth_refresh: load_secret(
            secrets,
            SecretKey::YouTubeOAuthRefresh,
            &mut Vec::new(),
        )
        .filter(|value| !value.trim().is_empty()),
    }
}

/// Собирает учётные данные с учётом целевого URL сервера:
/// высокочувствительные локальные секреты (`youtube_cookie`, `youtube_oauth_refresh`)
/// передаются ТОЛЬКО на скомпилированный официальный сервер (`is_official_server_url`),
/// и никогда не утекают на произвольные/dev URL из `config.toml`.
pub fn collect_credentials_for_target(secrets: &SecretStore, target_base: &str) -> UserCredentials {
    let mut creds = collect_credentials(secrets);
    if !crate::config::is_official_server_url(target_base) {
        creds.youtube_cookie = None;
        creds.youtube_oauth_refresh = None;
        creds.spotify_oauth_refresh = None;
    }
    creds
}

/// Собирает одного провайдера из учётных данных (для Vessel Server: каждый
/// запрос строит провайдера из credentials клиента, свои аккаунты сервер не
/// хранит). YouTube Music работает и анонимно; SoundCloud может работать с
/// публичным client_id (если его нет в credentials — ошибка, серверная
/// обёртка подставит автообнаруженный ключ).
#[cfg(feature = "server-providers")]
pub fn build_provider(
    kind: ProviderKind,
    creds: &UserCredentials,
    config: &AppConfig,
) -> anyhow::Result<Box<dyn MusicProvider>> {
    let provider: Box<dyn MusicProvider> = match kind {
        ProviderKind::SoundCloud => Box::new(SoundCloudProvider::with_oauth(
            creds.soundcloud_client_id.clone().unwrap_or_default(),
            creds.soundcloud_oauth_token.clone(),
        )?),
        ProviderKind::YandexMusic => Box::new(YandexProvider::new(
            creds.yandex_token.clone().ok_or_else(|| {
                anyhow::anyhow!("Yandex Music: не передан OAuth-токен пользователя")
            })?,
        )?),
        ProviderKind::Deezer => Box::new(DeezerProvider::with_optional_arl(
            creds.deezer_arl.as_deref(),
        )?),
        ProviderKind::Spotify => Box::new(SpotifyProvider::with_proxy(
            creds
                .spotify_sp_dc
                .clone()
                .ok_or_else(|| anyhow::anyhow!("Spotify: не передан sp_dc пользователя"))?,
            config.spotify_proxy.as_deref(),
        )?),
        ProviderKind::YouTubeMusic => {
            let mut provider = YouTubeMusicProvider::new()?;
            if let Some(cookie) = creds
                .youtube_cookie
                .clone()
                .filter(|v| !v.trim().is_empty())
            {
                provider.set_cookie(Some(cookie));
            }
            if let Some(refresh) = creds
                .youtube_oauth_refresh
                .clone()
                .filter(|v| !v.trim().is_empty())
            {
                provider.set_oauth_refresh(Some(refresh));
            }
            if let Some(potoken_url) = youtube_potoken_url(config) {
                provider.set_potoken_provider(Some(potoken_url));
            }
            Box::new(provider)
        }
        ProviderKind::Local => {
            anyhow::bail!("Локальные файлы воспроизводятся напрямую без сетевого провайдера")
        }
    };
    Ok(provider)
}

/// Строит клиентский реестр провайдеров.
/// В режиме `server-only` (`allow_remote = true`) регистрируются ТОЛЬКО удалённые
/// провайдеры официального сервера (RU/EU failover) — локальные парсеры не создаются.
pub fn build_registry(
    config: &AppConfig,
    secrets: &SecretStore,
    allow_remote: bool,
) -> ProviderSetup {
    let mut registry = ProviderRegistry::default();
    let mut notices = Vec::new();

    if !allow_remote {
        #[cfg(feature = "server-providers")]
        register_local_providers(&mut registry, config, secrets, &mut notices);
        #[cfg(not(feature = "server-providers"))]
        let _ = (config, secrets, &mut notices);
        return ProviderSetup { registry, notices };
    }

    register_official_server_providers(&mut registry, config, secrets, &mut notices);
    ProviderSetup { registry, notices }
}

#[cfg(feature = "server-providers")]
fn register_local_providers(
    registry: &mut ProviderRegistry,
    config: &AppConfig,
    secrets: &SecretStore,
    notices: &mut Vec<String>,
) {
    if is_local_provider_enabled(config, ProviderKind::SoundCloud) {
        let soundcloud_key = config
            .soundcloud_client_id_override
            .clone()
            .or_else(|| load_secret(secrets, SecretKey::SoundCloudClientIdOverride, notices))
            .or_else(|| load_secret(secrets, SecretKey::SoundCloudClientId, notices))
            .unwrap_or_default();
        let oauth_token = load_secret(secrets, SecretKey::SoundCloudOAuthToken, notices)
            .filter(|value| !value.trim().is_empty());
        match SoundCloudProvider::with_oauth(soundcloud_key, oauth_token) {
            Ok(provider) => registry.register(provider),
            Err(error) => notices.push(format!("SoundCloud не настроен: {error}")),
        }
    }

    if config.yandex_enabled
        && let Some(token) =
            load_secret(secrets, SecretKey::YandexToken, notices).filter(|v| !v.trim().is_empty())
    {
        match YandexProvider::new(token) {
            Ok(provider) => registry.register(provider),
            Err(error) => notices.push(format!("Yandex Music не настроен: {error}")),
        }
    }

    if config.deezer_enabled {
        let arl = load_secret(secrets, SecretKey::DeezerArl, notices)
            .filter(|value| !value.trim().is_empty());
        match DeezerProvider::with_optional_arl(arl.as_deref()) {
            Ok(provider) => registry.register(provider),
            Err(error) => notices.push(format!("Deezer не настроен: {error}")),
        }
    }

    if config.spotify_enabled
        && let Some(sp_dc) =
            load_secret(secrets, SecretKey::SpotifySpDc, notices).filter(|v| !v.trim().is_empty())
    {
        match SpotifyProvider::with_proxy(sp_dc, config.spotify_proxy.as_deref()) {
            Ok(provider) => registry.register(provider),
            Err(error) => notices.push(format!("Spotify не настроен: {error}")),
        }
    }

    if config.youtube_music_enabled {
        match YouTubeMusicProvider::new() {
            Ok(provider) => {
                if let Some(cookie) = youtube_cookie(secrets, notices) {
                    provider.set_cookie(Some(cookie));
                }
                if let Some(refresh) = youtube_refresh(secrets, notices) {
                    provider.set_oauth_refresh(Some(refresh));
                }
                if let Some(potoken_url) = youtube_potoken_url(config) {
                    provider.set_potoken_provider(Some(potoken_url));
                }
                registry.register(provider);
            }
            Err(error) => notices.push(format!("YouTube Music не настроен: {error}")),
        }
    }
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

#[cfg(feature = "server-providers")]
fn is_local_provider_enabled(config: &AppConfig, kind: ProviderKind) -> bool {
    match kind {
        ProviderKind::SoundCloud => config.soundcloud_enabled,
        ProviderKind::YandexMusic => config.yandex_enabled,
        ProviderKind::Deezer => config.deezer_enabled,
        ProviderKind::Spotify => config.spotify_enabled,
        ProviderKind::YouTubeMusic => config.youtube_music_enabled,
        ProviderKind::Local => false,
    }
}

/// Подключает все 5 стриминг-провайдеров строго через официальный Vessel Server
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

    for kind in [
        ProviderKind::SoundCloud,
        ProviderKind::YandexMusic,
        ProviderKind::Deezer,
        ProviderKind::Spotify,
        ProviderKind::YouTubeMusic,
    ] {
        let preferred = spotify_preferred_source(config, kind);
        registry.register(ServerProvider::with_preferred_source(
            kind,
            client.clone(),
            preferred,
        ));
    }
}

fn load_secret(secrets: &SecretStore, key: SecretKey, notices: &mut Vec<String>) -> Option<String> {
    match secrets.get(key) {
        Ok(value) => value,
        Err(error) => {
            // Хранилище секретов решило стать ребусом, сервис просто не включаем и живём дальше
            notices.push(format!("Не удалось прочитать локальный ключ: {error}"));
            None
        }
    }
}

/// Cookie YouTube из SecretStore (даёт полные стримы и поиск с серверных IP).
#[cfg(feature = "server-providers")]
fn youtube_cookie(secrets: &SecretStore, notices: &mut Vec<String>) -> Option<String> {
    load_secret(secrets, SecretKey::YouTubeCookie, notices).filter(|value| !value.trim().is_empty())
}

/// OAuth refresh_token YouTube из SecretStore (для стримов после перезапуска).
#[cfg(feature = "server-providers")]
fn youtube_refresh(secrets: &SecretStore, notices: &mut Vec<String>) -> Option<String> {
    load_secret(secrets, SecretKey::YouTubeOAuthRefresh, notices)
        .filter(|value| !value.trim().is_empty())
}

/// URL potoken-провайдера (bgutil-совместимый HTTP API) из конфига.
#[cfg(feature = "server-providers")]
fn youtube_potoken_url(config: &AppConfig) -> Option<String> {
    config
        .youtube_potoken_provider
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[cfg(feature = "server-providers")]
    #[test]
    fn disabled_providers_ignore_even_existing_secrets() {
        let temp = tempfile::tempdir().unwrap();
        let secrets = SecretStore::new(temp.path().join("secrets.json"));
        secrets
            .set(SecretKey::SoundCloudClientId, "public-key")
            .unwrap();
        secrets.set(SecretKey::YandexToken, "oauth-token").unwrap();
        let config = AppConfig {
            soundcloud_enabled: false,
            yandex_enabled: false,
            ..official_test_config()
        };

        let setup = build_registry(&config, &secrets, false);

        assert!(setup.registry.get(ProviderKind::SoundCloud).is_none());
        assert!(setup.registry.get(ProviderKind::YandexMusic).is_none());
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
