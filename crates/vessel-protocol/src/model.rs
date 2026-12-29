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

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    #[default]
    #[serde(rename = "soundcloud", alias = "sound_cloud")]
    #[cfg_attr(feature = "ts-bindings", ts(rename = "soundcloud"))]
    SoundCloud,
    #[serde(rename = "yandex_music", alias = "yandex")]
    #[cfg_attr(feature = "ts-bindings", ts(rename = "yandex_music"))]
    YandexMusic,
    Deezer,
    Spotify,
    #[serde(rename = "youtube_music", alias = "you_tube_music")]
    #[cfg_attr(feature = "ts-bindings", ts(rename = "youtube_music"))]
    YouTubeMusic,
    #[serde(rename = "vk_music", alias = "vk")]
    #[cfg_attr(feature = "ts-bindings", ts(rename = "vk_music"))]
    VkMusic,
    Local,
}

/// Единый декларативный дескриптор музыкальной платформы (источник правды для алиасов,
/// URL-сегментов, префиксов кэша, сортировки и политик поиска — Спринт A3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProviderDescriptor {
    pub kind: ProviderKind,
    pub id: &'static str,
    pub api_segment: &'static str,
    pub aliases: &'static [&'static str],
    pub label: &'static str,
    pub site_url: &'static str,
    pub cache_prefix: &'static str,
    pub sort_order: u8,
    pub is_streaming: bool,
    pub supports_catalog_search: bool,
    pub is_metadata_only: bool,
}

pub const PROVIDER_DESCRIPTORS: &[ProviderDescriptor] = &[
    ProviderDescriptor {
        kind: ProviderKind::SoundCloud,
        id: "soundcloud",
        api_segment: "soundcloud",
        aliases: &["soundcloud", "sound_cloud", "sc"],
        label: "SoundCloud",
        site_url: "https://soundcloud.com",
        cache_prefix: "sc",
        sort_order: 0,
        is_streaming: true,
        supports_catalog_search: true,
        is_metadata_only: false,
    },
    ProviderDescriptor {
        kind: ProviderKind::YandexMusic,
        id: "yandex_music",
        api_segment: "yandex_music",
        aliases: &["yandex_music", "yandex", "ya"],
        label: "Yandex Music",
        site_url: "https://music.yandex.ru",
        cache_prefix: "ya",
        sort_order: 1,
        is_streaming: true,
        supports_catalog_search: true,
        is_metadata_only: false,
    },
    ProviderDescriptor {
        kind: ProviderKind::Deezer,
        id: "deezer",
        api_segment: "deezer",
        aliases: &["deezer", "dz"],
        label: "Deezer",
        site_url: "https://www.deezer.com",
        cache_prefix: "dz",
        sort_order: 2,
        is_streaming: true,
        supports_catalog_search: true,
        is_metadata_only: false,
    },
    ProviderDescriptor {
        kind: ProviderKind::Spotify,
        id: "spotify",
        api_segment: "spotify",
        aliases: &["spotify", "sp"],
        label: "Spotify",
        site_url: "https://open.spotify.com",
        cache_prefix: "sp",
        sort_order: 3,
        is_streaming: true,
        supports_catalog_search: false,
        is_metadata_only: true,
    },
    ProviderDescriptor {
        kind: ProviderKind::YouTubeMusic,
        id: "youtube_music",
        api_segment: "youtube_music",
        aliases: &["youtube_music", "you_tube_music", "youtube", "ytm", "yt"],
        label: "YouTube Music",
        site_url: "https://music.youtube.com",
        cache_prefix: "yt",
        sort_order: 4,
        is_streaming: true,
        supports_catalog_search: true,
        is_metadata_only: false,
    },
    ProviderDescriptor {
        kind: ProviderKind::VkMusic,
        id: "vk_music",
        api_segment: "vk_music",
        aliases: &["vk_music", "vk"],
        label: "VK Музыка",
        site_url: "https://vk.com/audio",
        cache_prefix: "vk",
        sort_order: 5,
        is_streaming: true,
        supports_catalog_search: true,
        is_metadata_only: false,
    },
    ProviderDescriptor {
        kind: ProviderKind::Local,
        id: "local",
        api_segment: "local",
        aliases: &["local", "loc"],
        label: "На устройстве",
        site_url: "file:///",
        cache_prefix: "loc",
        sort_order: 6,
        is_streaming: false,
        supports_catalog_search: false,
        is_metadata_only: false,
    },
];

