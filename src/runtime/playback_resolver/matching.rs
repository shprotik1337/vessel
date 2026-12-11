use crate::model::{ProviderKind, TrackRef};

use super::{
    normalize::{
        artist_alias_keys, normalize_title, split_artist_names, strip_all_brackets,
        version_modifiers,
    },
    types::{MIN_CONFIDENCE, MatchCandidate, SEARCH_LIMIT},
};

fn tokens(s: &str) -> Vec<&str> {
    s.split_whitespace().collect()
}

fn phrase_in_tokens(haystack: &[&str], needle: &[&str]) -> bool {
    !needle.is_empty()
        && haystack.len() >= needle.len()
        && haystack.windows(needle.len()).any(|w| w == needle)
}

fn normalized_artists(track: &TrackRef) -> Vec<String> {
    let mut out = Vec::new();
    for raw in &track.artists {
        for name in split_artist_names(raw) {
            if !out.contains(&name) {
                out.push(name);
            }
        }
    }
    out
}

fn single_artist_matches(sa: &str, ca: &str) -> Option<f32> {
    if sa == ca {
        return Some(0.95);
    }
    let aliases = artist_alias_keys(sa);
    if aliases.iter().any(|k| ca == k) {
        return Some(0.95);
    }
    let sa_compact: String = sa.chars().filter(|c| !c.is_whitespace()).collect();
    let ca_compact: String = ca.chars().filter(|c| !c.is_whitespace()).collect();
    if sa_compact.chars().count() >= 6 && sa_compact == ca_compact {
        return Some(0.93);
    }
    let sa_tok = tokens(sa);
    let ca_tok = tokens(ca);
    if !sa_tok.is_empty()
        && !ca_tok.is_empty()
        && (phrase_in_tokens(&ca_tok, &sa_tok) || phrase_in_tokens(&sa_tok, &ca_tok))
    {
        return Some(0.90);
    }
    None
}

fn bilingual_title_matches(
    spotify: &TrackRef,
    candidate: &TrackRef,
    title_norm: &str,
    title_base: &str,
) -> bool {
    if title_norm.is_empty() {
        return false;
    }
    let has_non_ascii = |s: &str| s.chars().any(|c| !c.is_ascii());
    let strict_duration = spotify.duration_ms.is_some()
        && candidate.duration_ms.is_some()
        && duration_ok(spotify.duration_ms, candidate.duration_ms);

    for sep in [" - ", " – ", " — "] {
        for split in [
            candidate.title.split_once(sep),
            candidate.title.rsplit_once(sep),
        ]
        .into_iter()
        .flatten()
        {
            let (left_raw, right_raw) = (split.0.trim(), split.1.trim());
            if left_raw.is_empty() || right_raw.is_empty() {
                continue;
            }
            let left_norm = normalize_title(left_raw);
            let right_norm = normalize_title(right_raw);
            let left_base = normalize_title(&strip_all_brackets(left_raw));
            let right_base = normalize_title(&strip_all_brackets(right_raw));
            let left_matches = left_norm == title_norm
                || (!title_base.is_empty() && left_base == title_base);
            let right_matches = right_norm == title_norm
                || (!title_base.is_empty() && right_base == title_base);
            if !left_matches && !right_matches {
                continue;
            }
            let same_normalized = !left_norm.is_empty() && left_norm == right_norm;
            let script_differs = has_non_ascii(left_raw) != has_non_ascii(right_raw);
            if same_normalized || script_differs || strict_duration {
                return true;
            }
        }
    }
    false
}

fn is_noise_token(tok: &str) -> bool {
    matches!(
        tok,
        "x" | "vs"
            | "feat"
            | "ft"
            | "featuring"
            | "with"
            | "w"
            | "and"
            | "i"
            | "official"
            | "audio"
            | "video"
            | "lyric"
            | "lyrics"
            | "hq"
            | "hd"
            | "4k"
            | "prod"
            | "by"
            | "topic"
            | "remaster"
            | "remastered"
            | "version"
            | "album"
            | "single"
    )
}

