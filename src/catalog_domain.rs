//! Доменная логика каталога, поиска коллекций, Wikipedia-справки и подготовки запросов к волне.
//!
//! Вынесена из `apps/vessel-gui/src-tauri/src/commands/catalog.rs` (Спринт B6-1),
//! чтобы Tauri-слой оставался тонким адаптером IPC, а вся бизнес-логика тестировалась в `vessel-core`.

use std::fmt::Write;

use crate::{
    community_domain::is_local_or_file_track,
    model::{ProviderKind, SearchProvider, TrackRef},
    provider::{CollectionItem, CollectionKind},
};

/// Порядок и состав платформ по умолчанию для каталога/рекомендаций (без `Local`).
pub const DEFAULT_CATALOG_PROVIDERS: [ProviderKind; 6] = [
    ProviderKind::YouTubeMusic,
    ProviderKind::Deezer,
    ProviderKind::YandexMusic,
    ProviderKind::VkMusic,
    ProviderKind::SoundCloud,
    ProviderKind::Spotify,
];

/// Порядок платформ для поиска коллекций (без Spotify — metadata-only без публичных карточек).
pub const COLLECTION_SEARCH_PROVIDERS: [ProviderKind; 5] = [
    ProviderKind::YouTubeMusic,
    ProviderKind::Deezer,
    ProviderKind::YandexMusic,
    ProviderKind::VkMusic,
    ProviderKind::SoundCloud,
];

/// Имена default-провайдеров в wire-формате сервера (`wave_start` / `wave_next` / `track_station`).
pub const DEFAULT_PROVIDER_STRINGS: [&str; 6] = [
    "soundcloud",
    "yandex_music",
    "deezer",
    "youtube_music",
    "vk_music",
    "spotify",
];

/// Разбирает пользовательский фильтр провайдера поиска.
/// Возвращает `Ok(None)` для `spotify` (трековый поиск по Spotify отключён).
pub fn parse_search_provider(raw: Option<&str>) -> Result<Option<SearchProvider>, String> {
    match raw {
        None | Some("all") => Ok(Some(SearchProvider::All)),
        Some("soundcloud" | "sound_cloud") => Ok(Some(SearchProvider::SoundCloud)),
        Some("yandex" | "yandex_music") => Ok(Some(SearchProvider::YandexMusic)),
        Some("deezer") => Ok(Some(SearchProvider::Deezer)),
        Some("spotify") => Ok(None),
        Some("youtube" | "youtube_music" | "you_tube_music") => Ok(Some(SearchProvider::YouTubeMusic)),
        Some("vk" | "vk_music") => Ok(Some(SearchProvider::VkMusic)),
        Some(other) => Err(format!("неизвестный провайдер: {other}")),
    }
}

/// Разбирает тип коллекции (`playlist` | `album` | `artist`).
pub fn parse_collection_kind(raw: &str) -> Result<CollectionKind, String> {
    match raw {
        "playlists" | "playlist" => Ok(CollectionKind::Playlist),
        "albums" | "album" => Ok(CollectionKind::Album),
        "artists" | "artist" => Ok(CollectionKind::Artist),
        other => Err(format!("неизвестный тип коллекции: {other}")),
    }
}

/// Выбирает список провайдеров для `search_collections` с учётом фильтров и типа коллекции.
pub fn select_collection_providers(
    kind: CollectionKind,
    target_kind: Option<ProviderKind>,
    filter_kinds: Option<Vec<ProviderKind>>,
    is_available: impl Fn(ProviderKind) -> bool,
) -> Vec<ProviderKind> {
    if let Some(tk) = target_kind {
        return if tk != ProviderKind::Spotify && is_available(tk) {
            vec![tk]
        } else {
            Vec::new()
        };
    }
    if kind == CollectionKind::Artist {
        return COLLECTION_SEARCH_PROVIDERS
            .into_iter()
            .filter(|k| is_available(*k))
            .collect();
    }
    match filter_kinds {
        Some(explicit) => explicit
            .into_iter()
            .filter(|k| *k != ProviderKind::Spotify && is_available(*k))
            .collect(),
        None => COLLECTION_SEARCH_PROVIDERS
            .into_iter()
            .filter(|k| is_available(*k))
            .collect(),
    }
}

/// Фильтрует пустые карточки коллекций, ограничивает размер на платформу и делает round-robin интерливинг.
pub fn filter_and_interleave_collections(
    raw_results: Vec<Vec<CollectionItem>>,
    take_count: usize,
) -> Vec<CollectionItem> {
    let results: Vec<Vec<CollectionItem>> = raw_results
        .into_iter()
        .map(|list| {
            list.into_iter()
                .filter(|item| {
                    item.kind == CollectionKind::Artist
                        || item.track_count != 0
                        || !item.title.is_empty()
                })
                .take(take_count)
                .collect()
        })
        .collect();
    let max_len = results.iter().map(|r| r.len()).max().unwrap_or(0);
    let mut items = Vec::with_capacity(results.iter().map(|r| r.len()).sum());
    for idx in 0..max_len {
        for list in &results {
            if let Some(item) = list.get(idx) {
                items.push(item.clone());
            }
        }
    }
    items
}

