use std::collections::BTreeMap;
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

pub use vessel_protocol::ipc::{DiscordRpcSettings, DiscordStatusFormat};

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
        let mut config: Self = toml::from_str(&source).context("Настройки повреждены")?;
        config.user_presets = config
            .user_presets
            .take()
            .map(decode_user_presets_from_toml);
        Ok(config)
    }

    pub fn save(&self, paths: &AppPaths) -> Result<()> {
        static CONFIG_SAVE_LOCK: std::sync::OnceLock<std::sync::Mutex<()>> =
            std::sync::OnceLock::new();
        let _guard = CONFIG_SAVE_LOCK
            .get_or_init(|| std::sync::Mutex::new(()))
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        paths.ensure()?;
        if let Ok(meta) = fs::symlink_metadata(&paths.config_file) {
            if meta.file_type().is_symlink() {
                anyhow::bail!(
                    "Отказано в записи конфигурации по символической ссылке: {}",
                    paths.config_file.display()
                );
            }
        }
        let mut clean = self.clone();
        clean.customization = clean.customization.take().and_then(sanitize_json_for_toml);
        clean.user_presets = clean
            .user_presets
            .take()
            .and_then(encode_user_presets_for_toml);
        let source = toml::to_string_pretty(&clean).context("Не удалось собрать настройки")?;
        let unique_tmp = paths.config_file.with_extension(format!(
            "toml.{}.{}.tmp",
            std::process::id(),
            uuid::Uuid::new_v4().simple()
        ));
        {
            use std::io::Write;
            let mut file = fs::File::create(&unique_tmp)
                .with_context(|| format!("Не удалось создать {}", unique_tmp.display()))?;
            file.write_all(source.as_bytes())
                .with_context(|| format!("Не удалось записать {}", unique_tmp.display()))?;
            file.sync_all()
                .with_context(|| format!("Не удалось синхронизировать {}", unique_tmp.display()))?;
        }
        if let Err(err) = crate::fs_util::replace_file_atomic(&unique_tmp, &paths.config_file) {
            let _ = fs::remove_file(&unique_tmp);
            return Err(err)
                .with_context(|| format!("Не удалось сохранить {}", paths.config_file.display()));
        }
        Ok(())
    }

    pub fn is_provider_enabled(&self, kind: crate::model::ProviderKind) -> bool {
        use crate::model::ProviderKind;
        match kind {
            ProviderKind::SoundCloud => self.soundcloud_enabled,
            ProviderKind::YandexMusic => self.yandex_enabled,
            ProviderKind::Deezer => self.deezer_enabled,
            ProviderKind::Spotify => self.spotify_enabled,
            ProviderKind::YouTubeMusic => self.youtube_music_enabled,
            ProviderKind::VkMusic => self.vk_music_enabled,
            ProviderKind::Local => true,
        }
    }

    pub fn set_provider_enabled(&mut self, kind: crate::model::ProviderKind, enabled: bool) {
        use crate::model::ProviderKind;
        match kind {
            ProviderKind::SoundCloud => self.soundcloud_enabled = enabled,
            ProviderKind::YandexMusic => self.yandex_enabled = enabled,
            ProviderKind::Deezer => self.deezer_enabled = enabled,
            ProviderKind::Spotify => self.spotify_enabled = enabled,
            ProviderKind::YouTubeMusic => self.youtube_music_enabled = enabled,
            ProviderKind::VkMusic => self.vk_music_enabled = enabled,
            ProviderKind::Local => {}
        }
    }

    pub fn provider_enabled_map(&self) -> BTreeMap<crate::model::ProviderKind, bool> {
        crate::model::ProviderKind::STREAMING
            .iter()
            .map(|&kind| (kind, self.is_provider_enabled(kind)))
            .collect()
    }

    /// Сбрасывает все привязанные к аккаунту настройки при выходе или смене пользователя,
    /// сохраняя аппаратные/системные предпочтения устройства (аудиовыход, пути, хоткеи).
    pub fn reset_account_preferences(&mut self) {
        let def = Self::default();
        self.customization = None;
        self.user_presets = None;
        self.recommendation_providers = None;
        self.include_playlists_in_recommendations = def.include_playlists_in_recommendations;
        self.excluded_recommendation_playlist_ids.clear();
        self.history_limit = def.history_limit;
        self.wave_source = None;
        self.wave_providers = None;
    }

    pub fn normalized(self) -> Self {
        self.normalized_with_mode(ConfigMode::ClientOfficialOnly)
    }

    pub fn normalized_with_mode(mut self, mode: ConfigMode) -> Self {
        self.customization = self.customization.take().and_then(sanitize_json_for_toml);
        self.user_presets = self
            .user_presets
            .take()
            .map(decode_user_presets_from_toml)
            .and_then(sanitize_user_presets_json);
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
        // В клиентском server-only режиме обнуляем серверные overrides и восстанавливаем все 6 платформ,
        // если в старом config.toml от v1.8.3 остались *_enabled = false после выхода из аккаунта.
        if mode == ConfigMode::ClientOfficialOnly {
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

/// Режим нормализации `AppConfig` (без поведенческой условной компиляции `#[cfg]`, ADR-0018).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigMode {
    /// Десктопный server-only клиент: все 6 платформ активны, серверные прокси-поля очищены.
    ClientOfficialOnly,
    /// Серверный режим: сохраняет серверные прокси/potoken overrides.
    ServerDirect,
}

fn default_history_limit() -> usize {
    2000
}

const MAX_TOML_JSON_DEPTH: usize = 32;

/// Удаляет `null`-значения из произвольного JSON перед сериализацией в TOML,
/// так как формат TOML не поддерживает тип `null`, с защитой от переполнения стека.
pub fn sanitize_json_for_toml(value: serde_json::Value) -> Option<serde_json::Value> {
    sanitize_json_for_toml_depth(value, 0)
}

fn sanitize_json_for_toml_depth(
    value: serde_json::Value,
    depth: usize,
) -> Option<serde_json::Value> {
    if depth >= MAX_TOML_JSON_DEPTH {
        return None;
    }
    match value {
        serde_json::Value::Null => None,
        serde_json::Value::Array(items) => {
            let cleaned: Vec<serde_json::Value> = items
                .into_iter()
                .filter_map(|v| sanitize_json_for_toml_depth(v, depth + 1))
                .collect();
            Some(serde_json::Value::Array(cleaned))
        }
        serde_json::Value::Object(map) => {
            let mut cleaned = serde_json::Map::new();
            for (k, v) in map {
                if let Some(clean_v) = sanitize_json_for_toml_depth(v, depth + 1) {
                    cleaned.insert(k, clean_v);
                }
            }
            Some(serde_json::Value::Object(cleaned))
        }
        other => Some(other),
    }
}

const EMPTY_PRESET_SLOT_KEY: &str = "__vessel_empty_slot";

fn is_empty_preset_slot_sentinel(value: &serde_json::Value) -> bool {
    matches!(
        value,
        serde_json::Value::Object(map)
            if map.len() == 1
                && map.get(EMPTY_PRESET_SLOT_KEY) == Some(&serde_json::Value::Bool(true))
    )
}

fn empty_preset_slot_sentinel() -> serde_json::Value {
    let mut map = serde_json::Map::new();
    map.insert(
        EMPTY_PRESET_SLOT_KEY.to_string(),
        serde_json::Value::Bool(true),
    );
    serde_json::Value::Object(map)
}

/// Очищает `user_presets` от вложенных `null` для совместимости с TOML,
/// сохраняя `null`-элементы верхнего уровня массива (точные индексы слотов 0..=2).
pub fn sanitize_user_presets_json(value: serde_json::Value) -> Option<serde_json::Value> {
    match value {
        serde_json::Value::Null => None,
        serde_json::Value::Array(items) => {
            let cleaned = items
                .into_iter()
                .map(|item| {
                    if item.is_null() || is_empty_preset_slot_sentinel(&item) {
                        serde_json::Value::Null
                    } else {
                        sanitize_json_for_toml_depth(item, 1).unwrap_or(serde_json::Value::Null)
                    }
                })
                .collect();
            Some(serde_json::Value::Array(cleaned))
        }
        other => sanitize_json_for_toml(other),
    }
}

/// Кодирует `null`-слоты `user_presets` в служебную таблицу-сентинел для сохранения в TOML,
/// чтобы пустые слоты не сдвигались влево после перезапуска.
fn encode_user_presets_for_toml(value: serde_json::Value) -> Option<serde_json::Value> {
    match value {
        serde_json::Value::Null => None,
        serde_json::Value::Array(items) => {
            let encoded = items
                .into_iter()
                .map(|item| {
                    if item.is_null() || is_empty_preset_slot_sentinel(&item) {
                        empty_preset_slot_sentinel()
                    } else {
                        sanitize_json_for_toml_depth(item, 1)
                            .unwrap_or_else(empty_preset_slot_sentinel)
                    }
                })
                .collect();
            Some(serde_json::Value::Array(encoded))
        }
        other => sanitize_json_for_toml(other),
    }
}

/// Восстанавливает `null` в пустых слотах `user_presets`, прочитанных из TOML.
fn decode_user_presets_from_toml(value: serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Array(items) => {
            let decoded = items
                .into_iter()
                .map(|item| {
                    if is_empty_preset_slot_sentinel(&item) {
                        serde_json::Value::Null
                    } else {
                        item
                    }
                })
                .collect();
            serde_json::Value::Array(decoded)
        }
        other => other,
    }
}

