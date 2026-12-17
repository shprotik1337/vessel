use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use url::Url;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchProvider {
    #[default]
    All,
    #[serde(rename = "soundcloud", alias = "sound_cloud")]
    SoundCloud,
    #[serde(rename = "yandex_music", alias = "yandex")]
    YandexMusic,
    Deezer,
    Spotify,
    #[serde(rename = "youtube_music", alias = "you_tube_music")]
    YouTubeMusic,
    #[serde(rename = "vk_music", alias = "vk")]
    VkMusic,
}

impl SearchProvider {
    pub const fn next(self) -> Self {
        match self {
            Self::All => Self::SoundCloud,
            Self::SoundCloud => Self::YandexMusic,
            Self::YandexMusic => Self::Deezer,
            Self::Deezer => Self::Spotify,
            Self::Spotify => Self::YouTubeMusic,
            Self::YouTubeMusic => Self::VkMusic,
            Self::VkMusic => Self::All,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "Все",
            Self::SoundCloud => "SoundCloud",
            Self::YandexMusic => "Yandex",
            Self::Deezer => "Deezer",
            Self::Spotify => "Spotify",
            Self::YouTubeMusic => "YouTube Music",
            Self::VkMusic => "VK Музыка",
        }
    }

    pub const fn provider(self) -> Option<ProviderKind> {
        match self {
            Self::All => None,
            Self::SoundCloud => Some(ProviderKind::SoundCloud),
            Self::YandexMusic => Some(ProviderKind::YandexMusic),
            Self::Deezer => Some(ProviderKind::Deezer),
            Self::Spotify => Some(ProviderKind::Spotify),
            Self::YouTubeMusic => Some(ProviderKind::YouTubeMusic),
            Self::VkMusic => Some(ProviderKind::VkMusic),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    #[default]
    #[serde(rename = "soundcloud", alias = "sound_cloud")]
    SoundCloud,
    #[serde(rename = "yandex_music", alias = "yandex")]
    YandexMusic,
    Deezer,
    Spotify,
    #[serde(rename = "youtube_music", alias = "you_tube_music")]
    YouTubeMusic,
    #[serde(rename = "vk_music", alias = "vk")]
    VkMusic,
    Local,
}

impl ProviderKind {
    pub fn is_vk_host(host: &str) -> bool {
        let host = host.trim().to_ascii_lowercase();
        matches!(host.as_str(), "vk.com" | "m.vk.com" | "vk.ru" | "m.vk.ru")
            || host.ends_with(".vk.com")
            || host.ends_with(".vk.ru")
    }

    pub fn is_yandex_music_host(host: &str) -> bool {
        let host = host.trim().to_ascii_lowercase();
        matches!(
            host.as_str(),
            "music.yandex.ru"
                | "music.yandex.com"
                | "music.yandex.by"
                | "music.yandex.kz"
                | "music.yandex.uz"
                | "music.yandex.com.tr"
        ) || host.ends_with(".music.yandex.ru")
            || host.ends_with(".music.yandex.com")
            || host.ends_with(".music.yandex.by")
            || host.ends_with(".music.yandex.kz")
            || host.ends_with(".music.yandex.uz")
            || host.ends_with(".music.yandex.com.tr")
    }

    pub fn from_url(value: &str) -> Option<Self> {
        let host = Url::parse(value).ok()?.host_str()?.to_ascii_lowercase();
        if host == "soundcloud.com" || host.ends_with(".soundcloud.com") {
            Some(Self::SoundCloud)
        } else if Self::is_yandex_music_host(&host) {
            Some(Self::YandexMusic)
        } else if host == "deezer.com" || host.ends_with(".deezer.com") {
            Some(Self::Deezer)
        } else if host == "open.spotify.com" || host.ends_with(".spotify.com") {
            Some(Self::Spotify)
        } else if host == "music.youtube.com" || host.ends_with(".music.youtube.com") {
            Some(Self::YouTubeMusic)
        } else if Self::is_vk_host(&host) {
            Some(Self::VkMusic)
        } else {
            None
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::SoundCloud => "SoundCloud",
            Self::YandexMusic => "Yandex Music",
            Self::Deezer => "Deezer",
            Self::Spotify => "Spotify",
            Self::YouTubeMusic => "YouTube Music",
            Self::VkMusic => "VK Музыка",
            Self::Local => "На устройстве",
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SoundCloud => "soundcloud",
            Self::YandexMusic => "yandex",
            Self::Deezer => "deezer",
            Self::Spotify => "spotify",
            Self::YouTubeMusic => "youtube_music",
            Self::VkMusic => "vk_music",
            Self::Local => "local",
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlaybackCapability {
    #[default]
    Full,
    Preview { seconds: u16 },
    Unavailable { reason: String },
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

impl PlaybackCapability {
    pub const fn can_play(&self) -> bool {
        !matches!(self, Self::Unavailable { .. })
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackOrigin {
    #[default]
    Original,
    SmartShuffle,
    Autoplay,
    MyWave,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct TrackRef {
    pub provider: ProviderKind,
    pub id: String,
    pub title: String,
    pub artists: Vec<String>,
    pub duration_ms: Option<u64>,
    pub artwork_url: Option<Url>,
    pub web_url: Url,
    #[serde(default)]
    pub capability: PlaybackCapability,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub explicit: bool,
    #[serde(default)]
    pub drm: bool,
    /// Международный стандартный код записи (ISRC) — главный ключ матчинга.
    #[serde(default)]
    pub isrc: Option<String>,
    /// Происхождение трека в очереди воспроизведения
    #[serde(default)]
    pub origin: TrackOrigin,
    /// Ссылка на альбом/релиз
    #[serde(default)]
    pub album_url: Option<Url>,
    /// Название альбома/релиза
    #[serde(default)]
    pub album_title: Option<String>,
}

impl TrackRef {
    pub fn provider_key(&self) -> String {
        format!("{}:{}", self.provider.label(), self.id.trim())
    }

    pub fn canonical_key(&self) -> String {
        let artists = self
            .artists
            .iter()
            .map(|artist| normalizovat_text(artist))
            .collect::<Vec<_>>()
            .join("|");
        format!("{}::{artists}", normalizovat_text(&self.title))
    }

    pub const fn protection_badge(&self) -> Option<&'static str> {
        if self.drm { Some("DRM") } else { None }
    }

    pub fn display_artist(&self) -> String {
        if self.artists.is_empty() {
            "Неизвестный исполнитель".to_string()
        } else {
            self.artists.join(", ")
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct FollowedArtist {
    pub id: String,
    pub provider: ProviderKind,
    pub name: String,
    pub avatar_url: Option<Url>,
    pub header_image_url: Option<Url>,
    pub monthly_listeners: Option<u64>,
    pub verified: bool,
    pub added_at_ms: i64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Playlist {
    pub id: Uuid,
    pub title: String,
    pub description: String,
    pub source_url: Option<Url>,
    pub cover_url: Option<Url>,
    pub tracks: Vec<TrackRef>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    #[serde(default)]
    pub is_album: bool,
    #[serde(default)]
    pub artist_name: Option<String>,
    /// Публичный плейлист: разрешён к участию в глобальных чартах Vessel и просмотру по ID.
    /// По умолчанию `true` при создании (`Playlist::new`) и при импорте безопасных публичных
    /// плейлистов; `false` для приватных импортированных плейлистов или при ручном отключении.
    #[serde(default)]
    pub is_public: bool,
}

impl Playlist {
    pub fn new(title: impl Into<String>, now_ms: i64) -> Self {
        Self {
            id: Uuid::new_v4(),
            title: title.into(),
            description: String::new(),
            source_url: None,
            cover_url: None,
            tracks: Vec::new(),
            created_at_ms: now_ms,
            updated_at_ms: now_ms,
            is_album: false,
            artist_name: None,
            is_public: true,
        }
    }

    pub fn push_unique(&mut self, track: TrackRef) -> bool {
        let provider_key = track.provider_key();
        let canonical_key = track.canonical_key();
        if self.tracks.iter().any(|current| {
            current.provider_key() == provider_key || current.canonical_key() == canonical_key
        }) {
            return false;
        }
        self.tracks.push(track);
        true
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PlaybackSource {
    pub url: Url,
    pub headers: BTreeMap<String, String>,
    pub mime_type: Option<String>,
    pub supports_range: bool,
    pub expires_at_ms: Option<i64>,
    pub capability: PlaybackCapability,
    #[serde(default)]
    pub duration_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_length: Option<u64>,
}

fn normalizovat_text(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(provider: ProviderKind, id: &str, title: &str, artist: &str) -> TrackRef {
        TrackRef {
            provider,
            id: id.to_string(),
            title: title.to_string(),
            artists: vec![artist.to_string()],
            duration_ms: Some(180_000),
            artwork_url: None,
            web_url: Url::parse("https://example.com/track").unwrap(),
            capability: PlaybackCapability::Full,
            genres: Vec::new(),
            explicit: false,
            drm: false,
            isrc: None,
            origin: TrackOrigin::Original,
            album_url: None,
            album_title: None,
        }
    }

    #[test]
    fn provider_is_detected_from_playlist_url() {
        assert_eq!(
            ProviderKind::from_url("https://soundcloud.com/user/sets/mix"),
            Some(ProviderKind::SoundCloud)
        );
        assert_eq!(
            ProviderKind::from_url("https://music.yandex.ru/users/me/playlists/1"),
            Some(ProviderKind::YandexMusic)
        );
        assert_eq!(
            ProviderKind::from_url("https://www.deezer.com/playlist/1"),
            Some(ProviderKind::Deezer)
        );
        assert_eq!(
            ProviderKind::from_url("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M"),
            Some(ProviderKind::Spotify)
        );
        assert_eq!(
            ProviderKind::from_url("https://vk.com/music/playlist/12345_67_key"),
            Some(ProviderKind::VkMusic)
        );
        assert_eq!(
            ProviderKind::from_url("https://vk.ru/audios12345"),
            Some(ProviderKind::VkMusic)
        );
    }

    #[test]
    fn playlist_deduplicates_tracks_across_providers() {
        let mut playlist = Playlist::new("Тест", 1);
        assert!(playlist.push_unique(track(
            ProviderKind::SoundCloud,
            "1",
            "  Song Name ",
            "Artist"
        )));
        assert!(!playlist.push_unique(track(ProviderKind::Deezer, "2", "song   name", "artist")));
    }

    #[test]
    fn search_provider_cycles_all_then_each_platform() {
        assert_eq!(SearchProvider::All.next(), SearchProvider::SoundCloud);
        assert_eq!(
            SearchProvider::SoundCloud.next(),
            SearchProvider::YandexMusic
        );
        assert_eq!(SearchProvider::YandexMusic.next(), SearchProvider::Deezer);
        assert_eq!(SearchProvider::Deezer.next(), SearchProvider::Spotify);
        assert_eq!(SearchProvider::Spotify.next(), SearchProvider::YouTubeMusic);
        assert_eq!(SearchProvider::YouTubeMusic.next(), SearchProvider::VkMusic);
        assert_eq!(SearchProvider::VkMusic.next(), SearchProvider::All);
    }

    #[test]
    fn protected_tracks_have_an_explicit_drm_marker() {
        let mut value = track(ProviderKind::SoundCloud, "1", "Track", "Artist");
        value.drm = true;
        assert_eq!(value.protection_badge(), Some("DRM"));
    }

    #[test]
    fn private_playlist_url_and_title_detection() {
        assert!(is_private_external_playlist_url_str(
            "https://soundcloud.com/user/sets/mix/s-secretToken"
        ));
        assert!(is_private_external_playlist_url_str(
            "https://music.youtube.com/playlist?list=lm"
        ));
        assert!(is_private_external_playlist_url_str(
            "https://music.youtube.com/playlist?list=RDAMVMabc"
        ));
        assert!(is_private_external_playlist_url_str(
            "https://music.youtube.com/playlist?list=OLAK5UY_xyz"
        ));
        assert!(is_private_external_playlist_url_str(
            "https://music.yandex.ru/users/test/playlists/3"
        ));
        assert!(!is_private_external_playlist_url_str(
            "https://music.yandex.ru/users/test/playlists/1003"
        ));
        assert!(!is_private_external_playlist_url_str(
            "https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M"
        ));

        assert!(is_private_playlist_title("Лайки Spotify"));
        assert!(is_private_playlist_title("любимые треки"));
        assert!(is_private_playlist_title("Liked Songs"));
        assert!(!is_private_playlist_title("Вечерний вайб"));
        assert!(Playlist::new("Новый плейлист", 0).is_public);
    }
}

/// Определяет заведомо приватные/персональные внешние ссылки плейлистов,
/// которые не должны автоматически становиться публичными.
pub fn is_private_external_playlist_url(url: &Url) -> bool {
    let host = url
        .host_str()
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let lower_full = url.as_str().to_ascii_lowercase();
    if host.contains("soundcloud.com") && lower_full.contains("/s-") {
        return true;
    }
    if (host.contains("youtube.") || host.contains("youtu.be"))
        && url.query_pairs().any(|(k, v)| {
            k.eq_ignore_ascii_case("list") && is_private_youtube_list_id(v.as_ref())
        })
    {
        return true;
    }
    if host.contains("music.yandex.")
        && let Some(segments) = url.path_segments()
    {
        let segs: Vec<&str> = segments.collect();
        if segs
            .windows(2)
            .any(|w| w[0].eq_ignore_ascii_case("playlists") && w[1] == "3")
        {
            return true;
        }
    }
    false
}

/// Вариант `is_private_external_playlist_url` для сохранённой строки `source_url`.
pub fn is_private_external_playlist_url_str(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return false;
    }
    if let Ok(parsed) = Url::parse(trimmed) {
        return is_private_external_playlist_url(&parsed);
    }
    let lower = trimmed.to_ascii_lowercase();
    lower.contains("/s-") || lower.contains("/playlists/3")
}

fn is_private_youtube_list_id(list_id: &str) -> bool {
    let upper = list_id.trim().to_ascii_uppercase();
    matches!(upper.as_str(), "LM" | "WL" | "LL" | "SE" | "SS")
        || upper.starts_with("RD")
        || upper.starts_with("OLAK5UY_")
}

/// Проверяет, можно ли безопасно учитывать внешний URL плейлиста в публичных Чартах:
/// отсекает приватные ссылки (`is_private_external_playlist_url`), альбомы и неизвестные хосты.
pub fn is_shareable_external_playlist_url(url: &Url) -> bool {
    if !matches!(url.scheme(), "https" | "http") || is_private_external_playlist_url(url) {
        return false;
    }
    let host = url
        .host_str()
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let segments: Vec<&str> = url
        .path_segments()
        .map(|s| s.filter(|p| !p.is_empty()).collect())
        .unwrap_or_default();
    if segments.iter().any(|s| *s == "album") {
        return false;
    }
    if matches!(
        host.as_str(),
        "soundcloud.com" | "www.soundcloud.com" | "m.soundcloud.com"
    ) {
        return segments.len() == 3
            && segments[1] == "sets"
            && !segments[0].starts_with("s-")
            && !segments[2].starts_with("s-");
    }
    if matches!(
        host.as_str(),
        "music.youtube.com" | "www.youtube.com" | "youtube.com"
    ) {
        let list_id = if segments.first() == Some(&"playlist") {
            url.query_pairs()
                .find_map(|(k, v)| (k == "list").then(|| v.into_owned()))
        } else if segments.first() == Some(&"browse") && segments.len() == 2 {
            segments[1].strip_prefix("VL").map(str::to_string)
        } else {
            None
        };
        let Some(id) = list_id else {
            return false;
        };
        let upper = id.trim().to_ascii_uppercase();
        return !is_private_youtube_list_id(&upper)
            && !upper.starts_with("FE")
            && !upper.starts_with("MPRE");
    }
    if matches!(
        host.as_str(),
        "music.yandex.ru" | "music.yandex.com" | "music.yandex.by" | "music.yandex.kz"
    ) {
        if segments.len() == 4 && segments[0] == "users" && segments[2] == "playlists" {
            return segments[3] != "3";
        }
        return segments.len() == 2 && segments[0] == "playlists";
    }
    matches!(
        host.as_str(),
        "open.spotify.com" | "play.spotify.com" | "deezer.com" | "www.deezer.com"
    )
}

/// Названия импортированных «Любимых»/«Лайков», которые при миграции должны остаться приватными.
pub fn is_private_playlist_title(title: &str) -> bool {
    let lower = title.trim().to_lowercase();
    lower.contains("лайки") || lower.contains("liked") || lower.contains("любимые")
}
