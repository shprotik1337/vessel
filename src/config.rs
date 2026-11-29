use std::{fs, path::PathBuf};

use anyhow::{Context, Result};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub config_file: PathBuf,
    pub database_file: PathBuf,
    pub secrets_file: PathBuf,
    pub control_endpoint_file: PathBuf,
}

impl AppPaths {
    pub fn discover() -> Result<Self> {
        let dirs = ProjectDirs::from("dev", "vessel", "vessel")
            .context("Не удалось определить каталог данных пользователя")?;
        Ok(Self::from_roots(
            dirs.config_dir().to_path_buf(),
            dirs.data_dir().to_path_buf(),
            dirs.cache_dir().to_path_buf(),
        ))
    }

    pub fn from_roots(config_dir: PathBuf, data_dir: PathBuf, cache_dir: PathBuf) -> Self {
        Self {
            config_file: config_dir.join("config.toml"),
            database_file: data_dir.join("library.sqlite3"),
            secrets_file: data_dir.join("secrets.json"),
            control_endpoint_file: data_dir.join("control.json"),
            config_dir,
            data_dir,
            cache_dir,
        }
    }

    pub fn ensure(&self) -> Result<()> {
        for path in [&self.config_dir, &self.data_dir, &self.cache_dir] {
            fs::create_dir_all(path)
                .with_context(|| format!("Не удалось создать {}", path.display()))?;
        }
        Ok(())
    }

    /// Корень каталогов пользователей. Лежит отдельно от кода и cache,
    /// чтобы всю папку Users можно было скопировать на другой компьютер.
    pub fn users_dir(&self) -> PathBuf {
        self.data_dir.join("Users")
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct HotkeyBindings {
    pub play_pause: String,
    pub next: String,
    pub previous: String,
    pub volume_up: String,
    pub volume_down: String,
}

pub const OFFICIAL_SERVER_ID: &str = "official";
pub const OFFICIAL_SERVER_NAME: &str = "Vessel Server";
pub const OFFICIAL_SERVER_URL: &str = match option_env!("VESSEL_OFFICIAL_SERVER_URL") {
    Some(url) => url,
    None => "",
};
pub const OFFICIAL_SERVER_URL_PL: &str = match option_env!("VESSEL_OFFICIAL_SERVER_URL_PL") {
    Some(url) => url,
    None => "",
};
pub const OFFICIAL_SERVERS: &[&str] = &[OFFICIAL_SERVER_URL, OFFICIAL_SERVER_URL_PL];
pub const OFFICIAL_SERVER_TOKEN: &str = match option_env!("VESSEL_OFFICIAL_SERVER_TOKEN") {
    Some(token) => token,
    None => "",
};

static ACTIVE_SERVER_INDEX: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub fn active_official_server_url() -> &'static str {
    let idx = ACTIVE_SERVER_INDEX.load(std::sync::atomic::Ordering::Relaxed);
    if let Some(&url) = OFFICIAL_SERVERS.get(idx) {
        if !url.is_empty() {
            return url;
        }
    }
    OFFICIAL_SERVERS
        .iter()
        .copied()
        .find(|u| !u.is_empty())
        .unwrap_or(OFFICIAL_SERVER_URL)
}

pub fn set_active_official_server_index(idx: usize) {
    if idx < OFFICIAL_SERVERS.len() {
        ACTIVE_SERVER_INDEX.store(idx, std::sync::atomic::Ordering::Relaxed);
    }
}

pub async fn resolve_best_official_server_url() -> &'static str {
    let current_url = active_official_server_url();
    if current_url.is_empty() {
        return "";
    }

    let http = match reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_millis(1500))
        .timeout(std::time::Duration::from_millis(2000))
        .danger_accept_invalid_certs(true)
        .build()
    {
        Ok(c) => c,
        Err(_) => return current_url,
    };

    let current_idx = ACTIVE_SERVER_INDEX.load(std::sync::atomic::Ordering::Relaxed);
    if let Ok(resp) = http.get(format!("{current_url}/api/v1/health")).send().await {
        if resp.status().is_success() {
            return current_url;
        }
    }

    for (i, &url) in OFFICIAL_SERVERS.iter().enumerate() {
        if i == current_idx || url.is_empty() {
            continue;
        }
        if let Ok(resp) = http.get(format!("{url}/api/v1/health")).send().await {
            if resp.status().is_success() {
                ACTIVE_SERVER_INDEX.store(i, std::sync::atomic::Ordering::Relaxed);
                return url;
            }
        }
    }

    current_url
}

