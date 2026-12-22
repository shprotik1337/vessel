use serde::{Deserialize, Serialize};

/// Лёгкий конфиг исполнения провайдеров (прокси, флаги платформ, PO-token).
/// Отделён от клиентского `AppConfig`, чтобы сервер и `vessel-providers` не тянули
/// настройки десктопного UI, горячих клавиш, тем, эквалайзера и локальных путей.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct ProviderRuntimeConfig {
    pub soundcloud_enabled: bool,
    pub yandex_enabled: bool,
    pub deezer_enabled: bool,
    pub spotify_enabled: bool,
    pub youtube_music_enabled: bool,
    pub vk_music_enabled: bool,
    pub soundcloud_client_id_override: Option<String>,
    pub spotify_proxy: Option<String>,
    pub vk_proxy: Option<String>,
    pub youtube_potoken_provider: Option<String>,
    /// Источник аудио для Spotify-треков: "youtube_music" | "deezer" (None = авто).
    pub spotify_playback_source: Option<String>,
}

impl Default for ProviderRuntimeConfig {
    fn default() -> Self {
        Self {
            soundcloud_enabled: true,
            yandex_enabled: true,
            deezer_enabled: true,
            spotify_enabled: true,
            youtube_music_enabled: true,
            vk_music_enabled: true,
            soundcloud_client_id_override: None,
            spotify_proxy: None,
            vk_proxy: None,
            youtube_potoken_provider: None,
            spotify_playback_source: None,
        }
    }
}