/// Собирает нелокальные `liked_tracks` (лимит `max_liked`) и `seed_tracks` (лимит `max_seeds`).
pub fn collect_wave_seeds(
    library: &[TrackRef],
    history_tracks: &[TrackRef],
    max_liked: usize,
    max_seeds: usize,
) -> (Vec<TrackRef>, Vec<TrackRef>) {
    let liked_tracks: Vec<TrackRef> = library
        .iter()
        .filter(|t| !is_local_or_file_track(t))
        .take(max_liked)
        .cloned()
        .collect();

    let mut seed_tracks: Vec<TrackRef> = Vec::with_capacity(max_seeds);
    for t in history_tracks {
        if !is_local_or_file_track(t) && seed_tracks.len() < max_seeds {
            seed_tracks.push(t.clone());
        }
    }
    if seed_tracks.len() < max_seeds {
        for t in library {
            if !is_local_or_file_track(t) && !seed_tracks.iter().any(|s| s.id == t.id && s.provider == t.provider) {
                seed_tracks.push(t.clone());
                if seed_tracks.len() >= max_seeds {
                    break;
                }
            }
        }
    }
    (liked_tracks, seed_tracks)
}

/// Возвращает список wire-имён провайдеров с безопасным fallback на `DEFAULT_PROVIDER_STRINGS`.
pub fn normalize_wave_provider_strings(configured: Option<Vec<String>>) -> Vec<String> {
    match configured {
        Some(list) if !list.is_empty() => list,
        _ => DEFAULT_PROVIDER_STRINGS
            .iter()
            .map(|s| (*s).to_string())
            .collect(),
    }
}

/// RFC 3986 percent-encoding одного сегмента пути Wikipedia REST API.
pub fn percent_encode_wiki_segment(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for &b in input.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// Проверяет, что URL редиректа Wikipedia строго остаётся на ожидаемом домене и summary-маршруте.
pub fn is_safe_wiki_redirect(next: &url::Url, expected_host: &str) -> bool {
    next.scheme() == "https"
        && next
            .host_str()
            .is_some_and(|h| h.eq_ignore_ascii_case(expected_host))
        && next.port().is_none()
        && next.username().is_empty()
        && next.password().is_none()
        && next.path().starts_with("/api/rest_v1/page/summary/")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{PlaybackCapability, TrackOrigin};

    fn make_track(provider: ProviderKind, id: &str, url_str: &str) -> TrackRef {
        TrackRef {
            provider,
            id: id.to_string(),
            title: format!("Track {id}"),
            artists: vec!["Artist".to_string()],
            duration_ms: Some(120_000),
            artwork_url: None,
            web_url: url::Url::parse(url_str).unwrap(),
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
    fn search_provider_and_wiki_redirect_validation() {
        assert_eq!(parse_search_provider(Some("all")), Ok(Some(SearchProvider::All)));
        assert_eq!(parse_search_provider(Some("spotify")), Ok(None));
        assert_eq!(
            parse_search_provider(Some("vk_music")),
            Ok(Some(SearchProvider::VkMusic))
        );
        assert!(parse_search_provider(Some("bogus")).is_err());

        assert_eq!(percent_encode_wiki_segment("Кино / Tsoi"), "%D0%9A%D0%B8%D0%BD%D0%BE%20%2F%20Tsoi");
        let ok = url::Url::parse("https://ru.wikipedia.org/api/rest_v1/page/summary/Test").unwrap();
        let bad_host = url::Url::parse("https://evil.example/api/rest_v1/page/summary/Test").unwrap();
        let bad_path = url::Url::parse("https://ru.wikipedia.org/wiki/Test").unwrap();
        assert!(is_safe_wiki_redirect(&ok, "ru.wikipedia.org"));
        assert!(!is_safe_wiki_redirect(&bad_host, "ru.wikipedia.org"));
        assert!(!is_safe_wiki_redirect(&bad_path, "ru.wikipedia.org"));
    }

    #[test]
    fn collect_wave_seeds_excludes_local_and_deduplicates() {
        let local = make_track(ProviderKind::Local, "l1", "file:///C:/a.mp3");
        let yt = make_track(ProviderKind::YouTubeMusic, "y1", "https://music.youtube.com/watch?v=1");
        let dz = make_track(ProviderKind::Deezer, "d1", "https://www.deezer.com/track/1");
        let (liked, seeds) = collect_wave_seeds(&[local.clone(), yt.clone(), dz.clone()], &[local, yt.clone()], 60, 30);
        assert_eq!(liked.len(), 2);
        assert_eq!(seeds.len(), 2);
        assert_eq!(seeds[0].id, "y1");
        assert_eq!(seeds[1].id, "d1");
    }

    #[test]
    fn collection_selection_excludes_spotify_and_interleaves() {
        let selected = select_collection_providers(
            CollectionKind::Playlist,
            None,
            Some(vec![ProviderKind::Spotify, ProviderKind::Deezer, ProviderKind::VkMusic]),
            |_| true,
        );
        assert_eq!(selected, vec![ProviderKind::Deezer, ProviderKind::VkMusic]);

        let mk = |p, id: &str| CollectionItem {
            kind: CollectionKind::Playlist,
            provider: p,
            id: id.to_string(),
            title: id.to_string(),
            subtitle: String::new(),
            artwork_url: None,
            web_url: url::Url::parse("https://example.com").unwrap(),
            track_count: 1,
        };
        let merged = filter_and_interleave_collections(
            vec![
                vec![mk(ProviderKind::Deezer, "d1"), mk(ProviderKind::Deezer, "d2")],
                vec![mk(ProviderKind::VkMusic, "v1")],
            ],
            6,
        );
        let ids: Vec<_> = merged.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, vec!["d1", "v1", "d2"]);
    }
}