#[cfg(test)]
mod user_presets_tests {
    use super::*;

    #[test]
    fn sparse_user_presets_roundtrip_preserves_slot_indices() {
        let temp = tempfile::tempdir().unwrap();
        let paths = AppPaths::from_roots(
            temp.path().join("config"),
            temp.path().join("data"),
            temp.path().join("cache"),
        );

        let slot2 = serde_json::json!({
            "id": "user_slot_2",
            "name": "Slot 2",
            "wallpaperData": null,
            "customTrackArt": null
        });
        let config = AppConfig {
            user_presets: Some(serde_json::json!([null, slot2, null])),
            ..AppConfig::default()
        };
        config.save(&paths).unwrap();
        let loaded = AppConfig::load(&paths).unwrap();
        let presets = loaded.user_presets.as_ref().unwrap();
        let arr = presets.as_array().unwrap();
        assert_eq!(arr.len(), 3);
        assert!(arr[0].is_null());
        assert_eq!(arr[1]["id"], "user_slot_2");
        assert!(arr[1].get(EMPTY_PRESET_SLOT_KEY).is_none());
        assert!(arr[2].is_null());

        let normalized = loaded.normalized();
        let norm_arr = normalized.user_presets.unwrap();
        let norm_arr = norm_arr.as_array().unwrap();
        assert_eq!(norm_arr.len(), 3);
        assert!(norm_arr[0].is_null());
        assert_eq!(norm_arr[1]["id"], "user_slot_2");
        assert!(norm_arr[2].is_null());
    }