fn unexplained_token_count(
    cand_norm: &str,
    title_norm: &str,
    title_base: &str,
    spotify: &TrackRef,
    include_candidate_artists: Option<&TrackRef>,
) -> usize {
    let mut allowed: Vec<String> = Vec::new();
    for src in [title_norm, title_base] {
        for tok in tokens(src) {
            if !allowed.iter().any(|t| t == tok) {
                allowed.push(tok.to_string());
            }
        }
    }
    for artist in normalized_artists(spotify) {
        for alias in artist_alias_keys(&artist) {
            for tok in tokens(&alias) {
                if !allowed.iter().any(|t| t == tok) {
                    allowed.push(tok.to_string());
                }
            }
        }
    }
    if let Some(cand) = include_candidate_artists {
        for artist in normalized_artists(cand) {
            for alias in artist_alias_keys(&artist) {
                for tok in tokens(&alias) {
                    if !allowed.iter().any(|t| t == tok) {
                        allowed.push(tok.to_string());
                    }
                }
            }
        }
    }
    tokens(cand_norm)
        .into_iter()
        .filter(|tok| !is_noise_token(tok) && !allowed.iter().any(|a| a == tok))
        .count()
}

fn modifiers_penalty(spotify: &TrackRef, candidate: &TrackRef) -> Option<f32> {
    let target_mods = version_modifiers(&spotify.title);
    let cand_mods = version_modifiers(&candidate.title);
    // Если в оригинале нет remix/slowed/sped_up/bass_boosted/live/cover/instrumental —
    // такие модифицированные версии кандидата отбраковываем жёстко.
    if cand_mods.iter().any(|m| !target_mods.contains(m)) {
        return None;
    }
    // Если пользователь ищет конкретно ремикс/live/slowed, а кандидат — обычный трек, штрафуем.
    let missing = target_mods
        .iter()
        .filter(|m| !cand_mods.contains(m))
        .count();
    Some(if missing > 0 { 0.25 } else { 0.0 })
}

