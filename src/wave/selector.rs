use std::collections::HashMap;

use crate::model::{ProviderKind, TrackRef};

use super::{RankedWaveTrack, WaveBucket, WaveMode, WaveQueueQuotas, WaveSettings, WaveSourceMode};

struct PrecomputedWaveItem {
    ranked: RankedWaveTrack,
    artists: Vec<String>,
    language: &'static str,
}

impl PrecomputedWaveItem {
    fn from_ranked(ranked: RankedWaveTrack) -> Self {
        let artists = normalized_track_artists(&ranked.track);
        let language = detect_language(&ranked.track.title, &ranked.track.display_artist());
        Self {
            ranked,
            artists,
            language,
        }
    }
}

pub fn select_ranked(
    ranked: Vec<RankedWaveTrack>,
    settings: &WaveSettings,
    quotas: WaveQueueQuotas,
) -> Vec<RankedWaveTrack> {
    let pool: Vec<PrecomputedWaveItem> = ranked
        .into_iter()
        .map(PrecomputedWaveItem::from_ranked)
        .collect();
    let mut state = SelectionState {
        final_tracks: Vec::with_capacity(settings.size),
        pool,
        picked_new_tracks: 0,
        liked_exact_picked: 0,
        language_cursor: 0,
        provider_picks: HashMap::new(),
        artist_counts: HashMap::new(),
    };
    let liked_exact_cap = if settings.mode == WaveMode::Favorites
        || settings.source_mode == WaveSourceMode::LibraryOnly
    {
        ((settings.size as f64) * 0.25).ceil() as usize
    } else {
        0
    };
    let max_per_artist = if settings.size < 10 {
        settings.size
    } else {
        match settings.mode {
            WaveMode::Discovery => 1,
            WaveMode::Favorites => ((settings.size as f64) * 0.06).ceil().clamp(2.0, 3.0) as usize,
            _ => ((settings.size as f64) * 0.05).ceil().clamp(2.0, 3.0) as usize,
        }
    };
    let rules = SelectionRules {
        queue_size: settings.size,
        max_artist_streak: settings.max_artist_streak,
        max_per_artist,
        target_new_tracks: quotas.discovery,
        liked_exact_cap,
        languages: &settings.language_rotation,
        mixed_providers: settings.mixed_providers,
        allowed_providers: settings.provider_order(),
    };
    for (bucket, count) in [
        (Some(WaveBucket::Favorites), quotas.favorites),
        (Some(WaveBucket::Core), quotas.core),
        (Some(WaveBucket::Related), quotas.related),
        (Some(WaveBucket::Discovery), quotas.discovery),
        (None, settings.size),
    ] {
        pick_from_pool(bucket, count, &mut state, &rules);
    }
    state.final_tracks.into_iter().map(|i| i.ranked).collect()
}

struct SelectionState {
    final_tracks: Vec<PrecomputedWaveItem>,
    pool: Vec<PrecomputedWaveItem>,
    picked_new_tracks: usize,
    liked_exact_picked: usize,
    language_cursor: usize,
    provider_picks: HashMap<ProviderKind, usize>,
    /// Инкрементальный счётчик треков по каждому нормализованному артисту (O(1) проверка cap).
    artist_counts: HashMap<String, usize>,
}

struct SelectionRules<'a> {
    queue_size: usize,
    max_artist_streak: usize,
    max_per_artist: usize,
    target_new_tracks: usize,
    liked_exact_cap: usize,
    languages: &'a [String],
    mixed_providers: bool,
    allowed_providers: Vec<ProviderKind>,
}