impl ProviderKind {
    pub const ALL: &'static [ProviderKind] = &[
        Self::SoundCloud,
        Self::YandexMusic,
        Self::Deezer,
        Self::Spotify,
        Self::YouTubeMusic,
        Self::VkMusic,
        Self::Local,
    ];

    pub const STREAMING: &'static [ProviderKind] = &[
        Self::SoundCloud,
        Self::YandexMusic,
        Self::Deezer,
        Self::Spotify,
        Self::YouTubeMusic,
        Self::VkMusic,
    ];

    pub const fn descriptor(self) -> &'static ProviderDescriptor {
        match self {
            Self::SoundCloud => &PROVIDER_DESCRIPTORS[0],
            Self::YandexMusic => &PROVIDER_DESCRIPTORS[1],
            Self::Deezer => &PROVIDER_DESCRIPTORS[2],
            Self::Spotify => &PROVIDER_DESCRIPTORS[3],
            Self::YouTubeMusic => &PROVIDER_DESCRIPTORS[4],
            Self::VkMusic => &PROVIDER_DESCRIPTORS[5],
            Self::Local => &PROVIDER_DESCRIPTORS[6],
        }
    }

    /// Единый разбор идентификатора/алиаса провайдера (case-insensitive).
    pub fn parse(raw: &str) -> Option<Self> {
        let norm = raw.trim().to_ascii_lowercase();
        if norm.is_empty() {
            return None;
        }
        PROVIDER_DESCRIPTORS
            .iter()
            .find(|desc| {
                desc.id == norm
                    || desc.api_segment == norm
                    || desc.aliases.iter().any(|alias| *alias == norm)
            })
            .map(|desc| desc.kind)
    }

    pub fn from_cache_prefix(prefix: &str) -> Option<Self> {
        PROVIDER_DESCRIPTORS
            .iter()
            .find(|desc| desc.cache_prefix == prefix)
            .map(|desc| desc.kind)
    }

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
        } else if matches!(
            host.as_str(),
            "music.youtube.com" | "www.youtube.com" | "youtube.com" | "m.youtube.com" | "youtu.be"
        ) || host.ends_with(".music.youtube.com")
        {
            Some(Self::YouTubeMusic)
        } else if Self::is_vk_host(&host) {
            Some(Self::VkMusic)
        } else {
            None
        }
    }

    pub const fn label(self) -> &'static str {
        self.descriptor().label
    }

    pub const fn as_str(self) -> &'static str {
        self.descriptor().id
    }

    pub const fn api_segment(self) -> &'static str {
        self.descriptor().api_segment
    }
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlaybackCapability {
    #[default]
    Full,
    Preview { seconds: u16 },
    Unavailable { reason: String },
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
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
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum TrackOrigin {
    #[default]
    Original,
    SmartShuffle,
    Autoplay,
    MyWave,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct TrackRef {
    pub provider: ProviderKind,
    pub id: String,
    pub title: String,
    pub artists: Vec<String>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number | null"))]
    pub duration_ms: Option<u64>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "string | null"))]
    pub artwork_url: Option<Url>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "string"))]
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
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub isrc: Option<String>,
    /// Происхождение трека в очереди воспроизведения
    #[serde(default)]
    pub origin: TrackOrigin,
    /// Ссылка на альбом/релиз
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable, type = "string | null"))]
    pub album_url: Option<Url>,
    /// Название альбома/релиза
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub album_title: Option<String>,
    /// Платформенные идентификаторы артистов (выровнены по индексам `artists`).
    /// `None` на позиции `i` означает отсутствие ID для `artists[i]`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(type = "Array<string | null> | undefined"))]
    pub artist_ids: Vec<Option<String>>,
    /// Количество прослушиваний трека на исходной платформе (если платформа отдаёт точное число).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable, type = "number | null"))]
    pub play_count: Option<u64>,
}

