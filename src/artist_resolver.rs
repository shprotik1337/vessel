//! Доменный резолвер карточки артиста (ADR-0014, ADR-0017, Спринт A4).
//!
//! Инкапсулирует строгий роутинг карточек платформ:
//! - кросс-платформенный поиск разрешён ТОЛЬКО для Spotify (metadata-only) и переходов без `provider`;
//! - все остальные платформы (`vk_music`, `yandex_music`, `deezer`, `youtube_music`, `soundcloud`)
//!   строго изолированы на своём провайдере.

use std::collections::HashSet;
use std::time::Duration;

use tokio::task::JoinSet;

use crate::{
    model::{ProviderKind, SearchProvider, TrackRef},
    provider::{ArtistProfile, CollectionItem, CollectionKind, ProviderRegistry},
    runtime::merge_pages,
};

pub use vessel_protocol::ipc::{ResolvedArtistProfile, ResolvedArtistTarget};

const COLLECTION_SEARCH_PROVIDER_TIMEOUT: Duration = Duration::from_millis(3500);
const COLLECTION_SEARCH_EARLY_GRACE: Duration = Duration::from_millis(350);

/// Нормализация имени артиста (убираем суффикс `- Topic` от YouTube Music и лишние пробелы).
pub fn normalize_artist_name(value: &str) -> String {
    let trimmed = value.trim();
    let lower = trimmed.to_lowercase();
    let stripped = strip_topic_suffix(&lower);
    stripped.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn strip_topic_suffix(lower: &str) -> &str {
    for sep in [" - topic", " – topic", " — topic", "- topic", "– topic", "— topic"] {
        if let Some(prefix) = lower.strip_suffix(sep) {
            return prefix.trim_end();
        }
    }
    lower
}

/// Мягкое совпадение имени артиста (используется ТОЛЬКО в пределах одной выбранной платформы).
/// Запрещает обрезать/склеивать разные имена вроде `"DOPE"` vs `"dope17"`:
/// допускает только точное совпадение, совпадение без пробелов/пунктуации (`"dope 17"` == `"dope17"`)
/// либо совпадение по целым словам (границам токенов) с совпадающими цифрами.
pub fn is_soft_artist_match(candidate_title: &str, norm_query: &str) -> bool {
    let norm_title = normalize_artist_name(candidate_title);
    if norm_title.is_empty() || norm_query.is_empty() {
        return false;
    }
    if norm_title == norm_query {
        return true;
    }
    let compact_title: String = norm_title.chars().filter(|c| c.is_alphanumeric()).collect();
    let compact_query: String = norm_query.chars().filter(|c| c.is_alphanumeric()).collect();
    if !compact_query.is_empty() && compact_title == compact_query {
        return true;
    }
    if norm_query.chars().count() < 3 {
        return false;
    }
    let title_words: Vec<&str> = norm_title.split_whitespace().collect();
    let query_words: Vec<&str> = norm_query.split_whitespace().collect();
    if title_words.is_empty() || query_words.is_empty() {
        return false;
    }
    let title_digits: String = norm_title.chars().filter(|c| c.is_ascii_digit()).collect();
    let query_digits: String = norm_query.chars().filter(|c| c.is_ascii_digit()).collect();
    if title_digits != query_digits {
        return false;
    }
    let contains_word_seq = |hay: &[&str], needle: &[&str]| -> bool {
        !needle.is_empty()
            && hay.len() >= needle.len()
            && hay.windows(needle.len()).any(|w| w == needle)
    };
    contains_word_seq(&title_words, &query_words)
        || (title_words.len() >= 2 && contains_word_seq(&query_words, &title_words))
}

/// Приоритет провайдеров при кросс-платформенном поиске карточки (только для Spotify / без провайдера).
pub fn artist_provider_rank(
    candidate: ProviderKind,
    effective_provider: Option<ProviderKind>,
) -> u8 {
    if effective_provider == Some(candidate) {
        return 100;
    }
    match candidate {
        ProviderKind::YouTubeMusic => 30,
        ProviderKind::Deezer => 20,
        ProviderKind::YandexMusic => 15,
        ProviderKind::VkMusic => 12,
        ProviderKind::SoundCloud => 5,
        ProviderKind::Spotify | ProviderKind::Local => 1,
    }
}

fn provider_to_search_provider(kind: ProviderKind) -> SearchProvider {
    match kind {
        ProviderKind::SoundCloud => SearchProvider::SoundCloud,
        ProviderKind::YandexMusic => SearchProvider::YandexMusic,
        ProviderKind::Deezer => SearchProvider::Deezer,
        ProviderKind::Spotify => SearchProvider::Spotify,
        ProviderKind::YouTubeMusic => SearchProvider::YouTubeMusic,
        ProviderKind::VkMusic => SearchProvider::VkMusic,
        ProviderKind::Local => SearchProvider::All,
    }
}

async fn search_artist_collections(
    registry: &ProviderRegistry,
    query: &str,
    provider_filter: Option<ProviderKind>,
    norm_query: &str,
) -> Vec<CollectionItem> {
    if let Some(kind) = provider_filter {
        let Some(p) = registry.get(kind) else {
            return Vec::new();
        };
        return tokio::time::timeout(
            COLLECTION_SEARCH_PROVIDER_TIMEOUT,
            p.search_collections(query, CollectionKind::Artist),
        )
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default();
    }

    let mut set: JoinSet<(ProviderKind, Vec<CollectionItem>)> = JoinSet::new();
    for kind in ProviderKind::STREAMING {
        if *kind == ProviderKind::Spotify {
            continue;
        }
        if let Some(p) = registry.get(*kind) {
            let q = query.to_string();
            let k = *kind;
            set.spawn(async move {
                let items = tokio::time::timeout(
                    COLLECTION_SEARCH_PROVIDER_TIMEOUT,
                    p.search_collections(&q, CollectionKind::Artist),
                )
                .await
                .ok()
                .and_then(Result::ok)
                .unwrap_or_default();
                (k, items)
            });
        }
    }

    let mut results = Vec::new();
    let mut high_priority_exact_hit = false;
    while !set.is_empty() {
        let next = if high_priority_exact_hit {
            match tokio::time::timeout(COLLECTION_SEARCH_EARLY_GRACE, set.join_next()).await {
                Ok(item) => item,
                Err(_) => break,
            }
        } else {
            set.join_next().await
        };
        let Some(joined) = next else {
            break;
        };
        if let Ok((kind, items)) = joined {
            if !norm_query.is_empty()
                && matches!(kind, ProviderKind::YouTubeMusic | ProviderKind::Deezer)
                && items
                    .iter()
                    .any(|c| normalize_artist_name(&c.title) == norm_query)
            {
                high_priority_exact_hit = true;
            }
            results.push(items);
        }
    }
    set.abort_all();

    let mut merged = Vec::new();
    let max_len = results.iter().map(Vec::len).max().unwrap_or(0);
    for idx in 0..max_len {
        for list in &results {
            if let Some(item) = list.get(idx) {
                merged.push(item.clone());
            }
        }
    }
    merged
}

fn dedupe_tracks(tracks: Vec<TrackRef>) -> Vec<TrackRef> {
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(tracks.len());
    for track in tracks {
        let key = track.provider_key();
        if seen.insert(key) {
            out.push(track);
        }
    }
    out
}

fn filter_local_tracks(local_tracks: &[TrackRef], q_lower: &str, exact: bool) -> Vec<TrackRef> {
    local_tracks
        .iter()
        .filter(|tr| {
            tr.artists.iter().any(|a| {
                let norm = a.trim().to_lowercase();
                if exact {
                    norm == q_lower
                } else {
                    norm.contains(q_lower) || q_lower.contains(&norm)
                }
            })
        })
        .cloned()
        .collect()
}

/// Полный резолвер карточки артиста с соблюдением ADR-0014 и ADR-0017.
pub async fn resolve_artist_profile(
    registry: &ProviderRegistry,
    artist_name: &str,
    provider: Option<ProviderKind>,
    artist_id: Option<&str>,
    local_tracks: &[TrackRef],
) -> ResolvedArtistProfile {
    let artist = artist_name.trim();
    let is_spotify_origin = provider == Some(ProviderKind::Spotify);
    let allow_cross_platform = provider.is_none() || is_spotify_origin;
    let effective_provider = if is_spotify_origin {
        Some(ProviderKind::YouTubeMusic)
    } else {
        provider
    };
    let norm_query = normalize_artist_name(artist);

    // 1. Явные (provider, artist_id) для не-Spotify: прямой запрос профиля.
    // Проверяем непустоту профиля — если ID устарел или дал пустую заглушку, откатываемся на шаг 2a.
    if let (Some(prov), Some(aid)) = (provider, artist_id.and_then(crate::model::sanitize_artist_id))
        && !is_spotify_origin
        && let Some(p_impl) = registry.get(prov)
        && let Ok(profile) = p_impl.artist_profile(&aid).await
        && (!profile.name.is_empty()
            || !profile.popular_tracks.is_empty()
            || !profile.releases.is_empty())
    {
        return ResolvedArtistProfile {
            profile,
            target: Some(ResolvedArtistTarget {
                provider: prov,
                id: aid,
            }),
            fallback_tracks: None,
        };
    }

    // 2a. Поиск артиста на целевом провайдере (или YouTube Music для Spotify).
    if let Some(eff) = effective_provider {
        let direct_found = search_artist_collections(registry, artist, Some(eff), &norm_query).await;
        let same_provider: Vec<CollectionItem> = direct_found
            .into_iter()
            .filter(|c| c.provider == eff)
            .collect();
        let mut direct_exact: Vec<CollectionItem> = Vec::new();
        let mut direct_soft: Vec<CollectionItem> = Vec::new();
        for cand in same_provider {
            if normalize_artist_name(&cand.title) == norm_query {
                direct_exact.push(cand);
            } else if !allow_cross_platform && is_soft_artist_match(&cand.title, &norm_query) {
                direct_soft.push(cand);
            }
        }
        direct_soft.sort_by_key(|c| {
            normalize_artist_name(&c.title)
                .chars()
                .count()
                .abs_diff(norm_query.chars().count())
        });
        for cand in direct_exact.into_iter().chain(direct_soft) {
            if let Some(p_impl) = registry.get(cand.provider)
                && let Ok(profile) = p_impl.artist_profile(&cand.id).await
                && (!profile.name.is_empty() || !profile.popular_tracks.is_empty())
            {
                return ResolvedArtistProfile {
                    profile,
                    target: Some(ResolvedArtistTarget {
                        provider: cand.provider,
                        id: cand.id,
                    }),
                    fallback_tracks: None,
                };
            }
        }
    }

    // 2b. Кросс-платформенный поиск — СТРОГО только для Spotify и переходов без провайдера (ADR-0017).
    if allow_cross_platform {
        let found = search_artist_collections(registry, artist, None, &norm_query).await;
        let mut candidates: Vec<CollectionItem> = found
            .into_iter()
            .filter(|c| {
                c.provider != ProviderKind::Spotify
                    && normalize_artist_name(&c.title) == norm_query
            })
            .collect();
        candidates.sort_by(|a, b| {
            artist_provider_rank(b.provider, effective_provider)
                .cmp(&artist_provider_rank(a.provider, effective_provider))
        });
        for cand in candidates {
            if let Some(p_impl) = registry.get(cand.provider)
                && let Ok(profile) = p_impl.artist_profile(&cand.id).await
                && (!profile.name.is_empty() || !profile.popular_tracks.is_empty())
            {
                return ResolvedArtistProfile {
                    profile,
                    target: Some(ResolvedArtistTarget {
                        provider: cand.provider,
                        id: cand.id,
                    }),
                    fallback_tracks: None,
                };
            }
        }
    }

    // 3. Fallback: собираем динамический профиль из поиска треков (строго на том же провайдере для non-Spotify).
    let q_lower = artist.to_lowercase();
    let first_search_prov = if is_spotify_origin {
        SearchProvider::YouTubeMusic
    } else {
        provider
            .map(provider_to_search_provider)
            .unwrap_or(SearchProvider::All)
    };
    let (mut search_tracks, _) = merge_pages(registry.search(artist, first_search_prov).await);
    if allow_cross_platform && search_tracks.is_empty() {
        let second = if first_search_prov == SearchProvider::YouTubeMusic {
            SearchProvider::Deezer
        } else {
            SearchProvider::YouTubeMusic
        };
        let (t2, _) = merge_pages(registry.search(artist, second).await);
        search_tracks = t2;
    }
    if allow_cross_platform && search_tracks.is_empty() {
        let (t3, _) = merge_pages(registry.search(artist, SearchProvider::All).await);
        search_tracks = t3;
    }

    let raw_search_tracks: Vec<TrackRef> = if !allow_cross_platform {
        if let Some(prov) = provider {
            search_tracks
                .into_iter()
                .filter(|tr| tr.provider == prov)
                .collect()
        } else {
            search_tracks
        }
    } else {
        search_tracks
    };

    let mut fallback_tracks: Vec<TrackRef> = raw_search_tracks
        .into_iter()
        .filter(|tr| tr.artists.iter().any(|a| a.trim().to_lowercase() == q_lower))
        .collect();

    if fallback_tracks.len() < 5 {
        let local = filter_local_tracks(local_tracks, &q_lower, false);
        fallback_tracks.extend(local);
        fallback_tracks = dedupe_tracks(fallback_tracks);
    }

    if fallback_tracks.is_empty() {
        fallback_tracks = dedupe_tracks(filter_local_tracks(local_tracks, &q_lower, true));
    }

    let avatar_url = fallback_tracks
        .first()
        .and_then(|t| t.artwork_url.clone());
    let popular_tracks = fallback_tracks.iter().take(20).cloned().collect();

    ResolvedArtistProfile {
        profile: ArtistProfile {
            name: artist.to_string(),
            avatar_url,
            popular_tracks,
            releases: Vec::new(),
            header_image_url: None,
            monthly_listeners: None,
            followers: None,
            verified: false,
            biography: None,
            external_links: Vec::new(),
        },
        target: None,
        fallback_tracks: Some(fallback_tracks),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_artist_name_strips_topic_and_spaces() {
        assert_eq!(normalize_artist_name("  Daft Punk - Topic "), "daft punk");
        assert_eq!(normalize_artist_name("КИНО — Topic"), "кино");
        assert_eq!(normalize_artist_name("  The   Weeknd  "), "the weeknd");
    }

    #[test]
    fn soft_match_rejects_short_queries_and_matches_substrings() {
        assert!(is_soft_artist_match("Linkin Park Official", "linkin park"));
        assert!(!is_soft_artist_match("ABBA", "ab"));
        assert!(is_soft_artist_match("AB", "ab"));
        assert!(!is_soft_artist_match("DOPE", "dope17"));
        assert!(!is_soft_artist_match("DOPE", "dope 17"));
        assert!(is_soft_artist_match("dope17", "dope 17"));
        assert!(is_soft_artist_match("dope17", "dope17"));
    }

    #[test]
    fn provider_rank_prioritizes_effective_provider_then_ytm_deezer() {
        assert_eq!(
            artist_provider_rank(ProviderKind::VkMusic, Some(ProviderKind::VkMusic)),
            100
        );
        assert!(
            artist_provider_rank(ProviderKind::YouTubeMusic, None)
                > artist_provider_rank(ProviderKind::Deezer, None)
        );
        assert!(
            artist_provider_rank(ProviderKind::Deezer, None)
                > artist_provider_rank(ProviderKind::SoundCloud, None)
        );
    }

    #[tokio::test]
    async fn empty_registry_falls_back_to_local_tracks_without_error() {
        let registry = ProviderRegistry::default();
        let track = TrackRef {
            provider: ProviderKind::VkMusic,
            id: "1".to_string(),
            title: "Song".to_string(),
            artists: vec!["Local Hero".to_string()],
            duration_ms: Some(120_000),
            artwork_url: None,
            web_url: url::Url::parse("https://vk.com/audio").unwrap(),
            capability: crate::model::PlaybackCapability::Full,
            genres: Vec::new(),
            explicit: false,
            drm: false,
            isrc: None,
            origin: crate::model::TrackOrigin::Original,
            album_url: None,
            album_title: None,
            artist_ids: Vec::new(),
            play_count: None,
        };
        let resolved = resolve_artist_profile(
            &registry,
            "Local Hero",
            Some(ProviderKind::VkMusic),
            None,
            &[track.clone()],
        )
        .await;
        assert!(resolved.target.is_none());
        assert_eq!(resolved.profile.name, "Local Hero");
        assert_eq!(resolved.profile.popular_tracks, vec![track]);
    }
}