/// Выбор лучших кандидатов из выдачи чужого каталога (по убыванию confidence).
pub fn best_candidates(
    spotify: &TrackRef,
    candidates: &[TrackRef],
    foreign_kind: ProviderKind,
) -> Vec<MatchCandidate> {
    let mut matches: Vec<MatchCandidate> = Vec::new();
    for candidate in candidates.iter().take(SEARCH_LIMIT) {
        if candidate.provider != foreign_kind {
            continue;
        }
        if let Some(confidence) = match_confidence(spotify, candidate) {
            matches.push(MatchCandidate {
                track: candidate.clone(),
                confidence,
            });
        }
    }
    matches.sort_by(|a, b| {
        b.confidence
            .partial_cmp(&a.confidence)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    matches
}

/// Совместимость со старым API: лучший кандидат.
pub fn best_match(
    spotify: &TrackRef,
    candidates: &[TrackRef],
    foreign_kind: ProviderKind,
) -> Option<MatchCandidate> {
    best_candidates(spotify, candidates, foreign_kind)
        .into_iter()
        .next()
}

/// Проверка совпадения артистов: точное, алиасы (Eldzhey/Allj) или полное
/// совпадение всех токенов имени (с бонусом за полное совпадение коллаборации).
pub(crate) fn artist_matches(spotify: &TrackRef, candidate: &TrackRef) -> Option<f32> {
    let sp_artists = normalized_artists(spotify);
    let ca_artists = normalized_artists(candidate);

    if sp_artists.is_empty() || ca_artists.is_empty() {
        return None;
    }

    let mut best_single: f32 = 0.0;
    let mut matched_count = 0usize;
    for sa in &sp_artists {
        let mut best_for_sa: Option<f32> = None;
        for ca in &ca_artists {
            if let Some(s) = single_artist_matches(sa, ca) {
                best_for_sa = Some(best_for_sa.map_or(s, |prev| prev.max(s)));
            }
        }
        if let Some(s) = best_for_sa {
            matched_count += 1;
            best_single = best_single.max(s);
        }
    }

    if matched_count == 0 {
        return None;
    }

    if sp_artists.len() > 1 && matched_count == sp_artists.len() {
        Some((best_single + 0.03).min(0.98))
    } else {
        Some(best_single)
    }
}

/// Уверенность совпадения пары треков (None — не совпадает).
pub(crate) fn match_confidence(spotify: &TrackRef, candidate: &TrackRef) -> Option<f32> {
    let mod_penalty = modifiers_penalty(spotify, candidate)?;

    // 0. ISRC — самый сильный сигнал: код записи уникален.
    if let (Some(a), Some(b)) = (&spotify.isrc, &candidate.isrc) {
        let a = a.trim().to_ascii_uppercase();
        let b = b.trim().to_ascii_uppercase();
        if !a.is_empty() && a == b {
            // Длительность всё равно проверяем: битый ISRC лучше отбраковать
            return duration_ok(spotify.duration_ms, candidate.duration_ms).then_some(1.0);
        }
    }

    let title_norm = normalize_title(&spotify.title);
    let cand_title = normalize_title(&candidate.title);

    let title_base = normalize_title(&strip_all_brackets(&spotify.title));
    let cand_base = normalize_title(&strip_all_brackets(&candidate.title));

    let artist_score = artist_matches(spotify, candidate);

    let title_tok = tokens(&title_norm);
    let cand_tok = tokens(&cand_title);
    let title_base_tok = tokens(&title_base);
    let cand_base_tok = tokens(&cand_base);

    let is_exact = !title_norm.is_empty() && title_norm == cand_title;
    let is_base_exact = !title_base.is_empty() && title_base == cand_base;
    let is_contains = !title_tok.is_empty()
        && !cand_tok.is_empty()
        && (phrase_in_tokens(&cand_tok, &title_tok)
            || (cand_tok.len() >= 2
                && cand_tok.len() * 2 >= title_tok.len()
                && phrase_in_tokens(&title_tok, &cand_tok)));
    let is_base_contains = !title_base_tok.is_empty()
        && !cand_base_tok.is_empty()
        && (phrase_in_tokens(&cand_base_tok, &title_base_tok)
            || (cand_base_tok.len() >= 2
                && cand_base_tok.len() * 2 >= title_base_tok.len()
                && phrase_in_tokens(&title_base_tok, &cand_base_tok)));

    let sp_artists = normalized_artists(spotify);
    let artist_in_title = sp_artists.iter().any(|a| {
        artist_alias_keys(a)
            .iter()
            .any(|alias| phrase_in_tokens(&cand_tok, &tokens(alias)))
    });
    let has_known_artist = !sp_artists.is_empty();

    let mut confidence = if let Some(score) = artist_score {
        if is_exact {
            score
        } else if is_base_exact {
            (score - 0.05).max(0.80)
        } else if bilingual_title_matches(spotify, candidate, &title_norm, &title_base) {
            (score - 0.04).max(0.85)
        } else if is_contains || is_base_contains {
            let extra = unexplained_token_count(
                &cand_base,
                &title_norm,
                &title_base,
                spotify,
                Some(candidate),
            );
            let penalty = if title_base_tok.len() <= 2 {
                extra as f32 * 0.18
            } else {
                extra as f32 * 0.10
            };
            (score - 0.10 - penalty).max(0.0)
        } else {
            return None;
        }
    } else if is_exact || is_base_exact {
        // У кандидата не распарсился артист или другой алфавит
        // Проверяем: может имя артиста содержится в названии трека кандидата?
        if artist_in_title {
            0.85
        } else if !has_known_artist || candidate.artists.is_empty() {
            // У целевого трека нет известного артиста или у кандидата вообще нет артистов
            0.80
        } else if is_exact
            && duration_ok(spotify.duration_ms, candidate.duration_ms)
            && spotify.duration_ms.is_some()
            && candidate.duration_ms.is_some()
        {
            // Ослабленная ступень: название точное, но артист не совпал
            // (разные алфавиты/имена). Длительность обязательна и строго ±3с.
            0.75
        } else {
            return None;
        }
    } else if is_contains || is_base_contains {
        // Кандидат SoundCloud/YouTube формата «Artist - Title» или «Title (feat. Artist)»:
        // название содержит и имя артиста, и название трека
        if artist_in_title {
            let extra =
                unexplained_token_count(&cand_base, &title_norm, &title_base, spotify, None);
            let penalty = if title_base_tok.len() <= 2 {
                extra as f32 * 0.18
            } else {
                extra as f32 * 0.10
            };
            0.82 - penalty
        } else if !has_known_artist {
            // Целевой трек без артиста (локальный файл), но название точно есть внутри кандидата
            0.80
        } else {
            return None;
        }
    } else {
        return None;
    };

    confidence -= mod_penalty;

    // Длительность как подтверждение/штраф
    if confidence >= MIN_CONFIDENCE {
        if !duration_ok(spotify.duration_ms, candidate.duration_ms) {
            let diff_ms = match (spotify.duration_ms, candidate.duration_ms) {
                (Some(target), Some(dur)) => (dur as i64 - target as i64).unsigned_abs(),
                _ => 0,
            };
            let is_exact_title = is_exact || is_base_exact;
            let is_strong_artist = artist_score.is_some_and(|s| s >= 0.90) || artist_in_title;

            if is_exact_title && is_strong_artist {
                // Точное название и подтверждённый артист:
                // допускаем радио-версии, сингл vs альбом (до 2 минут, но со штрафом)
                if diff_ms > 120_000 {
                    return None;
                } else if diff_ms > 90_000 {
                    confidence -= 0.20;
                } else if diff_ms > 20_000 {
                    confidence = (confidence - 0.15).max(MIN_CONFIDENCE);
                } else if diff_ms > 8_000 {
                    confidence = (confidence - 0.10).max(MIN_CONFIDENCE);
                } else if diff_ms > 3_000 {
                    confidence = (confidence - 0.05).max(MIN_CONFIDENCE);
                }
            } else if is_strong_artist {
                // Артист подтверждён, но заголовок совпал лишь частично — окно жёстче (до 45с)
                if diff_ms > 45_000 {
                    return None;
                } else if diff_ms > 20_000 {
                    confidence -= 0.20;
                } else if diff_ms > 8_000 {
                    confidence -= 0.12;
                } else if diff_ms > 3_000 {
                    confidence -= 0.05;
                }
            } else {
                let max_allowed_diff = if is_exact_title { 30_000 } else { 15_000 };
                if diff_ms > max_allowed_diff {
                    return None;
                } else if diff_ms > 8_000 {
                    confidence -= 0.15;
                } else if diff_ms > 3_000 {
                    confidence -= 0.05;
                }
            }
        }
    }

    if confidence >= MIN_CONFIDENCE {
        Some(confidence)
    } else {
        None
    }
}

/// Длительность в пределах ±3с (уверенное подтверждение).
pub(crate) fn duration_ok(target: Option<u64>, candidate: Option<u64>) -> bool {
    match (target, candidate) {
        (Some(target), Some(dur)) => (dur as i64 - target as i64).unsigned_abs() <= 3000,
        _ => true,
    }
}

/// Публичный доступ к уверенности матча — для диагностики и тестов.
pub fn match_confidence_public(a: &TrackRef, b: &TrackRef) -> Option<f32> {
    match_confidence(a, b)
}

/// Совпадение артиста для ОБЩЕГО поиска (клипы): ключ артиста (с алиасами)
/// должен встретиться в артистах кандидата ИЛИ в самом названии видео
/// (в клипах «Feduk & Элджей — Розовое вино» имя в названии).
pub(crate) fn video_artist_matches(artist_norm: &str, cand_artist: &str, cand_title: &str) -> bool {
    let ca_tok = tokens(cand_artist);
    let ct_tok = tokens(cand_title);
    artist_alias_keys(artist_norm).iter().any(|key| {
        let k_tok = tokens(key);
        phrase_in_tokens(&ca_tok, &k_tok) || phrase_in_tokens(&ct_tok, &k_tok)
    })
}

/// Кандидат из ОБЩЕГО поиска YTM (клипы): названия/артисты совпадают жёстко,
/// длительность мягко — официальные клипы короче полных треков (интро/аутро
/// вырезаны, «Розовое вино»: трек 4:07, клип 3:23). Ремиксы, slowed, sped up,
/// bass boosted и полные EP отбраковываются.
pub fn best_candidates_video(
    target_track: &TrackRef,
    candidates: &[TrackRef],
) -> Vec<MatchCandidate> {
    let title_norm = normalize_title(&target_track.title);
    let title_base = normalize_title(&strip_all_brackets(&target_track.title));
    let title_tok = tokens(&title_norm);
    let sp_artists = normalized_artists(target_track);

    let mut matches: Vec<MatchCandidate> = Vec::new();
    for candidate in candidates {
        let Some(mod_penalty) = modifiers_penalty(target_track, candidate) else {
            continue;
        };
        let cand_title = normalize_title(&candidate.title);
        let cand_base = normalize_title(&strip_all_brackets(&candidate.title));
        let cand_tok = tokens(&cand_title);
        let ca_artists = normalized_artists(candidate);

        // Название обязательно точное (после нормализации) или включающее целыми словами
        let title_match = !title_tok.is_empty()
            && !cand_tok.is_empty()
            && (cand_title == title_norm
                || phrase_in_tokens(&cand_tok, &title_tok)
                || (cand_tok.len() >= 2
                    && cand_tok.len() * 2 >= title_tok.len()
                    && phrase_in_tokens(&title_tok, &cand_tok)));
        // Артист: проверяем всех артистов целевого трека (в артистах кандидата или названии видео)
        let artist_match = sp_artists.iter().any(|a_norm| {
            ca_artists
                .iter()
                .any(|ca| video_artist_matches(a_norm, ca, &cand_title))
                || (ca_artists.is_empty() && video_artist_matches(a_norm, "", &cand_title))
        });

        if !title_match || !artist_match {
            continue;
        }

        // Мягкая длительность: базовая уверенность по точности названия
        let mut base: f32 = if cand_title == title_norm || cand_base == title_base {
            0.80
        } else {
            0.72
        };
        if cand_title != title_norm {
            let extra = unexplained_token_count(
                &cand_base,
                &title_norm,
                &title_base,
                target_track,
                Some(candidate),
            );
            if extra >= 2 && title_tok.len() <= 2 {
                continue;
            }
            if extra == 0 && !cand_base.is_empty() && cand_base != title_base {
                // В заголовке видео присутствуют только название и имя артиста («Title - Artist [4K]»)
                base = base.max(0.76);
            }
            base -= extra as f32 * 0.08;
        }
        base -= mod_penalty;
        // Официальные клипы бустим: «(Official Video)» в названии — сильный
        // признак настоящего источника, а не кавера/нарезки
        if candidate.title.to_lowercase().contains("official") {
            base += 0.05;
        }
        let confidence = match (target_track.duration_ms, candidate.duration_ms) {
            (Some(target), Some(dur)) => {
                let diff = (dur as i64 - target as i64).unsigned_abs();
                if diff > 180_000 || (target > 30_000 && dur < target * 4 / 10) {
                    // видео слишком короткое — нарезка/трейлер
                    continue;
                }
                base - (diff as f32 / 180_000.0) * 0.08
            }
            // Без длительности: в общем поиске YTM у видео-строк её нет.
            // Берём с небольшим штрафом — ниже матчей с известной длительностью
            _ => base - 0.04,
        };
        // Порог честности: слабые кандидаты (каверы/текстовые видео)
        // отсекаются, точные клип-матчи проходят
        if confidence < MIN_CONFIDENCE {
            continue;
        }
        matches.push(MatchCandidate {
            track: candidate.clone(),
            confidence,
        });
    }
    matches.sort_by(|a, b| {
        b.confidence
            .partial_cmp(&a.confidence)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    matches
}