/// Строгая валидация платформенного `artist_id` (защита от path/query-инъекций и мусора).
pub fn sanitize_artist_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 128
        || trimmed.contains("..")
        || trimmed.chars().any(|c| {
            c.is_control()
                || c.is_whitespace()
                || matches!(c, '/' | '\\' | '?' | '#' | '%')
        })
    {
        return None;
    }
    Some(trimmed.to_string())
}

impl TrackRef {
    pub fn artist_id_at(&self, index: usize) -> Option<&str> {
        self.artist_ids
            .get(index)
            .and_then(Option::as_deref)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }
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
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct FollowedArtist {
    pub id: String,
    pub provider: ProviderKind,
    pub name: String,
    #[cfg_attr(feature = "ts-bindings", ts(type = "string | null"))]
    pub avatar_url: Option<Url>,
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable, type = "string | null"))]
    pub header_image_url: Option<Url>,
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable, type = "number | null"))]
    pub monthly_listeners: Option<u64>,
    pub verified: bool,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub added_at_ms: i64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct Playlist {
    #[cfg_attr(feature = "ts-bindings", ts(type = "string"))]
    pub id: Uuid,
    pub title: String,
    pub description: String,
    #[cfg_attr(feature = "ts-bindings", ts(type = "string | null"))]
    pub source_url: Option<Url>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "string | null"))]
    pub cover_url: Option<Url>,
    pub tracks: Vec<TrackRef>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub created_at_ms: i64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub updated_at_ms: i64,
    #[serde(default)]
    pub is_album: bool,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub artist_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable, type = "string | null"))]
    pub author_url: Option<Url>,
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
            author_url: None,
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

    /// Пакетное добавление уникальных треков за O(N + M) вместо O(N*M) через `push_unique` в цикле.
    pub fn extend_unique(&mut self, tracks: impl IntoIterator<Item = TrackRef>) -> usize {
        let mut seen_provider: std::collections::HashSet<String> =
            std::collections::HashSet::with_capacity(self.tracks.len());
        let mut seen_canonical: std::collections::HashSet<String> =
            std::collections::HashSet::with_capacity(self.tracks.len());
        for existing in &self.tracks {
            seen_provider.insert(existing.provider_key());
            seen_canonical.insert(existing.canonical_key());
        }
        let mut added = 0usize;
        for track in tracks {
            let pkey = track.provider_key();
            let ckey = track.canonical_key();
            if seen_provider.contains(&pkey) || seen_canonical.contains(&ckey) {
                continue;
            }
            seen_provider.insert(pkey);
            seen_canonical.insert(ckey);
            self.tracks.push(track);
            added += 1;
        }
        added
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
            artist_ids: Vec::new(),
            play_count: None,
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

    #[test]
    fn provider_descriptor_table_is_consistent() {
        for &kind in ProviderKind::ALL {
            let desc = kind.descriptor();
            assert_eq!(desc.kind, kind);
            assert_eq!(ProviderKind::parse(desc.api_segment), Some(kind));
            assert_eq!(ProviderKind::parse(desc.id), Some(kind));
            assert_eq!(ProviderKind::from_cache_prefix(desc.cache_prefix), Some(kind));
            assert_eq!(kind.api_segment(), desc.api_segment);
            assert_eq!(kind.label(), desc.label);
        }
        assert_eq!(ProviderKind::parse("you_tube_music"), Some(ProviderKind::YouTubeMusic));
        assert_eq!(ProviderKind::parse("vk"), Some(ProviderKind::VkMusic));
        assert_eq!(ProviderKind::parse("yandex"), Some(ProviderKind::YandexMusic));
        assert_eq!(ProviderKind::parse("unknown_service"), None);
        assert!(!ProviderKind::STREAMING.contains(&ProviderKind::Local));
        assert_eq!(ProviderKind::STREAMING.len() + 1, ProviderKind::ALL.len());
    }

    #[test]
    fn c4_playlist_extend_unique_and_shareable_external_urls() {
        let mut pl = Playlist::new("Mix", 0);
        let mk = |id: &str| TrackRef {
            provider: ProviderKind::Deezer,
            id: id.to_string(),
            title: id.to_string(),
            artists: vec!["A".to_string()],
            duration_ms: Some(120_000),
            artwork_url: None,
            web_url: Url::parse(&format!("https://www.deezer.com/track/{id}")).unwrap(),
            capability: PlaybackCapability::Full,
            genres: Vec::new(),
            explicit: false,
            drm: false,
            isrc: None,
            origin: TrackOrigin::Original,
            album_url: None,
            album_title: None,
            artist_ids: Vec::new(),
            play_count: None,
        };
        let added1 = pl.extend_unique([mk("1"), mk("2"), mk("1"), mk("3")]);
        assert_eq!(added1, 3);
        let added2 = pl.extend_unique([mk("2"), mk("4")]);
        assert_eq!(added2, 1);
        let ids: Vec<&str> = pl.tracks.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, vec!["1", "2", "3", "4"]);

        // Shareable external playlist URL edge cases:
        assert!(is_shareable_external_playlist_url(
            &Url::parse("https://m.youtube.com/playlist?LIST=PL123456").unwrap()
        ));
        assert!(is_shareable_external_playlist_url(
            &Url::parse("https://music.yandex.uz/users/alice/playlists/1001").unwrap()
        ));
        assert!(is_shareable_external_playlist_url(
            &Url::parse("https://music.yandex.com.tr/playlists/abc-123").unwrap()
        ));
        assert!(is_shareable_external_playlist_url(
            &Url::parse("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M").unwrap()
        ));
        assert!(!is_shareable_external_playlist_url(
            &Url::parse("https://open.spotify.com/track/4cOdK2wGLETKBW3PvgPWqT").unwrap()
        ));
        assert!(!is_shareable_external_playlist_url(
            &Url::parse("https://www.deezer.com/en/track/3135556").unwrap()
        ));
    }
}

