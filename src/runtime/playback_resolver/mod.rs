//! PlaybackResolver: выбор источника звука для треков чужого каталога.
//!
//! Spotify (или любой другой provider) даёт метаданные, но само аудио может
//! играть через другой каталог — YouTube Music или Deezer. Резолвер живёт
//! в Runtime, знает реестр провайдеров и выбранный в настройках источник.
//!
//! Матчинг трека в чужом каталоге (порядок приоритета):
//! 1. ISRC (международный код записи) — confidence 1.0
//! 2. нормализованные artist + title (точное совпадение) — confidence 0.95
//! 3. артист совпал внутри кандидата + название (частичное) — 0.90
//! 4. нормализованные artist + title (частичное) — confidence 0.85
//! ниже 0.70 — трек «не найден», честная ошибка.
//!
//! Матчи кэшируются (список кандидатов до 3 — на случай недоступности
//! первого источника). URL стрима НЕ кэшируется — он протухает (pot=, CDN).

#[cfg(feature = "server-providers")]
pub mod cache;
#[cfg(feature = "server-providers")]
pub mod matching;
#[cfg(feature = "server-providers")]
pub mod normalize;
pub mod types;

#[cfg(all(test, feature = "server-providers"))]
mod tests;

#[cfg(feature = "server-providers")]
use std::sync::{Arc, Mutex};

#[cfg(feature = "server-providers")]
use anyhow::{Result, bail};

#[cfg(feature = "server-providers")]
use crate::{
    model::{PlaybackSource, ProviderKind, TrackRef},
    provider::ProviderRegistry,
};

#[cfg(feature = "server-providers")]
pub use cache::MatchCache;
#[cfg(feature = "server-providers")]
pub use matching::{best_candidates, best_candidates_video, best_match, match_confidence_public};
#[cfg(feature = "server-providers")]
pub use normalize::{
    clean_search_query, clean_title_query, normalize_title, primary_artist, search_query,
    strip_all_brackets,
};
pub use types::PlaybackSourceKind;
#[cfg(feature = "server-providers")]
pub use types::{
    MAX_CANDIDATES, MIN_CONFIDENCE, MatchCandidate, ResolveStage, SEARCH_LIMIT,
    SEARCH_TIMEOUT,
};

#[cfg(feature = "server-providers")]
pub struct PlaybackResolver {
    registry: Arc<ProviderRegistry>,
    source: Mutex<PlaybackSourceKind>,
    cache: MatchCache,
}

#[cfg(feature = "server-providers")]
async fn run_general_ytm_search(
    ytm: &dyn crate::provider::MusicProvider,
    query: &str,
) -> Result<Vec<TrackRef>> {
    if let Some(ytm_provider) = ytm
        .as_any()
        .downcast_ref::<crate::provider::youtube::YouTubeMusicProvider>()
    {
        let client = ytm_provider.client();
        let search = tokio::time::timeout(
            SEARCH_TIMEOUT,
            crate::provider::youtube::search::search_tracks_general(&client, query),
        )
        .await;
        match search {
            Ok(Ok(tracks)) => Ok(tracks),
            Ok(Err(error)) => bail!("общий поиск YouTube Music не удался: {error}"),
            Err(_) => bail!(
                "общий поиск YouTube Music не ответил за {} с",
                SEARCH_TIMEOUT.as_secs()
            ),
        }
    } else {
        let search = tokio::time::timeout(SEARCH_TIMEOUT, ytm.search(query, None)).await;
        match search {
            Ok(Ok(page)) => Ok(page.tracks),
            Ok(Err(error)) => bail!("поиск на сервере не удался: {error}"),
            Err(_) => bail!(
                "поиск на сервере не ответил за {} с",
                SEARCH_TIMEOUT.as_secs()
            ),
        }
    }
}

#[cfg(feature = "server-providers")]
impl PlaybackResolver {
    pub fn new(registry: Arc<ProviderRegistry>, source: PlaybackSourceKind) -> Self {
        Self {
            registry,
            source: Mutex::new(source),
            cache: MatchCache::new(),
        }
    }