fn pick_from_pool(
    target_bucket: Option<WaveBucket>,
    target_count: usize,
    state: &mut SelectionState,
    rules: &SelectionRules<'_>,
) {
    let mut picked_for_bucket = 0;
    while state.final_tracks.len() < rules.queue_size
        && picked_for_bucket < target_count
        && !state.pool.is_empty()
    {
        let preferred_language = if rules.languages.is_empty() {
            None
        } else {
            Some(rules.languages[state.language_cursor % rules.languages.len()].as_str())
        };

        // При смешивании собираем все подходящие кандидаты и выбираем того,
        // чей провайдер наименее представлен в финальной очереди — чтобы
        // SoundCloud не забивал всё, а провайдеры чередовались.
        let mut candidates: Vec<(usize, usize)> = Vec::new();
        for cap_offset in [0usize, 1] {
            if !candidates.is_empty() {
                break;
            }
            let effective_cap = rules.max_per_artist + cap_offset;
            for require_language in [true, false] {
                if rules.mixed_providers && !candidates.is_empty() {
                    break;
                }
                for (index, item) in state.pool.iter().enumerate() {
                    let ranked = &item.ranked;
                    if target_bucket.is_some_and(|bucket| ranked.bucket != bucket)
                        || (!rules.allowed_providers.is_empty()
                            && !rules.allowed_providers.contains(&ranked.track.provider))
                        || !artist_streak_allowed(
                            &state.final_tracks,
                            &item.artists,
                            rules.max_artist_streak,
                        )
                        || !artist_cap_allowed(&state.artist_counts, &item.artists, effective_cap)
                        || ranked.is_liked_exact
                            && (state.liked_exact_picked >= rules.liked_exact_cap
                                || state
                                    .final_tracks
                                    .last()
                                    .is_some_and(|track| track.ranked.is_liked_exact))
                        || target_bucket == Some(WaveBucket::Discovery)
                            && state.picked_new_tracks.saturating_add(1) <= rules.target_new_tracks
                            && !ranked.is_new_artist
                        || require_language
                            && preferred_language.is_some_and(|language| item.language != language)
                    {
                        continue;
                    }
                    let picks = state
                        .provider_picks
                        .get(&ranked.track.provider)
                        .copied()
                        .unwrap_or(0);
                    candidates.push((index, picks));
                    if !rules.mixed_providers {
                        break;
                    }
                }
                if !rules.mixed_providers && !candidates.is_empty() {
                    break;
                }
            }
        }

        let pick_index = if rules.mixed_providers {
            let last_provider = state.final_tracks.last().map(|t| t.ranked.track.provider);
            let streak = state
                .final_tracks
                .iter()
                .rev()
                .take_while(|t| Some(t.ranked.track.provider) == last_provider)
                .count();

            let min_picks = candidates.iter().map(|(_, p)| *p).min().unwrap_or(0);
            let viable: Vec<&(usize, usize)> = candidates
                .iter()
                .filter(|(_, picks)| *picks <= min_picks + 1)
                .collect();

            let keep_run = streak < 2
                && viable
                    .iter()
                    .any(|(idx, _)| Some(state.pool[*idx].ranked.track.provider) == last_provider);

            if keep_run && streak > 0 {
                viable
                    .iter()
                    .find(|(idx, _)| Some(state.pool[*idx].ranked.track.provider) == last_provider)
                    .map(|(index, _)| *index)
            } else {
                viable
                    .iter()
                    .filter(|(idx, _)| Some(state.pool[*idx].ranked.track.provider) != last_provider)
                    .min_by_key(|(_, picks)| *picks)
                    .or_else(|| viable.first())
                    .map(|(index, _)| *index)
            }
        } else {
            candidates.first().map(|(index, _)| *index)
        };
        let Some(index) = pick_index else {
            break;
        };
        let picked = state.pool.remove(index);
        *state
            .provider_picks
            .entry(picked.ranked.track.provider)
            .or_default() += 1;
        for artist in &picked.artists {
            *state.artist_counts.entry(artist.clone()).or_default() += 1;
        }
        if picked.ranked.is_new_artist {
            state.picked_new_tracks = state.picked_new_tracks.saturating_add(1);
        }
        if picked.ranked.is_liked_exact {
            state.liked_exact_picked = state.liked_exact_picked.saturating_add(1);
        }
        state.final_tracks.push(picked);
        picked_for_bucket = picked_for_bucket.saturating_add(1);
        if !rules.languages.is_empty() {
            state.language_cursor = state.language_cursor.saturating_add(1);
        }
    }
}

fn normalize_artist_name(s: &str) -> String {
    s.trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn normalized_track_artists(track: &TrackRef) -> Vec<String> {
    let mut artists: Vec<String> = track
        .artists
        .iter()
        .map(|s| normalize_artist_name(s))
        .filter(|s| s.len() >= 2)
        .collect();
    if artists.is_empty() {
        let d = normalize_artist_name(&track.display_artist());
        if !d.is_empty() {
            artists.push(d);
        }
    }
    artists.sort();
    artists.dedup();
    artists
}

fn slices_share_artist(a: &[String], b: &[String]) -> bool {
    for a_art in a {
        if b.iter().any(|b_art| b_art == a_art) {
            return true;
        }
    }
    false
}

fn artist_streak_allowed(
    current: &[PrecomputedWaveItem],
    item_artists: &[String],
    max_artist_streak: usize,
) -> bool {
    let Some(last) = current.last() else {
        return true;
    };
    if !slices_share_artist(&last.artists, item_artists) {
        return true;
    }
    current
        .iter()
        .rev()
        .take(max_artist_streak)
        .take_while(|track| slices_share_artist(&track.artists, item_artists))
        .count()
        < max_artist_streak
}

fn artist_cap_allowed(
    artist_counts: &HashMap<String, usize>,
    item_artists: &[String],
    max_per_artist: usize,
) -> bool {
    item_artists
        .iter()
        .all(|art| artist_counts.get(art).copied().unwrap_or(0) < max_per_artist)
}

fn detect_language(title: &str, artist: &str) -> &'static str {
    let mut cyrillic = 0;
    let mut latin = 0;
    for symbol in title.chars().chain(artist.chars()) {
        if symbol.is_ascii_alphabetic() {
            latin += 1;
        } else if ('\u{0400}'..='\u{04ff}').contains(&symbol)
            || ('\u{0500}'..='\u{052f}').contains(&symbol)
        {
            cyrillic += 1;
        }
    }
    if cyrillic == 0 && latin == 0 {
        "other"
    } else if cyrillic >= latin && cyrillic > 0 {
        "ru"
    } else {
        "en"
    }
}
