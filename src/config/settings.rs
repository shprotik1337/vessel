use std::fs;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use super::{
    AppPaths, HotkeyBindings, OFFICIAL_SERVER_ID, OFFICIAL_SERVER_NAME,
    active_official_server_url, has_official_servers, is_official_server_url,
    normalize_server_url, primary_official_server_url,
};

/// Экземпляр Vessel Server (не тип! тип всегда Vessel Server, это конфиг
/// подключения): id — стабильный ключ в provider_routing и в SecretStore
/// (`vessel-server:<id>`), url — базовый адрес API.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct VesselServerConfig {
    pub id: String,
    pub name: String,
    pub url: String,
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
    pub vk_music_enabled: bool,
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
    #[serde(default)]
    pub vk_proxy: Option<String>,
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
    pub show_room: bool,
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
            show_room: true,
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
            vk_music_enabled: true,
            soundcloud_client_id_override: None,
            global_hotkeys_enabled: false,
            hotkeys: HotkeyBindings::default(),
            keybindings_notice_seen: false,
            download_dir: None,
            track_cache_dir: None,
            spotify_proxy: None,
            vk_proxy: None,
            history_limit: 2000,
            users_dir_override: None,
            auto_login_user: None,
            wave_source: None,
            wave_providers: None,
            recommendation_providers: None,
            youtube_potoken_provider: None,
            spotify_playback_source: None,
            vessel_servers: if !has_official_servers() {
                Vec::new()
            } else {
                vec![VesselServerConfig {
                    id: OFFICIAL_SERVER_ID.to_string(),
                    name: OFFICIAL_SERVER_NAME.to_string(),
                    url: primary_official_server_url().to_string(),
                }]
            },
            provider_routing: if !has_official_servers() {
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
                    "vk_music".to_string(),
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
        let tmp_path = paths.config_file.with_extension("toml.tmp");
        fs::write(&tmp_path, &source)
            .with_context(|| format!("Не удалось записать {}", tmp_path.display()))?;
        if fs::rename(&tmp_path, &paths.config_file).is_err() {
            let _ = fs::remove_file(&tmp_path);
            fs::write(&paths.config_file, source)
                .with_context(|| format!("Не удалось сохранить {}", paths.config_file.display()))?;
        }
        Ok(())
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

        // Строго official-only режим: сторонние/custom серверы и ручной `"local"` роутинг вырезаются.
        self.vessel_servers
            .retain(|s| s.id == OFFICIAL_SERVER_ID);
        let default_official = active_official_server_url();
        if !default_official.is_empty() {
            if let Some(official) = self
                .vessel_servers
                .iter_mut()
                .find(|s| s.id == OFFICIAL_SERVER_ID)
            {
                let norm = normalize_server_url(&official.url);
                if !is_official_server_url(norm) {
                    official.url = default_official.to_string();
                } else if official.url != norm {
                    official.url = norm.to_string();
                }
                official.name = OFFICIAL_SERVER_NAME.to_string();
            } else {
                self.vessel_servers.push(VesselServerConfig {
                    id: OFFICIAL_SERVER_ID.to_string(),
                    name: OFFICIAL_SERVER_NAME.to_string(),
                    url: default_official.to_string(),
                });
            }
            let official_target = format!("server:{OFFICIAL_SERVER_ID}");
            self.provider_routing.clear();
            for key in [
                "soundcloud",
                "deezer",
                "yandex_music",
                "spotify",
                "youtube_music",
                "vk_music",
                "lyrics",
            ] {
                self.provider_routing
                    .insert(key.to_string(), official_target.clone());
            }
        } else {
            self.vessel_servers.clear();
            self.provider_routing.clear();
        }
        // В клиентском server-only режиме обнуляем серверные overrides и восстанавливаем все 5 платформ,
        // если в старом config.toml от v1.8.3 остались *_enabled = false после выхода из аккаунта.
        #[cfg(not(feature = "server-providers"))]
        {
            self.soundcloud_enabled = true;
            self.yandex_enabled = true;
            self.deezer_enabled = true;
            self.spotify_enabled = true;
            self.youtube_music_enabled = true;
            self.vk_music_enabled = true;
            self.spotify_proxy = None;
            self.vk_proxy = None;
            self.youtube_potoken_provider = None;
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