    /// Текущий выбранный источник.
    pub fn source(&self) -> PlaybackSourceKind {
        *self.source.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Сменить источник (из настроек, без перезапуска).
    pub fn set_source(&self, source: PlaybackSourceKind) {
        *self.source.lock().unwrap_or_else(|p| p.into_inner()) = source;
    }

    /// Доступен ли источник: провайдер зарегистрирован.
    /// Auto доступен, если доступен хотя бы один из цепочки.
    pub fn source_available(&self, source: PlaybackSourceKind) -> bool {
        match source {
            PlaybackSourceKind::Auto => source
                .chain()
                .iter()
                .any(|s| self.registry.get(s.provider_kind()).is_some()),
            other => self.registry.get(other.provider_kind()).is_some(),
        }
    }

    /// Ключ кэша для трека и целевого каталога.
    fn cache_key(track: &TrackRef, kind: ProviderKind) -> String {
        format!("{:?}->{:?}:{}", track.provider, kind, track.id)
    }

    /// Главная точка: трек → TrackRef выбранного каталога (лучший кандидат).
    /// Auto перебирает цепочку Deezer → YouTube Music, берёт первую удачу.
    pub async fn resolve(&self, track: &TrackRef) -> Result<TrackRef> {
        for source in self.source().chain() {
            if !self.source_available(source) {
                continue;
            }
            match self.resolve_in(source, track).await {
                Ok(foreign) => return Ok(foreign),
                // матч/поиск не удались — следующий источник цепочки
                Err(_) => continue,
            }
        }
        bail!(
            "трек не нашёлся ни в одном источнике цепочки «{}»",
            self.source().label()
        )
    }

    /// Матчинг трека в конкретном каталоге (для фолбэка).
    /// Возвращает первого (лучшего) кандидата.
    pub async fn resolve_in(
        &self,
        source: PlaybackSourceKind,
        track: &TrackRef,
    ) -> Result<TrackRef> {
        let (candidates, stage) = self.resolve_candidates_in(source, track).await?;
        let Some(mut list) = candidates else {
            return Err(match stage {
                ResolveStage::MatchNotFound => {
                    anyhow::anyhow!("в {} не нашёлся этот трек", source.as_str())
                }
                ResolveStage::MatchNotConfident => anyhow::anyhow!(
                    "в {} нет уверенного совпадения (лучший кандидат слишком отличается)",
                    source.as_str()
                ),
                _ => anyhow::anyhow!("матч не найден"),
            });
        };
        let first = list.remove(0);
        let _ = list;
        Ok(first)
    }

    /// Матчинг со списком кандидатов: до MAX_CANDIDATES лучших, отсортированных
    /// по confidence. Ошибки дают (None, стадия) — для логов и фолбэка.
    pub async fn resolve_candidates_in(
        &self,
        source: PlaybackSourceKind,
        track: &TrackRef,
    ) -> Result<(Option<Vec<TrackRef>>, ResolveStage)> {
        let foreign_kind = source.provider_kind();
        let key = Self::cache_key(track, foreign_kind);

        // 1. Кэш матчей
        if let Some(cached) = self.cache.get(&key) {
            return Ok((Some(cached), ResolveStage::MatchFound));
        }

        // 2. Источник должен быть зарегистрирован
        let Some(foreign_provider) = self.registry.get(foreign_kind) else {
            bail!("источник воспроизведения {} не подключён", source.as_str());
        };

        // 2.5. Прямой lookup по ISRC в Deezer (100% совпадение оригинальной записи)
        if foreign_kind == ProviderKind::Deezer
            && let Some(isrc) = track.isrc.as_deref().map(str::trim).filter(|s| !s.is_empty())
            && let Some(deezer_provider) = foreign_provider
                .as_any()
                .downcast_ref::<crate::provider::deezer::DeezerProvider>()
            && let Ok(Ok(Some(isrc_track))) = tokio::time::timeout(
                SEARCH_TIMEOUT,
                deezer_provider.track_by_isrc(isrc),
            )
            .await
            && matching::match_confidence(track, &isrc_track).is_some()
        {
            let matched = vec![isrc_track];
            self.cache.put(key, matched.clone());
            return Ok((Some(matched), ResolveStage::MatchFound));
        }

        // 3. Поиск в чужом каталоге: сначала полный состав артистов, затем основной артист.
        // Поиск без исполнителя убран, чтобы исключить ложные совпадения с чужими треками.
        let artist = primary_artist(track);
        let all_artists = track
            .artists
            .iter()
            .flat_map(|raw| raw.split(','))
            .map(str::trim)
            .filter(|a| !a.is_empty() && !normalize::is_unknown_artist(a))
            .collect::<Vec<_>>()
            .join(" ");
        let raw_title = track.title.trim();
        let clean_title = strip_all_brackets(raw_title);

        let mut queries: Vec<String> = Vec::new();
        let mut push_query = |q: String| {
            let trimmed = q.trim().to_string();
            if !trimmed.is_empty() && !queries.contains(&trimmed) {
                queries.push(trimmed);
            }
        };
        if !all_artists.is_empty() {
            push_query(format!("{all_artists} {raw_title}"));
            if !clean_title.is_empty() && clean_title != raw_title {
                push_query(format!("{all_artists} {clean_title}"));
            }
        }
        if !artist.is_empty() {
            push_query(format!("{artist} {raw_title}"));
            if !clean_title.is_empty() && clean_title != raw_title {
                push_query(format!("{artist} {clean_title}"));
            }
        } else if !raw_title.is_empty() {
            push_query(raw_title.to_string());
        }

        let mut best_by_key: std::collections::HashMap<String, MatchCandidate> =
            std::collections::HashMap::new();

        for q in &queries {
            let search_result = if foreign_kind == ProviderKind::YouTubeMusic
                && let Some(ytm_provider) = foreign_provider
                    .as_any()
                    .downcast_ref::<crate::provider::youtube::YouTubeMusicProvider>()
            {
                let client = ytm_provider.client();
                tokio::time::timeout(
                    SEARCH_TIMEOUT,
                    crate::provider::youtube::search::search_tracks_songs_only(&client, q),
                )
                .await
                .map(|r| {
                    r.map(|tracks| crate::provider::SearchPage {
                        tracks,
                        next_cursor: None,
                    })
                })
            } else {
                tokio::time::timeout(SEARCH_TIMEOUT, foreign_provider.search(q, None)).await
            };

            if let Ok(Ok(page)) = search_result
                && !page.tracks.is_empty()
            {
                let ranked = best_candidates(track, &page.tracks, foreign_kind);
                let has_strong = ranked.first().is_some_and(|c| c.confidence >= 0.92);
                for cand in ranked {
                    let k = cand.track.provider_key();
                    match best_by_key.get_mut(&k) {
                        Some(existing) if cand.confidence > existing.confidence => {
                            *existing = cand;
                        }
                        None => {
                            best_by_key.insert(k, cand);
                        }
                        _ => {}
                    }
                }
                if has_strong {
                    break;
                }
            }
        }

        let mut candidates: Vec<MatchCandidate> = best_by_key.into_values().collect();
        candidates.sort_by(|a, b| {
            b.confidence
                .partial_cmp(&a.confidence)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        if candidates.is_empty() {
            crate::dlog!(
                "[resolver] MATCH_NOT_FOUND: «{}» → {}",
                track.title,
                source.as_str()
            );
            return Ok((None, ResolveStage::MatchNotFound));
        }

        let matched: Vec<TrackRef> = candidates
            .into_iter()
            .take(MAX_CANDIDATES)
            .map(|candidate| candidate.track)
            .collect();
        self.cache.put(key, matched.clone());
        Ok((Some(matched), ResolveStage::MatchFound))
    }

    /// Источник оказался непроигрываемым — выкинуть матч из кэша,
    /// чтобы следующий replay попробовал других кандидатов/каталог.
    pub fn drop_cache(&self, track: &TrackRef, source: PlaybackSourceKind) {
        self.cache
            .drop_key(&Self::cache_key(track, source.provider_kind()));
    }

    /// Единственный разрешённый путь к аудио. Spotify — ТОЛЬКО чужие каталоги
    /// (Deezer/YouTube Music, плюс общий поиск клипов как при игре);
    /// native-источник Spotify не используется нигде и никогда. Возвращает трек
    /// кандидата (под ним и кэшируется файл) и его PlaybackSource.
    pub async fn playable_for(&self, track: &TrackRef) -> Result<(TrackRef, PlaybackSource)> {
        if track.provider != ProviderKind::Spotify {
            let provider = self.registry.get(track.provider).ok_or_else(|| {
                anyhow::anyhow!("провайдер {} недоступен", track.provider.label())
            })?;
            let source = provider.playback_source(track).await?;
            return Ok((track.clone(), source));
        }

        let requested = self.source();
        let chain: Vec<_> = requested
            .chain()
            .into_iter()
            .filter(|source| self.source_available(*source))
            .collect();
        if chain.is_empty() {
            bail!(
                "Spotify играет через Deezer/YouTube Music — включите хотя бы один \
                 источник в Настройках (источник аудио для Spotify)"
            );
        }

        let mut failures: Vec<String> = Vec::new();
        for source in &chain {
            let candidates = match self.resolve_candidates_in(*source, track).await {
                Ok((Some(candidates), _)) => candidates,
                Ok((None, stage)) => {
                    failures.push(format!("{}: {}", source.label(), stage.describe()));
                    continue;
                }
                Err(error) => {
                    failures.push(format!("{}: {error:#}", source.label()));
                    continue;
                }
            };
            for candidate in &candidates {
                let Some(provider) = self.registry.get(candidate.provider) else {
                    continue;
                };
                match provider.playback_source(candidate).await {
                    Ok(source_stream) => return Ok((candidate.clone(), source_stream)),
                    Err(error) => {
                        crate::dlog!(
                            "[resolver] кандидат «{}» в {} не играется: {error:#}, пробуем следующего...",
                            candidate.title,
                            source.label()
                        );
                        self.drop_cache(track, *source);
                        failures.push(format!("{} ({}): {error:#}", source.label(), candidate.title));
                        continue;
                    }
                }
            }
            failures.push(format!("{}: ни один кандидат не сыграл", source.label()));
        }

        // Последний шанс: общий видеопоиск YouTube Music (клипы), только после того
        // как все студийные каталоги цепочки (YouTube Music Songs → Deezer) не дали рабочего аудио.
        if chain.contains(&PlaybackSourceKind::YouTubeMusic)
            && let Ok((Some(video_candidates), _)) = self.resolve_candidates_general(track).await
        {
            for candidate in &video_candidates {
                let Some(provider) = self.registry.get(candidate.provider) else {
                    continue;
                };
                if let Ok(source_stream) = provider.playback_source(candidate).await {
                    return Ok((candidate.clone(), source_stream));
                }
            }
        }

        bail!(
            "Не удалось найти аудио для «{}» в YouTube Music/Deezer ({})",
            track.title,
            failures.join("; ")
        )
    }

    /// Последний шанс в Auto-цепочке: общий поиск в YouTube Music БЕЗ
    /// фильтра «Композиции». Там всплывают официальные клипы удалённых
    /// из каталога треков (пример: «Розовое вино» — трека нет, клип есть).
    /// Длительность смягчена (клипы короче полных треков), поэтому успех
    /// помечается стадией MatchFoundVideoOnly — Runtime предупредит юзера.
    pub async fn resolve_candidates_general(
        &self,
        track: &TrackRef,
    ) -> Result<(Option<Vec<TrackRef>>, ResolveStage)> {
        let Some(ytm) = self.registry.get(ProviderKind::YouTubeMusic) else {
            bail!("YouTube Music не подключён");
        };
        let primary_query = search_query(track);
        let mut tracks = run_general_ytm_search(ytm.as_ref(), &primary_query).await?;
        let mut candidates = best_candidates_video(track, &tracks);

        if candidates.is_empty() {
            let artist = primary_artist(track);
            let clean_title = clean_title_query(track);
            let mut fallbacks = Vec::new();
            if !artist.is_empty() && !clean_title.is_empty() {
                fallbacks.push(format!("{artist} {clean_title}"));
            }
            let title_artist = clean_search_query(track);
            if !title_artist.is_empty() {
                fallbacks.push(title_artist);
            }
            for fallback_query in fallbacks {
                if fallback_query == primary_query {
                    continue;
                }
                if let Ok(extra_tracks) = run_general_ytm_search(ytm.as_ref(), &fallback_query).await
                    && !extra_tracks.is_empty()
                {
                    tracks = extra_tracks;
                    candidates = best_candidates_video(track, &tracks);
                    if !candidates.is_empty() {
                        break;
                    }
                }
            }
        }

        if candidates.is_empty() {
            crate::dlog!(
                "[resolver] MATCH_NOT_FOUND: «{}» → youtube_music general (в выдаче: {})",
                track.title,
                tracks.len()
            );
            return Ok((None, ResolveStage::MatchNotFound));
        }
        crate::dlog!(
            "[resolver] MATCH_FOUND_VIDEO_ONLY: «{}» → youtube_music general ({} канд., лучший «{}»)",
            track.title,
            candidates.len(),
            candidates[0].track.title
        );
        let matched: Vec<TrackRef> = candidates
            .into_iter()
            .take(MAX_CANDIDATES)
            .map(|candidate| candidate.track)
            .collect();
        // В кэш общего поиска не пишем: честный поиск мог бы потом
        // найти полноценный трек — не закрепляем клип-версию навсегда
        Ok((Some(matched), ResolveStage::MatchFoundVideoOnly))
    }
}