/// Экземпляр Vessel Server (не тип! тип всегда Vessel Server, это конфиг
/// подключения): id — стабильный ключ в provider_routing и в SecretStore
/// (`vessel-server:<id>`), url — базовый адрес API.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct VesselServerConfig {
    pub id: String,
    pub name: String,
    pub url: String,
}

impl Default for HotkeyBindings {
    fn default() -> Self {
        Self {
            play_pause: "Ctrl+Alt+Space".to_string(),
            next: "Ctrl+Alt+Right".to_string(),
            previous: "Ctrl+Alt+Left".to_string(),
            volume_up: "Ctrl+Alt+Up".to_string(),
            volume_down: "Ctrl+Alt+Down".to_string(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct AppConfig {
    pub theme: String,
    pub language: String,
    pub audio_output: Option<String>,
    pub volume_percent: u8,
    pub cover_cache_mb: u16,
    pub search_debounce_ms: u64,
    pub frame_limit: u16,
    pub onboarding_completed: bool,
    pub soundcloud_enabled: bool,
    pub yandex_enabled: bool,
    pub deezer_enabled: bool,
    pub spotify_enabled: bool,
    pub youtube_music_enabled: bool,
    pub soundcloud_client_id_override: Option<String>,
    pub global_hotkeys_enabled: bool,
    pub hotkeys: HotkeyBindings,
    pub keybindings_notice_seen: bool,
    #[serde(default)]
    pub download_dir: Option<String>,
    #[serde(default)]
    pub track_cache_dir: Option<String>,
    #[serde(default)]
    pub spotify_proxy: Option<String>,
    #[serde(default = "default_history_limit")]
    pub history_limit: usize,
    #[serde(default)]
    pub users_dir_override: Option<String>,
    #[serde(default)]
    pub auto_login_user: Option<String>,
    #[serde(default)]
    pub wave_source: Option<String>,
    #[serde(default)]
    pub wave_providers: Option<String>,
    #[serde(default)]
    pub recommendation_providers: Option<String>,
    #[serde(default)]
    pub youtube_potoken_provider: Option<String>,
    /// Источник аудио для Spotify-треков: "youtube_music" | "deezer".
    /// None = авто (цепочка Deezer → YouTube Music).
    #[serde(default)]
    pub spotify_playback_source: Option<String>,
    /// Экземпляры Vessel Server, к которым может обращаться клиент.
    #[serde(default)]
    pub vessel_servers: Vec<VesselServerConfig>,
    /// Маршрутизация «провайдер → где обрабатывать»: ключ — сегмент
    /// провайдера (`spotify`, `youtube_music`, …), значение — `local` или
    /// `server:<id>` из `vessel_servers`.
    #[serde(default)]
    pub provider_routing: std::collections::BTreeMap<String, String>,
    /// Discord Rich Presence (RPC) статус
    #[serde(default = "default_discord_rpc")]
    pub discord_rpc: bool,
    #[serde(default)]
    pub discord_rpc_client_id: Option<String>,
    /// Параметры отображения Discord Rich Presence
    #[serde(default)]
    pub discord_rpc_settings: DiscordRpcSettings,
    /// Учитывать треки из плейлистов в рекомендациях и персональных миксах
    #[serde(default = "default_include_playlists_in_recommendations")]
    pub include_playlists_in_recommendations: bool,
    /// Список ID плейлистов, исключённых из анализа музыкального вкуса
    #[serde(default)]
    pub excluded_recommendation_playlist_ids: Vec<String>,
    /// Автоматическое фоновое сохранение воспроизводимых треков в локальный кэш
    #[serde(default = "default_auto_cache")]
    pub auto_cache: bool,
    /// Автоматический кросс-платформенный поиск (YouTube Music -> Deezer -> SoundCloud) при недоступности трека
    #[serde(default = "default_auto_fallback")]
    pub auto_fallback: bool,
    /// Кастомная конфигурация темы (шрифты, цвета, положение панелей, обои)
    #[serde(default)]
    pub customization: Option<serde_json::Value>,
    /// Пользовательские сохраненные пресеты тем (слоты 1..3)
    #[serde(default)]
    pub user_presets: Option<serde_json::Value>,
}

fn default_auto_fallback() -> bool {
    true
}

fn default_auto_cache() -> bool {
    true
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DiscordStatusFormat {
    Artist,
    Title,
    ArtistTitle,
    TitleArtist,
    #[default]
    #[serde(alias = "custom")]
    App,
}

#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(default)]
pub struct DiscordRpcSettings {
    pub status_format: DiscordStatusFormat,
    pub show_time: bool,
    pub show_artwork: bool,
    pub custom_artwork_url: String,
    pub show_small_icon: bool,
    pub show_paused: bool,
    pub show_download_button: bool,
}

impl Default for DiscordRpcSettings {
    fn default() -> Self {
        Self {
            status_format: DiscordStatusFormat::App,
            show_time: true,
            show_artwork: true,
            custom_artwork_url: String::new(),
            show_small_icon: true,
            show_paused: true,
            show_download_button: true,
        }
    }
}

fn default_discord_rpc() -> bool {
    true
}

fn default_include_playlists_in_recommendations() -> bool {
    true
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: "amoled".to_string(),
            language: "ru".to_string(),
            audio_output: None,
            volume_percent: 75,
            cover_cache_mb: 96,
            search_debounce_ms: 280,
            frame_limit: 30,
            onboarding_completed: false,
            soundcloud_enabled: true,
            yandex_enabled: true,
            deezer_enabled: true,
            spotify_enabled: true,
            youtube_music_enabled: true,
            soundcloud_client_id_override: None,
            global_hotkeys_enabled: false,
            hotkeys: HotkeyBindings::default(),
            keybindings_notice_seen: false,
            download_dir: None,
            track_cache_dir: None,
            spotify_proxy: None,
            history_limit: 2000,
            users_dir_override: None,
            auto_login_user: None,
            wave_source: None,
            wave_providers: None,
            recommendation_providers: None,
            youtube_potoken_provider: None,
            spotify_playback_source: None,
            vessel_servers: if OFFICIAL_SERVER_URL.is_empty() {
                Vec::new()
            } else {
                vec![VesselServerConfig {
                    id: OFFICIAL_SERVER_ID.to_string(),
                    name: OFFICIAL_SERVER_NAME.to_string(),
                    url: OFFICIAL_SERVER_URL.to_string(),
                }]
            },
            provider_routing: if OFFICIAL_SERVER_URL.is_empty() {
                std::collections::BTreeMap::new()
            } else {
                let mut map = std::collections::BTreeMap::new();
                map.insert(
                    "soundcloud".to_string(),
                    format!("server:{OFFICIAL_SERVER_ID}"),
                );
                map.insert("deezer".to_string(), format!("server:{OFFICIAL_SERVER_ID}"));
                map.insert(
                    "yandex_music".to_string(),
                    format!("server:{OFFICIAL_SERVER_ID}"),
                );
                map.insert(
                    "spotify".to_string(),
                    format!("server:{OFFICIAL_SERVER_ID}"),
                );
                map.insert(
                    "youtube_music".to_string(),
                    format!("server:{OFFICIAL_SERVER_ID}"),
                );
                map.insert(
                    "lyrics".to_string(),
                    format!("server:{OFFICIAL_SERVER_ID}"),
                );
                map
            },
            discord_rpc: true,
            discord_rpc_client_id: None,
            discord_rpc_settings: DiscordRpcSettings::default(),
            include_playlists_in_recommendations: true,
            excluded_recommendation_playlist_ids: Vec::new(),
            auto_cache: true,
            auto_fallback: true,
            customization: None,
            user_presets: None,
        }
    }
}

impl AppConfig {
    pub fn load(paths: &AppPaths) -> Result<Self> {
        if !paths.config_file.exists() {
            return Ok(Self::default());
        }
        let source = fs::read_to_string(&paths.config_file)
            .with_context(|| format!("Не удалось прочитать {}", paths.config_file.display()))?;
        toml::from_str(&source).context("Настройки повреждены")
    }

    pub fn save(&self, paths: &AppPaths) -> Result<()> {
        paths.ensure()?;
        let mut clean = self.clone();
        clean.customization = clean.customization.take().and_then(sanitize_json_for_toml);
        clean.user_presets = clean.user_presets.take().and_then(sanitize_json_for_toml);
        let source = toml::to_string_pretty(&clean).context("Не удалось собрать настройки")?;
        fs::write(&paths.config_file, source)
            .with_context(|| format!("Не удалось сохранить {}", paths.config_file.display()))
    }

    pub fn normalized(mut self) -> Self {
        self.customization = self.customization.take().and_then(sanitize_json_for_toml);
        self.user_presets = self.user_presets.take().and_then(sanitize_json_for_toml);
        // юзер может вписать 9000 fps, но железо не обязано участвовать в этом перформансе 🤡
        self.volume_percent = self.volume_percent.min(100);
        self.cover_cache_mb = self.cover_cache_mb.clamp(16, 1024);
        self.search_debounce_ms = self.search_debounce_ms.clamp(100, 2_000);
        self.frame_limit = self.frame_limit.clamp(10, 60);
        self.soundcloud_client_id_override = self
            .soundcloud_client_id_override
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        self.history_limit = self.history_limit.clamp(500, 10_000);

        // Если при сборке задан адрес официального сервера, поддерживаем его в актуальном состоянии
        if !OFFICIAL_SERVER_URL.is_empty() {
            if let Some(official) = self
                .vessel_servers
                .iter_mut()
                .find(|s| s.id == OFFICIAL_SERVER_ID)
            {
                if official.url != OFFICIAL_SERVER_URL {
                    official.url = OFFICIAL_SERVER_URL.to_string();
                }
                official.name = OFFICIAL_SERVER_NAME.to_string();
            } else {
                self.vessel_servers.push(VesselServerConfig {
                    id: OFFICIAL_SERVER_ID.to_string(),
                    name: OFFICIAL_SERVER_NAME.to_string(),
                    url: OFFICIAL_SERVER_URL.to_string(),
                });
            }
        }
        self.vessel_servers.retain(|s| s.id != "4ec6d9b3e921694f");
        // Миграция старых хэшей официального сервера на единый official ID
        for target in self.provider_routing.values_mut() {
            if target.contains("4ec6d9b3e921694f") {
                *target = format!("server:{OFFICIAL_SERVER_ID}");
            }
        }
        // Тексты песен по умолчанию направляются на сервер (если он настроен)
        if self.vessel_servers.iter().any(|s| s.id == OFFICIAL_SERVER_ID) {
            self.provider_routing
                .entry("lyrics".to_string())
                .or_insert_with(|| format!("server:{OFFICIAL_SERVER_ID}"));
        }
        self
    }
}

fn default_history_limit() -> usize {
    2000
}

/// Удаляет `null`-значения из произвольного JSON перед сериализацией в TOML,
/// так как формат TOML не поддерживает тип `null`.
pub fn sanitize_json_for_toml(value: serde_json::Value) -> Option<serde_json::Value> {
    match value {
        serde_json::Value::Null => None,
        serde_json::Value::Array(items) => {
            let cleaned: Vec<serde_json::Value> = items
                .into_iter()
                .filter_map(sanitize_json_for_toml)
                .collect();
            Some(serde_json::Value::Array(cleaned))
        }
        serde_json::Value::Object(map) => {
            let mut cleaned = serde_json::Map::new();
            for (k, v) in map {
                if let Some(clean_v) = sanitize_json_for_toml(v) {
                    cleaned.insert(k, clean_v);
                }
            }
            Some(serde_json::Value::Object(cleaned))
        }
        other => Some(other),
    }
}

#[cfg(test)]
mod tests {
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
}
