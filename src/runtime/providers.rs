use crate::{
    config::AppConfig,
    model::ProviderKind,
    protocol::{UserCredentials, kind_from_segment},
    provider::{
        MusicProvider, ProviderRegistry,
        deezer::DeezerProvider,
        remote::{ServerClient, ServerProvider},
        soundcloud::SoundCloudProvider,
        spotify::SpotifyProvider,
        yandex::YandexProvider,
        youtube::YouTubeMusicProvider,
    },
    secrets::{SecretKey, SecretStore},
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

/// Собирает учётные данные ТОЛЬКО для одного явно маршрутизированного провайдера
/// при обращении к стороннему (не официальному) серверу Vessel.
/// Высокочувствительные локальные токены (`YouTubeCookie`, OAuth refresh) никогда
/// не отправляются на сторонние серверы.
pub fn collect_credentials_for_custom_server(
    secrets: &SecretStore,
    kind: ProviderKind,
) -> UserCredentials {
    let mut creds = UserCredentials::default();
    match kind {
        ProviderKind::SoundCloud => {
            creds.soundcloud_client_id = load_secret(
                secrets,
                SecretKey::SoundCloudClientIdOverride,
                &mut Vec::new(),
            )
            .filter(|value| !value.trim().is_empty());
            creds.soundcloud_oauth_token =
                load_secret(secrets, SecretKey::SoundCloudOAuthToken, &mut Vec::new())
                    .filter(|value| !value.trim().is_empty());
        }
        ProviderKind::YandexMusic => {
            creds.yandex_token = load_secret(secrets, SecretKey::YandexToken, &mut Vec::new())
                .filter(|value| !value.trim().is_empty());
        }
        ProviderKind::Deezer => {
            creds.deezer_arl = load_secret(secrets, SecretKey::DeezerArl, &mut Vec::new())
                .filter(|value| !value.trim().is_empty());
        }
        ProviderKind::Spotify => {
            creds.spotify_sp_dc = load_secret(secrets, SecretKey::SpotifySpDc, &mut Vec::new())
                .filter(|value| !value.trim().is_empty());
        }
        ProviderKind::YouTubeMusic | ProviderKind::Local => {}
    }
    creds
}

/// Собирает одного провайдера из учётных данных (для Vessel Server: каждый
/// запрос строит провайдера из credentials клиента, свои аккаунты сервер не
/// хранит). YouTube Music работает и анонимно; SoundCloud может работать с
/// публичным client_id (если его нет в credentials — ошибка, серверная
/// обёртка подставит автообнаруженный ключ).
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

pub fn build_registry(
    config: &AppConfig,
    secrets: &SecretStore,
    allow_remote: bool,
) -> ProviderSetup {
    build_registry_with_guests(config, secrets, allow_remote, &[])
}

pub fn build_registry_with_guests(
    config: &AppConfig,
    secrets: &SecretStore,
    allow_remote: bool,
    guest_providers: &[String],
) -> ProviderSetup {
    let mut registry = ProviderRegistry::default();
    let mut notices = Vec::new();

    if config.soundcloud_enabled {
        let soundcloud_key = config
            .soundcloud_client_id_override
            .clone()
            .or_else(|| load_secret(secrets, SecretKey::SoundCloudClientIdOverride, &mut notices))
            .or_else(|| load_secret(secrets, SecretKey::SoundCloudClientId, &mut notices))
            .unwrap_or_default();
        let oauth_token = load_secret(secrets, SecretKey::SoundCloudOAuthToken, &mut notices)
            .filter(|value| !value.trim().is_empty());
        match SoundCloudProvider::with_oauth(soundcloud_key, oauth_token) {
            Ok(provider) => registry.register(provider),
            Err(error) => notices.push(format!("SoundCloud не настроен: {error}")),
        }
    }

    if config.yandex_enabled
        && let Some(token) = load_secret(secrets, SecretKey::YandexToken, &mut notices)
            .filter(|value| !value.trim().is_empty())
    {
        match YandexProvider::new(token) {
            Ok(provider) => registry.register(provider),
            Err(error) => notices.push(format!("Yandex Music не настроен: {error}")),
        }
    }

    if config.deezer_enabled {
        let arl = load_secret(secrets, SecretKey::DeezerArl, &mut notices)
            .filter(|value| !value.trim().is_empty());
        match DeezerProvider::with_optional_arl(arl.as_deref()) {
            Ok(provider) => registry.register(provider),
            Err(error) => notices.push(format!("Deezer не настроен: {error}")),
        }
    }

    if config.spotify_enabled
        && let Some(sp_dc) = load_secret(secrets, SecretKey::SpotifySpDc, &mut notices)
            .filter(|value| !value.trim().is_empty())
    {
        let proxy = config.spotify_proxy.as_deref();
        match SpotifyProvider::with_proxy(sp_dc, proxy) {
            Ok(provider) => registry.register(provider),
            Err(error) => notices.push(format!("Spotify не настроен: {error}")),
        }
    }

    // YouTube Music работает анонимно, но ключи сильно расширяют возможности:
    // - cookie/OAuth: поиск и browse проходят бот-чек на серверных (DC) IP,
    //   WEB_REMIX отдаёт полные форматы вместо 1 MiB preview;
    // - potoken-провайдер (bgutil HTTP): стабильный POT там, где BotGuard
    //   mint ненадёжен (датацентровые IP, слабые VPS).
    // Один и тот же код обслуживает и локальный клиент, и Vessel Server.
    if config.youtube_music_enabled {
        match YouTubeMusicProvider::new() {
            Ok(mut provider) => {
                if let Some(cookie) = youtube_cookie(secrets, &mut notices) {
                    provider.set_cookie(Some(cookie));
                }
                if let Some(refresh) = youtube_refresh(secrets, &mut notices) {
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

    if allow_remote {
        apply_provider_routing(&mut registry, config, secrets, guest_providers, &mut notices);
    }

    ProviderSetup { registry, notices }
}

/// Подмена локальных реализаций на `ServerProvider` по `config.provider_routing`
/// (`spotify` → `"server:<id>" | "local"`). Ключ карты — сегмент из protocol.
/// Дополнительно для авторизованных онлайн-аккаунтов Vessel (наличие `vessel-user-session`),
/// если у пользователя нет личных credentials Deezer/SoundCloud, автоматически подключает
/// проверенные гостевые аккаунты с официального Vessel Server.
fn apply_provider_routing(
    registry: &mut ProviderRegistry,
    config: &AppConfig,
    secrets: &SecretStore,
    guest_providers: &[String],
    notices: &mut Vec<String>,
) {
    let mut server_routed: Vec<ProviderKind> = Vec::new();
    for (segment, target) in &config.provider_routing {
        if segment == "lyrics" {
            continue;
        }
        let Some(kind) = kind_from_segment(segment) else {
            notices.push(format!(
                "Маршрут «{segment}»: неизвестный провайдер — игнорируем"
            ));
            continue;
        };
        let is_enabled = match kind {
            ProviderKind::SoundCloud => config.soundcloud_enabled,
            ProviderKind::YandexMusic => config.yandex_enabled,
            ProviderKind::Deezer => config.deezer_enabled,
            ProviderKind::Spotify => config.spotify_enabled,
            ProviderKind::YouTubeMusic => config.youtube_music_enabled,
            ProviderKind::Local => false,
        };
        if !is_enabled {
            continue;
        }
        let Some(server_id) = target.strip_prefix("server:") else {
            continue; // "local" и пустое — локальный режим уже собран выше
        };
        let Some(server) = config.vessel_servers.iter().find(|s| s.id == server_id) else {
            notices.push(format!("Маршрут «{segment}»: Vessel Server «{server_id}» не найден — остался локальный режим"));
            continue;
        };
        let is_official = server_id == crate::config::OFFICIAL_SERVER_ID;
        let token = if is_official {
            String::new()
        } else {
            secrets
                .get_named(&format!("vessel-server:{server_id}"))
                .ok()
                .flatten()
                .unwrap_or_default()
        };
        if !is_official && token.trim().is_empty() {
            notices.push(format!(
                "Vessel Server «{server_id}»: токен доступа не найден — добавь сервер заново или впиши токен (Настройки → Сервер)"
            ));
            continue;
        }
        let server_url = if is_official {
            crate::config::resolve_official_server_url(&server.url)
        } else {
            server.url.clone()
        };
        let client_res = if is_official {
            ServerClient::official_with_secrets(&server_url, &token, Some(secrets.clone()))
        } else {
            ServerClient::custom_for_provider(&server_url, &token, Some(secrets.clone()), kind)
        };
        match client_res {
            Ok(client) => {
                crate::dlog!(
                    "[routing] {} -> ServerProvider ({} @ {})",
                    kind.label(),
                    server_id,
                    server_url
                );
                let preferred = if kind == ProviderKind::Spotify {
                    let source = config
                        .spotify_playback_source
                        .as_deref()
                        .and_then(crate::runtime::playback_resolver::PlaybackSourceKind::from_str)
                        .unwrap_or(crate::runtime::playback_resolver::PlaybackSourceKind::Auto);
                    Some(source.as_str().to_string())
                } else {
                    None
                };
                registry.register(ServerProvider::with_preferred_source(kind, client, preferred));
                server_routed.push(kind);
            }
            Err(error) => notices.push(format!("Vessel Server «{server_id}»: {error}")),
        }
    }

    // Автоматическое подключение проверенных гостевых аккаунтов Deezer, SoundCloud и Yandex Music с официального Vessel Server,
    // если у пользователя нет личных credentials соответствующего сервиса.
    if guest_providers.is_empty() {
        return;
    }

    for kind in [
        ProviderKind::Deezer,
        ProviderKind::SoundCloud,
        ProviderKind::YandexMusic,
    ] {
        let segment = crate::protocol::kind_segment(kind);
        if !guest_providers.iter().any(|g| g == segment) {
            continue;
        }
        // Если уже успешно зарегистрирован серверный маршрут в основном цикле — не дублируем
        if server_routed.contains(&kind) {
            continue;
        }
        // Если у пользователя уже есть личные ключи — работает личный аккаунт, гость не нужен
        let has_personal = match kind {
            ProviderKind::Deezer => secrets
                .get(SecretKey::DeezerArl)
                .ok()
                .flatten()
                .is_some_and(|s| !s.trim().is_empty()),
            ProviderKind::SoundCloud => {
                secrets
                    .get(SecretKey::SoundCloudOAuthToken)
                    .ok()
                    .flatten()
                    .is_some_and(|s| !s.trim().is_empty())
                    || secrets
                        .get(SecretKey::SoundCloudClientIdOverride)
                        .ok()
                        .flatten()
                        .is_some_and(|s| !s.trim().is_empty())
            }
            ProviderKind::YandexMusic => secrets
                .get(SecretKey::YandexToken)
                .ok()
                .flatten()
                .is_some_and(|s| !s.trim().is_empty()),
            _ => true,
        };
        if has_personal {
            continue;
        }

        let configured_url = config
            .vessel_servers
            .iter()
            .find(|s| s.id == crate::config::OFFICIAL_SERVER_ID)
            .map(|s| s.url.as_str())
            .unwrap_or("");
        let server_url = crate::config::resolve_official_server_url(configured_url);
        if server_url.is_empty() {
            continue;
        }
        if let Ok(client) =
            ServerClient::official_with_secrets(&server_url, "", Some(secrets.clone()))
        {
            crate::dlog!(
                "[guest-routing] {} -> Guest ServerProvider ({})",
                kind.label(),
                server_url
            );
            registry.register(ServerProvider::with_preferred_source(kind, client, None));
        }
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
fn youtube_cookie(secrets: &SecretStore, notices: &mut Vec<String>) -> Option<String> {
    load_secret(secrets, SecretKey::YouTubeCookie, notices).filter(|value| !value.trim().is_empty())
}

/// OAuth refresh_token YouTube из SecretStore (для стримов после перезапуска).
fn youtube_refresh(secrets: &SecretStore, notices: &mut Vec<String>) -> Option<String> {
    load_secret(secrets, SecretKey::YouTubeOAuthRefresh, notices)
        .filter(|value| !value.trim().is_empty())
}

/// URL potoken-провайдера (bgutil-совместимый HTTP API) из конфига.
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
            ..AppConfig::default()
        };

        let setup = build_registry(&config, &secrets, true);

        assert!(
            setup
                .registry
                .get(crate::model::ProviderKind::SoundCloud)
                .is_none()
        );
        assert!(
            setup
                .registry
                .get(crate::model::ProviderKind::YandexMusic)
                .is_none()
        );
    }

    #[cfg(test)]
    fn routing_config() -> AppConfig {
        AppConfig {
            vessel_servers: vec![crate::config::VesselServerConfig {
                id: "s1".to_string(),
                name: "Home Server".to_string(),
                url: "http://127.0.0.1:7710".to_string(),
            }],
            provider_routing: std::collections::BTreeMap::from([(
                "soundcloud".to_string(),
                "server:s1".to_string(),
            )]),
            ..AppConfig::default()
        }
    }

    #[test]
    fn provider_routing_replaces_local_with_server_provider() {
        let temp = tempfile::tempdir().unwrap();
        let secrets = SecretStore::file_only(temp.path().join("secrets.json"));
        secrets
            .set_named("vessel-server:s1", "super-secret-token")
            .unwrap();
        let config = routing_config();

        let setup = build_registry(&config, &secrets, true);
        let provider = setup
            .registry
            .get(crate::model::ProviderKind::SoundCloud)
            .expect("SoundCloud обязан появиться как remote");
        assert!(
            provider.attribution().label.contains("Vessel Server"),
            "атрибуция remote-провайдера: {}",
            provider.attribution().label
        );

        // allow_remote=false (режим самого Vessel Server) — remote не подключается
        let setup = build_registry(&config, &secrets, false);
        assert!(
            !setup
                .registry
                .get(crate::model::ProviderKind::SoundCloud)
                .unwrap()
                .is_remote()
        );
    }

    #[test]
    fn provider_routing_missing_server_keeps_local_and_warns() {
        let temp = tempfile::tempdir().unwrap();
        let secrets = SecretStore::file_only(temp.path().join("secrets.json"));
        let mut config = routing_config();
        config
            .provider_routing
            .insert("spotify".to_string(), "server:nope".to_string());

        let setup = build_registry(&config, &secrets, true);
        assert!(
            setup
                .notices
                .iter()
                .any(|n| n.contains("nope") && n.contains("не найден")),
            "ожидали предупреждение: {:?}",
            setup.notices
        );
    }

    #[test]
    fn runtime_sync_config_switches_providers_live() {
        let temp = tempfile::tempdir().unwrap();
        let secrets = SecretStore::file_only(temp.path().join("secrets.json"));
        secrets
            .set_named("vessel-server:s1", "super-secret-token")
            .unwrap();
        let storage = crate::storage::Storage::new(temp.path().join("storage.sqlite3"));
        storage.initialize().unwrap();

        let initial_config = AppConfig {
            provider_routing: std::collections::BTreeMap::new(),
            ..AppConfig::default()
        };
        let mut runtime = crate::runtime::Runtime::new(&initial_config, &secrets, storage);

        // По умолчанию YouTube Music локальный
        let initial_yt = runtime
            .provider_registry()
            .get(crate::model::ProviderKind::YouTubeMusic)
            .expect("YouTube Music должен быть зарегистрирован");
        assert!(
            !initial_yt.is_remote(),
            "Изначально провайдер должен быть локальным"
        );

        // Переключаем YouTube Music на сервер
        let mut server_config = routing_config();
        server_config
            .provider_routing
            .insert("youtube_music".to_string(), "server:s1".to_string());
        runtime.sync_config(&server_config);

        let remote_yt = runtime
            .provider_registry()
            .get(crate::model::ProviderKind::YouTubeMusic)
            .expect("YouTube Music должен быть зарегистрирован после sync");
        assert!(
            remote_yt.is_remote(),
            "После sync_config провайдер обязан стать удалённым (ServerProvider)"
        );

        // Переключаем обратно на local
        let mut local_config = AppConfig::default();
        local_config
            .provider_routing
            .insert("youtube_music".to_string(), "local".to_string());
        runtime.sync_config(&local_config);

        let back_yt = runtime
            .provider_registry()
            .get(crate::model::ProviderKind::YouTubeMusic)
            .expect("YouTube Music должен быть зарегистрирован после возврата");
        assert!(
            !back_yt.is_remote(),
            "После sync_config с local провайдер обязан снова стать локальным"
        );
    }
}