fn normalize_privacy_host(url: &Url) -> String {
    url.host_str()
        .map(|h| h.trim_end_matches('.').to_ascii_lowercase())
        .unwrap_or_default()
}

fn host_matches_domain(host: &str, domain: &str) -> bool {
    host == domain
        || (host.len() > domain.len()
            && host.ends_with(domain)
            && host.as_bytes()[host.len() - domain.len() - 1] == b'.')
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn percent_decode_strict_once(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = hex_val(bytes[i + 1])?;
            let lo = hex_val(bytes[i + 2])?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Строгое декодирование percent-encoding до 2 проходов (защита от двойного кодирования `%2533`, `s%252d...`).
fn percent_decode_strict(raw: &str) -> Option<String> {
    let first = percent_decode_strict_once(raw)?;
    if first.contains('%') {
        percent_decode_strict_once(&first)
    } else {
        Some(first)
    }
}

fn is_yandex_playlist_host(host: &str) -> bool {
    ProviderKind::is_yandex_music_host(host)
}

fn is_yandex_likes_id(seg: &str) -> bool {
    seg.trim().trim_start_matches('0') == "3"
}

fn has_private_vk_audio_playlist_in(text: &str) -> bool {
    let mut rest_all = text;
    while let Some(idx) = rest_all.find("audio_playlist") {
        let after = &rest_all[idx + "audio_playlist".len()..];
        let token = after.split(['&', '#', '?']).next().unwrap_or(after);
        if token.contains('/') || token.split('_').count() >= 3 {
            return true;
        }
        rest_all = after;
    }
    false
}

fn decoded_nonempty_segments(url: &Url) -> Option<Vec<String>> {
    let mut out = Vec::new();
    if let Some(segments) = url.path_segments() {
        for seg in segments {
            if seg.is_empty() {
                continue;
            }
            out.push(percent_decode_strict(seg)?);
        }
    }
    Some(out)
}

/// Определяет заведомо приватные/персональные внешние ссылки плейлистов,
/// которые не должны автоматически становиться публичными (`C-PRIV-01`).
pub fn is_private_external_playlist_url(url: &Url) -> bool {
    let host = normalize_privacy_host(url);
    let Some(segs) = decoded_nonempty_segments(url) else {
        // Fail-closed: битое percent-кодирование может маскировать приватный сегмент.
        return true;
    };
    let frag = match url.fragment() {
        Some(raw_frag) => match percent_decode_strict(raw_frag) {
            Some(decoded) => decoded.to_ascii_lowercase(),
            None => return true,
        },
        None => String::new(),
    };

    if host_matches_domain(&host, "soundcloud.com") {
        if segs.iter().any(|s| {
            let l = s.to_ascii_lowercase();
            l.starts_with("s-") || l.contains("/s-")
        }) {
            return true;
        }
        if url
            .query_pairs()
            .any(|(k, v)| k.eq_ignore_ascii_case("secret_token") && !v.trim().is_empty())
        {
            return true;
        }
        if frag.contains("/s-") || frag.contains("secret_token") {
            return true;
        }
    }
    if host_matches_domain(&host, "youtube.com") || host_matches_domain(&host, "youtu.be") {
        if url.query_pairs().any(|(k, v)| {
            k.eq_ignore_ascii_case("list") && is_private_youtube_list_id(v.as_ref())
        }) {
            return true;
        }
        if segs.len() >= 2 && segs[0].eq_ignore_ascii_case("browse") {
            let upper = segs[1].to_ascii_uppercase();
            if let Some(rest) = upper.strip_prefix("VL") {
                if is_private_youtube_list_id(rest) {
                    return true;
                }
            }
        }
    }
    if is_yandex_playlist_host(&host) {
        if segs
            .windows(2)
            .any(|w| w[0].eq_ignore_ascii_case("playlists") && is_yandex_likes_id(&w[1]))
        {
            return true;
        }
        if segs.len() >= 3
            && segs[0].eq_ignore_ascii_case("users")
            && segs[2].eq_ignore_ascii_case("likes")
        {
            return true;
        }
        let frag_segs: Vec<&str> = frag.split('/').filter(|p| !p.is_empty()).collect();
        if frag_segs.len() >= 3
            && frag_segs[0] == "playlist"
            && is_yandex_likes_id(frag_segs[2])
        {
            return true;
        }
    }
    if host_matches_domain(&host, "vk.com") || host_matches_domain(&host, "vk.ru") {
        if let Some(first) = segs.first() {
            let first_low = first.to_ascii_lowercase();
            if first_low == "audio" || first_low == "audios" || first_low.starts_with("audios") {
                return true;
            }
        }
        // Скрытые / доступные только по ссылке плейлисты ВК содержат секретный access_key:
        // /music/playlist/{owner}_{id}_{key}, /music/playlist/{owner}_{id}/{key}, ?access_key=, ?z=audio_playlist.../{key}
        if segs.len() >= 3
            && segs[0].eq_ignore_ascii_case("music")
            && segs[1].eq_ignore_ascii_case("playlist")
            && (segs.len() >= 4 || segs[2].contains('/') || segs[2].split('_').count() >= 3)
        {
            return true;
        }
        if url.query_pairs().any(|(k, v)| {
            if (k.eq_ignore_ascii_case("access_key")
                || k.eq_ignore_ascii_case("access_hash")
                || k.eq_ignore_ascii_case("hash"))
                && !v.trim().is_empty()
            {
                return true;
            }
            if !(k.eq_ignore_ascii_case("z") || k.eq_ignore_ascii_case("act")) {
                return false;
            }
            // Повторный проход percent-decode закрывает обход через двойное кодирование (`%252F`).
            let Some(decoded_v) = percent_decode_strict(v.as_ref()) else {
                return true;
            };
            let low = decoded_v.to_ascii_lowercase();
            if let Some(rest) = low.strip_prefix("audio_playlist") {
                rest.contains('/') || rest.split('_').count() >= 3
            } else {
                false
            }
        }) {
            return true;
        }
        if frag.contains("access_key=")
            || frag.contains("access_hash=")
            || frag.contains("hash=")
            || has_private_vk_audio_playlist_in(&frag)
        {
            return true;
        }
    }
    if matches!(host.as_str(), "open.spotify.com" | "play.spotify.com") {
        if segs.iter().any(|s| s.eq_ignore_ascii_case("collection")) {
            return true;
        }
        if url
            .query_pairs()
            .any(|(k, v)| k.eq_ignore_ascii_case("pt") && !v.trim().is_empty())
        {
            return true;
        }
    }
    if matches!(host.as_str(), "deezer.com" | "www.deezer.com" | "m.deezer.com")
        && segs
            .iter()
            .any(|s| s.eq_ignore_ascii_case("loved") || s.eq_ignore_ascii_case("profile"))
    {
        return true;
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
    let decoded = percent_decode_strict(trimmed);
    let lower = decoded.as_deref().unwrap_or(trimmed).to_ascii_lowercase();
    lower.contains("/s-")
        || lower.contains("/playlists/3")
        || lower.contains("/likes")
        || lower.contains("audios")
        || lower.contains("audio_playlist")
        || lower.contains("access_key=")
        || lower.contains("secret_token=")
        || lower.contains("list=lm")
        || lower.contains("browse/vllm")
}

fn is_private_youtube_list_id(list_id: &str) -> bool {
    let upper = list_id.trim().to_ascii_uppercase();
    matches!(upper.as_str(), "LM" | "WL" | "LL" | "SE" | "SS")
        || upper.starts_with("RD")
        || upper.starts_with("OLAK5UY_")
        || upper.starts_with("FE")
        || upper.starts_with("MPRE")
}

/// Проверяет, можно ли безопасно учитывать внешний URL плейлиста в публичных Чартах:
/// отсекает приватные ссылки (`is_private_external_playlist_url`), альбомы и неизвестные хосты.
pub fn is_shareable_external_playlist_url(url: &Url) -> bool {
    if !matches!(url.scheme(), "https" | "http") || is_private_external_playlist_url(url) {
        return false;
    }
    let host = normalize_privacy_host(url);
    let Some(segments) = decoded_nonempty_segments(url) else {
        return false;
    };
    if segments
        .iter()
        .any(|s| s.eq_ignore_ascii_case("album") || s.eq_ignore_ascii_case("albums"))
    {
        return false;
    }
    if matches!(
        host.as_str(),
        "soundcloud.com" | "www.soundcloud.com" | "m.soundcloud.com"
    ) {
        return segments.len() == 3
            && segments[1].eq_ignore_ascii_case("sets")
            && !segments[0].to_ascii_lowercase().starts_with("s-")
            && !segments[2].to_ascii_lowercase().starts_with("s-");
    }
    if matches!(
        host.as_str(),
        "music.youtube.com" | "www.youtube.com" | "youtube.com" | "m.youtube.com"
    ) {
        let list_id = if segments
            .first()
            .is_some_and(|s| s.eq_ignore_ascii_case("playlist"))
        {
            url.query_pairs()
                .find_map(|(k, v)| k.eq_ignore_ascii_case("list").then(|| v.into_owned()))
        } else if segments
            .first()
            .is_some_and(|s| s.eq_ignore_ascii_case("browse"))
            && segments.len() == 2
        {
            let upper = segments[1].to_ascii_uppercase();
            upper.strip_prefix("VL").map(str::to_string)
        } else {
            None
        };
        let Some(id) = list_id else {
            return false;
        };
        let upper = id.trim().to_ascii_uppercase();
        return !upper.is_empty() && !is_private_youtube_list_id(&upper);
    }
    if is_yandex_playlist_host(&host) {
        if segments.len() == 4
            && segments[0].eq_ignore_ascii_case("users")
            && segments[2].eq_ignore_ascii_case("playlists")
        {
            return !segments[3].trim().is_empty() && !is_yandex_likes_id(&segments[3]);
        }
        return segments.len() == 2
            && segments[0].eq_ignore_ascii_case("playlists")
            && !segments[1].trim().is_empty()
            && !is_yandex_likes_id(&segments[1]);
    }
    if matches!(
        host.as_str(),
        "vk.com" | "www.vk.com" | "m.vk.com" | "vk.ru" | "www.vk.ru" | "m.vk.ru"
    ) {
        if segments.len() == 3
            && segments[0].eq_ignore_ascii_case("music")
            && segments[1].eq_ignore_ascii_case("playlist")
        {
            let parts: Vec<&str> = segments[2].split('_').collect();
            if parts.len() == 2
                && !parts[0].starts_with('+')
                && !parts[1].starts_with('+')
                && parts[0].parse::<i64>().is_ok_and(|id| id != 0)
                && parts[1].parse::<u64>().is_ok()
            {
                return true;
            }
            return false;
        }
        if url.query_pairs().any(|(k, v)| {
            if !k.eq_ignore_ascii_case("z") {
                return false;
            }
            let low = v.to_ascii_lowercase();
            let Some(rest) = low.strip_prefix("audio_playlist") else {
                return false;
            };
            if rest.contains('/') {
                return false;
            }
            let parts: Vec<&str> = rest.split('_').collect();
            parts.len() == 2
                && !parts[0].starts_with('+')
                && !parts[1].starts_with('+')
                && parts[0].parse::<i64>().is_ok_and(|id| id != 0)
                && parts[1].parse::<u64>().is_ok()
        }) {
            return true;
        }
        return false;
    }
    if matches!(host.as_str(), "open.spotify.com" | "play.spotify.com") {
        return segments.windows(2).any(|w| {
            w[0].eq_ignore_ascii_case("playlist")
                && !w[1].is_empty()
                && w[1].chars().all(|c| c.is_ascii_alphanumeric())
        });
    }
    if matches!(host.as_str(), "deezer.com" | "www.deezer.com") {
        return segments.windows(2).any(|w| {
            w[0].eq_ignore_ascii_case("playlist")
                && !w[1].is_empty()
                && w[1].chars().all(|c| c.is_ascii_digit())
        });
    }
    false
}

/// Названия импортированных «Любимых»/«Лайков», которые при миграции должны остаться приватными.
pub fn is_private_playlist_title(title: &str) -> bool {
    let lower = title.trim().to_lowercase();
    lower.contains("лайки") || lower.contains("liked") || lower.contains("любимые")
}

/// Источник аудио-донора для metadata-only треков (Spotify).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackSourceKind {
    /// Автоматически: YouTube Music → Deezer
    Auto,
    /// Аудио через каталог YouTube Music
    YouTubeMusic,
    /// Аудио через каталог Deezer
    Deezer,
    /// Аудио через каталог SoundCloud
    SoundCloud,
}

impl PlaybackSourceKind {
    pub fn provider_kind(self) -> ProviderKind {
        match self {
            Self::Auto => ProviderKind::YouTubeMusic, // primary; реальная цепочка — chain()
            Self::YouTubeMusic => ProviderKind::YouTubeMusic,
            Self::Deezer => ProviderKind::Deezer,
            Self::SoundCloud => ProviderKind::SoundCloud,
        }
    }

    /// Человекочитаемое имя для логов и ошибок.
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Автоматически",
            Self::YouTubeMusic => "YouTube Music",
            Self::Deezer => "Deezer",
            Self::SoundCloud => "SoundCloud",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::YouTubeMusic => "youtube_music",
            Self::Deezer => "deezer",
            Self::SoundCloud => "soundcloud",
        }
    }

    pub fn from_str(value: &str) -> Option<Self> {
        match value.trim() {
            "auto" => Some(Self::Auto),
            "youtube_music" | "youtube" => Some(Self::YouTubeMusic),
            "deezer" => Some(Self::Deezer),
            "soundcloud" => Some(Self::SoundCloud),
            _ => None,
        }
    }

    /// Цепочка probing'а: Auto = Deezer → YouTube Music (разгружает YouTube IP за счёт кэша Deezer);
    /// ручные режимы — только выбранный источник.
    pub fn chain(self) -> Vec<Self> {
        match self {
            Self::Auto => vec![Self::Deezer, Self::YouTubeMusic],
            other => vec![other],
        }
    }

    /// Второй playback-каталог: для фолбэка, если первый не сработал.
    pub fn other(self) -> Self {
        match self {
            Self::YouTubeMusic => Self::Deezer,
            Self::Deezer => Self::YouTubeMusic,
            Self::SoundCloud => Self::YouTubeMusic,
            Self::Auto => Self::YouTubeMusic,
        }
    }
}
