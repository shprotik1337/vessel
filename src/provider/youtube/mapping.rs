use serde_json::Value;
use url::Url;

use crate::{
    model::{PlaybackCapability, ProviderKind, TrackRef},
    provider::{CollectionItem, CollectionKind},
};

/// Маппит трек из search/browse-ответа с обложкой.
pub fn normalize_track(
    video_id: &str,
    title: &str,
    artists: Vec<String>,
    duration_ms: Option<u64>,
    thumbnail: Option<&Value>,
) -> TrackRef {
    let artwork_url = thumbnail
        .and_then(|t| t.get("thumbnails"))
        .and_then(Value::as_array)
        .and_then(|items| items.last())
        .and_then(|last| last.get("url"))
        .and_then(Value::as_str)
        .and_then(|url| {
            let mut url = url.to_string();
            if url.starts_with("//") {
                url.insert_str(0, "https:");
            }
            Url::parse(&url).ok()
        });

    let web_url = Url::parse(&format!("https://music.youtube.com/watch?v={video_id}"))
        .unwrap_or_else(|_| Url::parse("https://music.youtube.com").unwrap());

    TrackRef {
        provider: ProviderKind::YouTubeMusic,
        id: video_id.to_string(),
        title: if title.trim().is_empty() {
            "Без названия".to_string()
        } else {
            title.to_string()
        },
        artists,
        duration_ms,
        artwork_url,
        web_url,
        capability: PlaybackCapability::Full,
        genres: Vec::new(),
        explicit: false,
        drm: false,
        isrc: None,
        origin: crate::model::TrackOrigin::Original,
        album_url: None,
        album_title: None,
    }
}

/// Маппит коллекцию из browse-ответа.
pub fn normalize_collection(
    browse_id: &str,
    title: &str,
    subtitle: &str,
    kind: CollectionKind,
    thumbnail: Option<&Value>,
    track_count: usize,
) -> CollectionItem {
    let artwork_url = thumbnail
        .and_then(|t| t.get("thumbnails"))
        .and_then(Value::as_array)
        .and_then(|items| items.last())
        .and_then(|last| last.get("url"))
        .and_then(Value::as_str)
        .and_then(|url| {
            let mut url = url.to_string();
            if url.starts_with("//") {
                url.insert_str(0, "https:");
            }
            Url::parse(&url).ok()
        });

    let web_url = Url::parse(&format!("https://music.youtube.com/browse/{browse_id}"))
        .unwrap_or_else(|_| Url::parse("https://music.youtube.com").unwrap());

    CollectionItem {
        kind,
        provider: ProviderKind::YouTubeMusic,
        id: browse_id.to_string(),
        title: title.to_string(),
        subtitle: subtitle.to_string(),
        artwork_url,
        web_url,
        track_count,
    }
}

/// Извлекает название и URL альбома из `flexColumns` элемента `musicResponsiveListItemRenderer`
/// по `MUSIC_PAGE_TYPE_ALBUM` в `runs` (работает в поиске, плейлистах и профиле артиста).
pub fn extract_album_from_flex_columns(columns: &[Value]) -> (Option<String>, Option<Url>) {
    for column in columns {
        let Some(runs) = column
            .pointer("/musicResponsiveListItemFlexColumnRenderer/text/runs")
            .and_then(Value::as_array)
        else {
            continue;
        };
        for run in runs {
            let page_type = run
                .pointer("/navigationEndpoint/browseEndpoint/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType")
                .and_then(Value::as_str);
            if page_type == Some("MUSIC_PAGE_TYPE_ALBUM") {
                let title = run
                    .get("text")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
                let url = run
                    .pointer("/navigationEndpoint/browseEndpoint/browseId")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|id| !id.is_empty() && !id.chars().any(char::is_whitespace))
                    .and_then(|id| Url::parse(&format!("https://music.youtube.com/browse/{id}")).ok());
                if title.is_some() || url.is_some() {
                    return (title, url);
                }
            }
        }
    }
    (None, None)
}