    #[test]
    fn all_empty_and_gap_user_presets_roundtrip() {
        let temp = tempfile::tempdir().unwrap();
        let paths = AppPaths::from_roots(
            temp.path().join("config"),
            temp.path().join("data"),
            temp.path().join("cache"),
        );

        for input in [
            serde_json::json!([null, null, null]),
            serde_json::json!([
                { "id": "user_slot_1", "name": "One" },
                null,
                { "id": "user_slot_3", "name": "Three" }
            ]),
        ] {
            let config = AppConfig {
                user_presets: Some(input.clone()),
                ..AppConfig::default()
            };
            config.save(&paths).unwrap();
            let loaded = AppConfig::load(&paths).unwrap();
            assert_eq!(loaded.user_presets, Some(input));
        }
    }

    #[test]
    fn legacy_user_presets_without_sentinel_load_unchanged() {
        let temp = tempfile::tempdir().unwrap();
        let paths = AppPaths::from_roots(
            temp.path().join("config"),
            temp.path().join("data"),
            temp.path().join("cache"),
        );
        paths.ensure().unwrap();
        fs::write(
            &paths.config_file,
            "[[user_presets]]\nid = \"legacy-1\"\nname = \"Legacy\"\n",
        )
        .unwrap();
        let loaded = AppConfig::load(&paths).unwrap();
        assert_eq!(
            loaded.user_presets,
            Some(serde_json::json!([{ "id": "legacy-1", "name": "Legacy" }]))
        );
    }
}
