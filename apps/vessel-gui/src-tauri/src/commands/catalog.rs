use vessel_core::model::TrackRef;

use super::common::{lock, provider_kind_from_str, CoreState};

#[tauri::command]
pub async fn search(
    core: CoreState<'_>,
    query: String,
    provider: Option<String>,
) -> Result<crate::SearchOutcome, String> {
    let registry = {
        let core = lock(&core);
        core.runtime.provider_registry()
    };
    if registry.is_empty() {
        return Err(
            "Сначала добавь SoundCloud client_id или Yandex OAuth в Настройках".to_string(),
        );
    }
    let query = query.trim().to_string();
    if query.is_empty() {
        return Ok(crate::SearchOutcome {
            tracks: Vec::new(),
            failures: Vec::new(),
        });
    }
    let selection = match vessel_core::catalog_domain::parse_search_provider(provider.as_deref())? {
        Some(sel) => sel,
        None => {
            return Ok(crate::SearchOutcome {
                tracks: Vec::new(),
                failures: Vec::new(),
            });
        }
    };
    let pages = registry.search(&query, selection).await;
    let (tracks, failures) = vessel_core::runtime::merge_pages(pages);
    Ok(crate::SearchOutcome { tracks, failures })
}

#[tauri::command]
pub async fn search_collections(
    core: CoreState<'_>,
    query: String,
    kind: String,
    provider: Option<String>,
) -> Result<Vec<vessel_core::provider::CollectionItem>, String> {
    let kind = vessel_core::catalog_domain::parse_collection_kind(&kind)?;
    let query = query.trim().to_string();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let (registry, filter_kinds) = {
        let core = lock(&core);
        let registry = core.runtime.provider_registry();
        let pref = core
            .config
            .recommendation_providers
            .as_deref()
            .or(core.config.wave_providers.as_deref());
        let kinds = vessel_core::recommendation::parse_provider_filter(pref);
        (registry, kinds)
    };
    if registry.is_empty() {
        return Err("Сначала добавь ключ провайдера в Настройках".to_string());
    }
    let target_kind = match provider
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all")
    {
        Some(s) => Some(provider_kind_from_str(s)?),
        None => None,
    };
    let kinds = vessel_core::catalog_domain::select_collection_providers(
        kind,
        target_kind,
        filter_kinds,
        |k| registry.get(k).is_some(),
    );
    if kinds.is_empty() {
        return Ok(Vec::new());
    }
    let take_count = if target_kind.is_some() { 24 } else { 6 };
    let per_provider_timeout = std::time::Duration::from_millis(4000);
    let query = query.clone();
    let jobs = kinds
        .into_iter()
        .filter_map(|kind| registry.get(kind).map(|provider| (kind, provider)))
        .map(|(provider_kind, provider)| {
            let query = query.clone();
            async move {
                match tokio::time::timeout(
                    per_provider_timeout,
                    provider.search_collections(&query, kind),
                )
                .await
                {
                    Ok(Ok(found)) => {
                        vessel_core::dlog!(
                            "[search_collections] {provider_kind:?} {kind:?}: {} шт.",
                            found.len()
                        );
                        found
                    }
                    Ok(Err(error)) => {
                        vessel_core::dlog!("[search_collections] {provider_kind:?}: {error:#}");
                        Vec::new()
                    }
                    Err(_) => {
                        vessel_core::dlog!("[search_collections] {provider_kind:?}: timeout");
                        Vec::new()
                    }
                }
            }
        })
        .collect::<Vec<_>>();
    let raw_results = futures_util::future::join_all(jobs).await;
    let items = vessel_core::catalog_domain::filter_and_interleave_collections(
        raw_results,
        take_count,
    );
    vessel_core::dlog!(
        "[search_collections] итого {} для '{}' ({kind:?})",
        items.len(),
        query
    );
    Ok(items)
}

#[tauri::command]
pub async fn resolve_artist_profile(
    core: CoreState<'_>,
    artist: String,
    provider: Option<String>,
    artist_id: Option<String>,
) -> Result<vessel_core::artist_resolver::ResolvedArtistProfile, String> {
    let provider_kind = provider
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(vessel_core::model::ProviderKind::parse);
    let (registry, storage, local_tracks) = {
        let core = lock(&core);
        (
            core.runtime.provider_registry(),
            core.storage.clone(),
            core.app.library.clone(),
        )
    };
    let mut resolved = vessel_core::artist_resolver::resolve_artist_profile(
        &registry,
        &artist,
        provider_kind,
        artist_id.as_deref(),
        &local_tracks,
    )
    .await;
    // Безопасный ленивый backfill `artist_ids` в локальную библиотеку:
    // пишем ТОЛЬКО при точном совпадении имени профиля и провайдера (никогда для soft-матча!).
    if let Some(ref target) = resolved.target {
        let clicked_norm = vessel_core::artist_resolver::normalize_artist_name(&artist);
        let resolved_norm = vessel_core::artist_resolver::normalize_artist_name(&resolved.profile.name);
        let provider_matches = provider_kind.is_none_or(|p| p == target.provider);
        if provider_matches && !clicked_norm.is_empty() && clicked_norm == resolved_norm {
            let st_bf = storage.clone();
            let prov_bf = target.provider;
            let name_bf = artist.clone();
            let id_bf = target.id.clone();
            let updated = tokio::task::spawn_blocking(move || {
                st_bf.backfill_artist_id(prov_bf, &name_bf, &id_bf).unwrap_or(0)
            })
            .await
            .unwrap_or(0);
            if updated > 0 {
                let mut core_guard = lock(&core);
                for tr in &mut core_guard.app.library {
                    if tr.provider != target.provider {
                        continue;
                    }
                    for (idx, a) in tr.artists.iter().enumerate() {
                        if vessel_core::artist_resolver::normalize_artist_name(a) == clicked_norm {
                            if tr.artist_ids.len() <= idx {
                                tr.artist_ids.resize(idx + 1, None);
                            }
                            if tr.artist_ids[idx].is_none() {
                                tr.artist_ids[idx] = Some(target.id.clone());
                            }
                        }
                    }
                }
            }
        }
    }
    // Читаем SQLite-историю ТОЛЬКО если сработал крайний fallback без целевого профиля и треков мало
    // (фильтруем локально без повторного сетевого поиска).
    if resolved.target.is_none()
        && resolved
            .fallback_tracks
            .as_ref()
            .is_some_and(|t| t.len() < 5)
        && let Ok(Ok(history)) =
            tokio::task::spawn_blocking(move || storage.recent_history(100)).await
    {
        let q_lower = artist.trim().to_lowercase();
        if !q_lower.is_empty() {
            let mut existing: std::collections::HashSet<String> = resolved
                .fallback_tracks
                .as_ref()
                .into_iter()
                .flatten()
                .map(TrackRef::provider_key)
                .collect();
            let strict_provider =
                provider_kind.filter(|k| *k != vessel_core::model::ProviderKind::Spotify);
            let mut added = Vec::new();
            for entry in history {
                let tr = entry.track;
                if let Some(prov) = strict_provider
                    && tr.provider != prov
                {
                    continue;
                }
                if !existing.insert(tr.provider_key()) {
                    continue;
                }
                if tr.artists.iter().any(|a| {
                    let norm = a.trim().to_lowercase();
                    !norm.is_empty()
                        && (norm == q_lower
                            || (q_lower.chars().count() >= 3 && norm.contains(&q_lower))
                            || (norm.chars().count() >= 3 && q_lower.contains(&norm)))
                }) {
                    added.push(tr);
                }
            }
            if !added.is_empty()
                && let Some(ref mut fb) = resolved.fallback_tracks
            {
                fb.extend(added);
                resolved.profile.popular_tracks = fb.iter().take(20).cloned().collect();
                if resolved.profile.avatar_url.is_none() {
                    resolved.profile.avatar_url =
                        fb.first().and_then(|t| t.artwork_url.clone());
                }
            }
        }
    }
    Ok(resolved)
}

#[tauri::command]
pub async fn artist_profile(
    core: CoreState<'_>,
    provider: String,
    artist_id: String,
) -> Result<vessel_core::provider::ArtistProfile, String> {
    let kind = provider_kind_from_str(&provider)?;
    if kind == vessel_core::model::ProviderKind::Spotify {
        return Err("Spotify не используется для карточек артистов".to_string());
    }
    let registry = {
        let core = lock(&core);
        core.runtime.provider_registry()
    };
    let provider_impl = registry
        .get(kind)
        .ok_or_else(|| "провайдер не подключён".to_string())?;
    provider_impl
        .artist_profile(artist_id.trim())
        .await
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub async fn artist_all_tracks(
    core: CoreState<'_>,
    provider: String,
    artist_id: String,
) -> Result<Vec<TrackRef>, String> {
    let kind = provider_kind_from_str(&provider)?;
    if kind == vessel_core::model::ProviderKind::Spotify {
        return Err("Spotify не используется для карточек артистов".to_string());
    }
    let registry = {
        let core = lock(&core);
        core.runtime.provider_registry()
    };
    let provider_impl = registry
        .get(kind)
        .ok_or_else(|| "провайдер не подключён".to_string())?;
    provider_impl
        .artist_all_tracks(artist_id.trim())
        .await
        .map_err(|e| format!("{e:#}"))
}

/// Загружает краткую биографию артиста из Wikipedia REST API на стороне Rust
/// (обходит CSP `connect-src` WebView, с жёстким лимитом размера 256 КиБ и без произвольных редиректов).
#[tauri::command]
pub async fn fetch_wikipedia_artist_bio(
    lang: String,
    artist_name: String,
) -> Result<Option<String>, String> {
    let wiki_lang = match lang.trim().to_ascii_lowercase().as_str() {
        "ru" => "ru",
        "en" => "en",
        _ => return Err("Неподдерживаемый язык Wikipedia (разрешены только ru и en)".to_string()),
    };
    let name = artist_name.trim();
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.chars().count() > 200
        || name.chars().any(|c| c.is_control())
    {
        return Ok(None);
    }

    let expected_host = format!("{wiki_lang}.wikipedia.org");
    let encoded = vessel_core::catalog_domain::percent_encode_wiki_segment(name);
    let initial_url = format!("https://{expected_host}/api/rest_v1/page/summary/{encoded}");
    let mut current = url::Url::parse(&initial_url).map_err(|_| "Некорректный URL Wikipedia".to_string())?;

    // shared_image_direct_client уже сконфигурирован с Policy::none() и 8s timeout.
    let client = vessel_core::media::download::shared_image_direct_client();
    let user_agent = format!(
        "VesselDesktop/{} (https://github.com/shprotik1337/vessel)",
        vessel_core::APP_VERSION
    );

    const MAX_WIKI_SUMMARY_BYTES: usize = 256 * 1024;
    let mut resp = None;
    for _ in 0..=2 {
        let Ok(r) = client
            .get(current.clone())
            .header("User-Agent", &user_agent)
            .header("Accept", "application/json")
            .timeout(std::time::Duration::from_secs(8))
            .send()
            .await
        else {
            return Ok(None);
        };
        if r.status().is_redirection() {
            let Some(loc) = r.headers().get("location").and_then(|v| v.to_str().ok()) else {
                return Ok(None);
            };
            let Ok(next) = current.join(loc) else {
                return Ok(None);
            };
            if !vessel_core::catalog_domain::is_safe_wiki_redirect(&next, &expected_host) {
                return Ok(None);
            }
            current = next;
            continue;
        }
        resp = Some(r);
        break;
    }

    let Some(r) = resp else {
        return Ok(None);
    };
    if !r.status().is_success() {
        return Ok(None);
    }

    let Some(bytes) = vessel_core::media::download::read_response_bytes_capped(
        r,
        MAX_WIKI_SUMMARY_BYTES,
    )
    .await
    else {
        return Ok(None);
    };

    #[derive(serde::Deserialize)]
    struct WikiSummaryResponse {
        #[serde(rename = "type")]
        kind: Option<String>,
        extract: Option<String>,
    }

    let Ok(parsed) = serde_json::from_slice::<WikiSummaryResponse>(&bytes) else {
        return Ok(None);
    };
    if parsed.kind.as_deref() == Some("disambiguation") {
        return Ok(None);
    }
    Ok(parsed.extract.filter(|s| !s.trim().is_empty()))
}

#[tauri::command]
pub async fn get_artist_extras(
    core: CoreState<'_>,
    name: String,
) -> Result<Option<vessel_core::protocol::GeniusArtistResponse>, String> {
    let name = name.trim();
    if name.is_empty() {
        return Ok(None);
    }
    let secrets_file = {
        let core = lock(&core);
        core.paths.secrets_file.clone()
    };
    let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
    let client = match super::auth::official_client_with_secrets(secrets).await {
        Ok(c) => c,
        Err(_) => return Ok(None),
    };
    match client.genius_artist(name).await {
        Ok(res) => Ok(Some(res)),
        Err(err) => {
            vessel_core::dlog!("[get_artist_extras] error for {}: {err}", name);
            Ok(None)
        }
    }
}

#[tauri::command]
pub async fn get_related(
    core: CoreState<'_>,
    track: TrackRef,
    limit: Option<usize>,
) -> Result<Vec<TrackRef>, String> {
    let registry = {
        let core = lock(&core);
        core.runtime.provider_registry()
    };
    let Some(provider) = registry.get(track.provider) else {
        return Err("провайдер трека не подключён".to_string());
    };
    provider
        .related(&track, limit.unwrap_or(20))
        .await
        .map_err(|e| format!("{e:#}"))
}

/// Возвращает рекомендации для «Моей волны» / пустого Search.
/// source: "favorites" | "playlists".
/// Если source == "playlists" и передан playlist_id — волна строится из треков этого плейлиста.
/// providers: "all" или "soundcloud,deezer,yandex,spotify".
#[tauri::command]
pub async fn get_wave_recommendations(
    core: CoreState<'_>,
    source: String,
    size: Option<usize>,
    playlist_id: Option<uuid::Uuid>,
    providers: Option<String>,
) -> Result<Vec<TrackRef>, String> {
    let (registry, storage, wave_config, excluded_playlists, include_playlists) = {
        let core = lock(&core);
        (
            core.runtime.provider_registry(),
            core.storage.clone(),
            core.config.wave_providers.clone(),
            core.config.excluded_recommendation_playlist_ids.clone(),
            core.config.include_playlists_in_recommendations,
        )
    };
    if registry.is_empty() {
        return Err(
            "Сначала добавь SoundCloud client_id или Yandex OAuth в Настройках".to_string(),
        );
    }
    let src = vessel_core::recommendation::RecommendationSource::normalize(&source);
    let explicit_filter = providers.as_deref().filter(|s| !s.trim().is_empty());
    let filter = explicit_filter.or(wave_config.as_deref());
    let result = if src == vessel_core::recommendation::RecommendationSource::Playlists {
        if let Some(pid) = playlist_id {
            vessel_core::recommendation::recommend_from_playlist(
                &registry,
                &storage,
                pid,
                size.unwrap_or(20),
                filter,
            )
            .await
        } else {
            vessel_core::recommendation::recommend(
                &registry,
                &storage,
                src,
                size.unwrap_or(20),
                filter,
                include_playlists,
                &excluded_playlists,
            )
            .await
        }
    } else {
        vessel_core::recommendation::recommend(
            &registry,
            &storage,
            src,
            size.unwrap_or(20),
            filter,
            include_playlists,
            &excluded_playlists,
        )
        .await
    };
    Ok(result.tracks)
}

/// Текущий выбранный источник «Моей волны» ("favorites" | "playlists").
#[tauri::command]
pub async fn get_wave_source(core: CoreState<'_>) -> Result<String, String> {
    let core = lock(&core);
    Ok(core
        .config
        .wave_source
        .clone()
        .unwrap_or_else(|| "favorites".to_string()))
}

/// Сохраняет выбранный источник «Моей волны».
#[tauri::command]
pub async fn set_wave_source(core: CoreState<'_>, source: String) -> Result<(), String> {
    let mut core = lock(&core);
    let normalized = vessel_core::recommendation::RecommendationSource::normalize(&source).as_str();
    core.config.wave_source = Some(normalized.to_string());
    core.app.config_dirty = true;
    Ok(())
}

/// Выбранные провайдеры «Моей волны» ("all" или "soundcloud,deezer,yandex,spotify").
#[tauri::command]
pub async fn get_wave_providers(core: CoreState<'_>) -> Result<String, String> {
    let core = lock(&core);
    Ok(core
        .config
        .wave_providers
        .clone()
        .unwrap_or_else(|| "all".to_string()))
}

/// Сохраняет выбранные провайдеры «Моей волны».
#[tauri::command]
pub async fn set_wave_providers(core: CoreState<'_>, providers: String) -> Result<(), String> {
    let mut core = lock(&core);
    let normalized = if providers.trim().is_empty() {
        "all".to_string()
    } else {
        providers.trim().to_string()
    };
    core.config.wave_providers = Some(normalized);
    core.app.config_dirty = true;
    Ok(())
}

/// Выбранные провайдеры для рекомендаций в поиске (отдельно от волны).
#[tauri::command]
pub async fn get_recommendation_providers(core: CoreState<'_>) -> Result<String, String> {
    let core = lock(&core);
    Ok(core
        .config
        .recommendation_providers
        .clone()
        .unwrap_or_else(|| "all".to_string()))
}

/// Сохраняет выбранные провайдеры для рекомендаций в поиске.
#[tauri::command]
pub async fn set_recommendation_providers(
    core: CoreState<'_>,
    providers: String,
) -> Result<(), String> {
    let storage = {
        let mut core = lock(&core);
        let normalized = if providers.trim().is_empty() {
            "all".to_string()
        } else {
            providers.trim().to_string()
        };
        core.config.recommendation_providers = Some(normalized);
        core.app.config_dirty = true;
        core.storage.clone()
    };
    let _ = tokio::task::spawn_blocking(move || {
        let _ = storage.clear_recommendation_cache();
    })
    .await;
    Ok(())
}

#[tauri::command]
pub async fn get_include_playlists_in_recommendations(core: CoreState<'_>) -> Result<bool, String> {
    let core = lock(&core);
    Ok(core.config.include_playlists_in_recommendations)
}

#[tauri::command]
pub async fn set_include_playlists_in_recommendations(
    core: CoreState<'_>,
    enabled: bool,
) -> Result<(), String> {
    let storage = {
        let mut core = lock(&core);
        core.config.include_playlists_in_recommendations = enabled;
        core.app.config_dirty = true;
        core.storage.clone()
    };
    let _ = tokio::task::spawn_blocking(move || {
        let _ = storage.clear_recommendation_cache();
    })
    .await;
    Ok(())
}

#[tauri::command]
pub async fn get_excluded_recommendation_playlists(
    core: CoreState<'_>,
) -> Result<Vec<String>, String> {
    let core = lock(&core);
    Ok(core.config.excluded_recommendation_playlist_ids.clone())
}

#[tauri::command]
pub async fn toggle_playlist_taste_exclusion(
    core: CoreState<'_>,
    playlist_id: String,
) -> Result<bool, String> {
    let (storage, is_now_excluded) = {
        let mut core = lock(&core);
        let target = playlist_id.trim();
        let is_now_excluded = if let Some(pos) = core
            .config
            .excluded_recommendation_playlist_ids
            .iter()
            .position(|id| id == target)
        {
            core.config.excluded_recommendation_playlist_ids.remove(pos);
            false
        } else {
            core.config
                .excluded_recommendation_playlist_ids
                .push(target.to_string());
            true
        };
        core.app.config_dirty = true;
        (core.storage.clone(), is_now_excluded)
    };
    let _ = tokio::task::spawn_blocking(move || {
        let _ = storage.clear_recommendation_cache();
    })
    .await;
    Ok(is_now_excluded)
}

#[tauri::command]
pub async fn get_personal_mixes(
    core: CoreState<'_>,
    force_refresh: Option<bool>,
    providers: Option<String>,
) -> Result<Vec<vessel_core::recommendation::MixItem>, String> {
    let start_gen = vessel_core::vault_sync::current_account_generation();
    let (registry, storage, rec_config, secrets_file, library, include_pl, excl_pl, account_scope) = {
        let core = lock(&core);
        let scope = match &core.account_state {
            vessel_core::user::AccountState::Authenticated { user_id, .. } => user_id.clone(),
            _ => "guest".to_string(),
        };
        (
            core.runtime.provider_registry(),
            core.storage.clone(),
            core.config.recommendation_providers.clone(),
            core.paths.secrets_file.clone(),
            core.app.library.clone(),
            core.config.include_playlists_in_recommendations,
            core.config.excluded_recommendation_playlist_ids.clone(),
            scope,
        )
    };
    let explicit_filter = providers.as_deref().filter(|s| !s.trim().is_empty());
    let filter = explicit_filter.or(rec_config.as_deref());
    let allowed_providers: Vec<vessel_core::model::ProviderKind> =
        vessel_core::recommendation::parse_provider_filter(filter)
            .unwrap_or_else(|| vessel_core::catalog_domain::DEFAULT_CATALOG_PROVIDERS.to_vec())
            .into_iter()
            .filter(|p| *p != vessel_core::model::ProviderKind::Spotify)
            .collect();
    if allowed_providers.is_empty() {
        return Ok(Vec::new());
    }
    let force = force_refresh.unwrap_or(false);

    let mut prov_sorted: Vec<&'static str> =
        allowed_providers.iter().map(|p| p.as_str()).collect();
    prov_sorted.sort_unstable();
    let srv_cache_key = format!(
        "personal_mixes_srv_v2_{}_{}",
        account_scope,
        prov_sorted.join("_")
    );

    if !force {
        let storage_c = storage.clone();
        let key_c = srv_cache_key.clone();
        if let Ok(Some(cached)) = tokio::task::spawn_blocking(move || {
            if vessel_core::vault_sync::current_account_generation() != start_gen {
                return None;
            }
            storage_c
                .get_cached_recommendation(&key_c, 4 * 3600)
                .ok()
                .flatten()
                .and_then(|json| {
                    serde_json::from_str::<Vec<vessel_core::recommendation::MixItem>>(&json).ok()
                })
                .filter(|mixes| !mixes.is_empty())
        })
        .await
        {
            return Ok(cached);
        }
    }

    // 1) Основной путь: серверная генерация Персональных миксов (`POST /api/v1/recommendations/mixes`)
    // за 1 HTTP-запрос из серверного каталога/телеметрии вместо шторма локальных `/providers/*/search`.
    let storage_seeds = storage.clone();
    let (db_library, history_tracks) = tokio::task::spawn_blocking(move || {
        let lib = storage_seeds.library_tracks().unwrap_or_default();
        let hist: Vec<TrackRef> = storage_seeds
            .recent_history(40)
            .unwrap_or_default()
            .into_iter()
            .filter(|entry| !entry.skipped)
            .map(|entry| entry.track)
            .collect();
        (lib, hist)
    })
    .await
    .unwrap_or_default();
    let effective_library = if db_library.is_empty() {
        &library[..]
    } else {
        &db_library[..]
    };
    let (liked_tracks, seed_tracks) = vessel_core::catalog_domain::collect_wave_seeds(
        effective_library,
        &history_tracks,
        60,
        30,
    );

    let req = vessel_core::protocol::ServerPersonalMixesRequest {
        providers: allowed_providers.clone(),
        liked_tracks,
        seed_tracks,
        limit: 12,
        force_refresh: force,
    };

    let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
    if let Ok(client) = super::auth::official_client_with_secrets(secrets).await {
        if let Ok(resp) = client.personal_mixes(&req).await {
            if !resp.mixes.is_empty() {
                if vessel_core::vault_sync::current_account_generation() == start_gen
                    && let Ok(json) = serde_json::to_string(&resp.mixes)
                {
                    let storage_c = storage.clone();
                    let key_c = srv_cache_key.clone();
                    let _ = tokio::task::spawn_blocking(move || {
                        if vessel_core::vault_sync::current_account_generation() == start_gen {
                            let _ = storage_c.set_cached_recommendation(&key_c, &json);
                        }
                    })
                    .await;
                }
                return Ok(resp.mixes);
            }
        }
    }

    // 2) Оффлайн-резерв (ограниченный, <= 6 поисковых запросов)
    vessel_core::recommendation::get_or_generate_personal_mixes(
        &storage,
        &registry,
        &library,
        &allowed_providers,
        force,
        include_pl,
        &excl_pl,
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_explore_content(
    core: CoreState<'_>,
    force_refresh: Option<bool>,
    providers: Option<String>,
) -> Result<vessel_core::recommendation::ExploreContent, String> {
    let start_gen = vessel_core::vault_sync::current_account_generation();
    let (registry, storage, rec_config, secrets_file, library, include_pl, excl_pl, account_scope) = {
        let core = lock(&core);
        let scope = match &core.account_state {
            vessel_core::user::AccountState::Authenticated { user_id, .. } => user_id.clone(),
            _ => "guest".to_string(),
        };
        (
            core.runtime.provider_registry(),
            core.storage.clone(),
            core.config.recommendation_providers.clone(),
            core.paths.secrets_file.clone(),
            core.app.library.clone(),
            core.config.include_playlists_in_recommendations,
            core.config.excluded_recommendation_playlist_ids.clone(),
            scope,
        )
    };
    let explicit_filter = providers.as_deref().filter(|s| !s.trim().is_empty());
    let filter = explicit_filter.or(rec_config.as_deref());
    let allowed_providers = vessel_core::recommendation::parse_provider_filter(filter)
        .unwrap_or_else(|| vessel_core::catalog_domain::DEFAULT_CATALOG_PROVIDERS.to_vec());
    let force = force_refresh.unwrap_or(false);

    let mut prov_sorted: Vec<&'static str> =
        allowed_providers.iter().map(|p| p.as_str()).collect();
    prov_sorted.sort_unstable();
    let srv_cache_key = format!(
        "explore_srv_v2_{}_{}",
        account_scope,
        prov_sorted.join("_")
    );

    if !force {
        let storage_c = storage.clone();
        let key_c = srv_cache_key.clone();
        if let Ok(Some(cached)) = tokio::task::spawn_blocking(move || {
            if vessel_core::vault_sync::current_account_generation() != start_gen {
                return None;
            }
            storage_c
                .get_cached_recommendation(&key_c, 4 * 3600)
                .ok()
                .flatten()
                .and_then(|json| {
                    serde_json::from_str::<vessel_core::recommendation::ExploreContent>(&json).ok()
                })
                .filter(|c| !c.artists.is_empty() || !c.albums.is_empty())
        })
        .await
        {
            return Ok(cached);
        }
    }

    // 1) Основной путь: серверный Explore с графом co_listens и 4ч/24ч кэшем
    let storage_seeds = storage.clone();
    let (db_library, history_tracks) = tokio::task::spawn_blocking(move || {
        let lib = storage_seeds.library_tracks().unwrap_or_default();
        let hist: Vec<TrackRef> = storage_seeds
            .recent_history(40)
            .unwrap_or_default()
            .into_iter()
            .filter(|entry| !entry.skipped)
            .map(|entry| entry.track)
            .collect();
        (lib, hist)
    })
    .await
    .unwrap_or_default();
    let effective_library = if db_library.is_empty() {
        &library[..]
    } else {
        &db_library[..]
    };
    let (liked_tracks, seed_tracks) = vessel_core::catalog_domain::collect_wave_seeds(
        effective_library,
        &history_tracks,
        60,
        30,
    );

    let req = vessel_core::protocol::ServerExploreRequest {
        providers: allowed_providers.clone(),
        liked_tracks,
        seed_tracks,
        limit: 12,
        force_refresh: force,
    };

    let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
    if let Ok(client) = super::auth::official_client_with_secrets(secrets).await {
        if let Ok(resp) = client.explore_recommendations(&req).await {
            if !resp.artists.is_empty() || !resp.albums.is_empty() {
                let content = vessel_core::recommendation::ExploreContent {
                    albums: resp.albums,
                    artists: resp.artists,
                };
                if vessel_core::vault_sync::current_account_generation() == start_gen
                    && let Ok(json) = serde_json::to_string(&content)
                {
                    let storage_c = storage.clone();
                    let key_c = srv_cache_key.clone();
                    let _ = tokio::task::spawn_blocking(move || {
                        if vessel_core::vault_sync::current_account_generation() == start_gen {
                            let _ = storage_c.set_cached_recommendation(&key_c, &json);
                        }
                    })
                    .await;
                }
                return Ok(content);
            }
        }
    }

    // 2) Оффлайн-резерв
    vessel_core::recommendation::get_or_generate_explore_content(
        &storage,
        &registry,
        &library,
        &allowed_providers,
        force,
        include_pl,
        &excl_pl,
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_home_recommendations(
    core: CoreState<'_>,
    size: Option<usize>,
    force_refresh: Option<bool>,
    providers: Option<String>,
) -> Result<Vec<TrackRef>, String> {
    let start_gen = vessel_core::vault_sync::current_account_generation();
    let (registry, storage, rec_config, secrets_file, app_library, account_scope) = {
        let core = lock(&core);
        let scope = match &core.account_state {
            vessel_core::user::AccountState::Authenticated { user_id, .. } => user_id.clone(),
            _ => "guest".to_string(),
        };
        (
            core.runtime.provider_registry(),
            core.storage.clone(),
            core.config.recommendation_providers.clone(),
            core.paths.secrets_file.clone(),
            core.app.library.clone(),
            scope,
        )
    };
    let explicit_filter = providers.as_deref().filter(|s| !s.trim().is_empty());
    let filter = explicit_filter.or(rec_config.as_deref());
    let limit = size.unwrap_or(24);
    let force = force_refresh.unwrap_or(false);

    // 1) Основной путь: серверные «Рекомендации» на базе телеметрии, co_listens и всех активных провайдеров (вкл. SoundCloud).
    let allowed_providers = vessel_core::recommendation::parse_provider_filter(filter)
        .unwrap_or_else(|| vessel_core::catalog_domain::DEFAULT_CATALOG_PROVIDERS.to_vec());

    let mut prov_sorted: Vec<&'static str> =
        allowed_providers.iter().map(|p| p.as_str()).collect();
    prov_sorted.sort_unstable();
    let srv_cache_key = format!(
        "home_recs_srv_v2_{}_{}_{}",
        account_scope,
        prov_sorted.join("_"),
        limit
    );

    if !force {
        let storage_c = storage.clone();
        let key_c = srv_cache_key.clone();
        if let Ok(Some(cached)) = tokio::task::spawn_blocking(move || {
            if vessel_core::vault_sync::current_account_generation() != start_gen {
                return None;
            }
            storage_c
                .get_cached_recommendation(&key_c, 4 * 3600)
                .ok()
                .flatten()
                .and_then(|json| serde_json::from_str::<Vec<TrackRef>>(&json).ok())
                .filter(|tracks| !tracks.is_empty())
        })
        .await
        {
            return Ok(cached);
        }
    }

    let storage_seeds = storage.clone();
    let (db_library, history_tracks) = tokio::task::spawn_blocking(move || {
        let lib = storage_seeds.library_tracks().unwrap_or_default();
        let hist: Vec<TrackRef> = storage_seeds
            .recent_history(40)
            .unwrap_or_default()
            .into_iter()
            .filter(|entry| !entry.skipped)
            .map(|entry| entry.track)
            .collect();
        (lib, hist)
    })
    .await
    .unwrap_or_default();
    let effective_library = if db_library.is_empty() {
        &app_library[..]
    } else {
        &db_library[..]
    };
    let (liked_tracks, seed_tracks) = vessel_core::catalog_domain::collect_wave_seeds(
        effective_library,
        &history_tracks,
        60,
        30,
    );

    let req = vessel_core::protocol::ServerHomeRecommendationsRequest {
        providers: allowed_providers,
        liked_tracks,
        seed_tracks,
        exclude_canonical_keys: Vec::new(),
        limit,
        force_refresh: force,
    };

    let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
    if let Ok(client) = super::auth::official_client_with_secrets(secrets).await {
        if let Ok(resp) = client.home_recommendations(&req).await {
            if !resp.tracks.is_empty() {
                if vessel_core::vault_sync::current_account_generation() == start_gen
                    && let Ok(json) = serde_json::to_string(&resp.tracks)
                {
                    let storage_c = storage.clone();
                    let key_c = srv_cache_key.clone();
                    let _ = tokio::task::spawn_blocking(move || {
                        if vessel_core::vault_sync::current_account_generation() == start_gen {
                            let _ = storage_c.set_cached_recommendation(&key_c, &json);
                        }
                    })
                    .await;
                }
                return Ok(resp.tracks);
            }
        }
    }

    // 2) Оффлайн / резервный путь: чистый локальный движок без заглушек
    vessel_core::recommendation::generate_home_recommendations(
        &storage,
        &registry,
        limit,
        filter,
        force,
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_next_autoplay_chunk(
    core: CoreState<'_>,
    context: vessel_core::wave::QueueContext,
    size: Option<usize>,
    providers: Option<String>,
    seed_tracks: Option<Vec<TrackRef>>,
    exclude_canonical_keys: Option<Vec<String>>,
    context_kind: Option<String>,
) -> Result<Vec<TrackRef>, String> {
    let (registry, storage, secrets_file, rec_config, wave_config) = {
        let core = lock(&core);
        (
            core.runtime.provider_registry(),
            core.storage.clone(),
            core.paths.secrets_file.clone(),
            core.config.recommendation_providers.clone(),
            core.config.wave_providers.clone(),
        )
    };
    let explicit_filter = providers.as_deref().filter(|s| !s.trim().is_empty());
    let filter = explicit_filter
        .or(rec_config.as_deref())
        .or(wave_config.as_deref());
    let limit = size.unwrap_or(8).clamp(4, 24);

    // 1. Сначала пробуем серверный `/api/v1/wave/autoplay` (полный доступ к графу co_listens,
    // профилю вкусов, телеметрии скипов/дослушиваний и серверному кэшу каталога).
    let allowed_providers = vessel_core::recommendation::parse_provider_filter(filter)
        .unwrap_or_else(|| vessel_core::catalog_domain::DEFAULT_CATALOG_PROVIDERS.to_vec());

    let clean_current = context
        .current_track
        .clone()
        .filter(|t| !super::common::is_local_or_file_track(t));
    let clean_seeds: Vec<TrackRef> = seed_tracks
        .unwrap_or_default()
        .into_iter()
        .filter(|t| !super::common::is_local_or_file_track(t))
        .take(24)
        .collect();
    let clean_recent: Vec<TrackRef> = context
        .recent_played
        .iter()
        .filter(|t| !super::common::is_local_or_file_track(t))
        .cloned()
        .take(20)
        .collect();

    if clean_current.is_some() || !clean_seeds.is_empty() || !clean_recent.is_empty() {
        let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
        if let Ok(client) = super::auth::official_client_with_secrets(secrets).await {
            let batch = storage.peek_telemetry_batch(20).unwrap_or_default();
            let ack_ids: Vec<i64> = batch.iter().map(|(id, _)| *id).collect();
            let recent_events: Vec<_> = batch
                .into_iter()
                .map(|(_, ev)| ev)
                .filter(|ev| !super::common::is_local_or_file_track(&ev.track))
                .collect();

            let req = vessel_core::protocol::ServerAutoplayRequest {
                current_track: clean_current,
                seed_tracks: clean_seeds,
                recent_played: clean_recent,
                exclude_canonical_keys: exclude_canonical_keys.unwrap_or_default(),
                recent_events,
                providers: allowed_providers,
                limit,
                context_kind,
            };
            if let Ok(resp) = client.wave_autoplay(&req).await {
                if !ack_ids.is_empty() {
                    let _ = storage.ack_telemetry_ids(&ack_ids);
                }
                if !resp.tracks.is_empty() {
                    return Ok(resp.tracks);
                }
            }
        }
    }

    // 2. Оффлайн / резервный локальный фолбэк
    vessel_core::recommendation::generate_autoplay_chunk(
        &storage,
        &registry,
        context,
        limit,
        filter,
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn apply_smart_shuffle(
    core: CoreState<'_>,
    community: super::community::CommunityState<'_>,
    current_queue: Vec<TrackRef>,
    current_index: usize,
    providers: Option<String>,
    commit_queue: Option<bool>,
) -> Result<vessel_core::wave::SmartShuffleResult, String> {
    if community.is_guest_in_room() {
        return Err("В комнате воспроизведением управляет создатель".to_string());
    }
    // Валидируем все переданные треки против ApprovedPickerRegistry (защита от подмены file:// путей)
    super::common::validate_playable_tracks_async(&core, &current_queue).await?;
    let (registry, storage, rec_config, start_playback_gen, start_queue_keys) = {
        let core = lock(&core);
        let keys: Vec<String> = core.app.queue.iter().map(TrackRef::provider_key).collect();
        (
            core.runtime.provider_registry(),
            core.storage.clone(),
            core.config.recommendation_providers.clone(),
            core.app.playback_generation,
            keys,
        )
    };
    let explicit_filter = providers.as_deref().filter(|s| !s.trim().is_empty());
    let filter = explicit_filter.or(rec_config.as_deref());
    let res = vessel_core::recommendation::apply_smart_shuffle(
        &storage,
        &registry,
        current_queue,
        current_index,
        filter,
    )
    .await
    .map_err(|e| e.to_string())?;

    // Повторно проверяем роль в комнате ПОСЛЕ `.await` (защита от TOCTOU при входе в комнату)
    if community.is_guest_in_room() {
        return Err("В комнате воспроизведением управляет создатель".to_string());
    }

    // Синхронизируем очередь в core.app ТОЛЬКО если commit_queue != Some(false)
    // и за время сетевого запроса пользователь не успел запустить другой трек/плейлист.
    if commit_queue.unwrap_or(true) {
        let mut core = lock(&core);
        let cur_keys: Vec<String> = core.app.queue.iter().map(TrackRef::provider_key).collect();
        if core.app.playback_generation == start_playback_gen && cur_keys == start_queue_keys {
            if core.app.unshuffled_queue.is_none() && !core.app.queue.is_empty() {
                core.app.unshuffled_queue = Some(core.app.queue.clone());
            }
            let now_key = core.app.now_playing.as_ref().map(|t| t.provider_key());
            if let Some(now_key) = now_key {
                if let Some(pos) = res
                    .interleaved_queue
                    .iter()
                    .position(|t| t.provider_key() == now_key)
                {
                    core.app.queue_index = Some(pos);
                } else if res.interleaved_queue.is_empty() {
                    core.app.queue_index = None;
                } else {
                    core.app.queue_index = core
                        .app
                        .queue_index
                        .map(|i| i.min(res.interleaved_queue.len() - 1));
                }
            }
            core.app.queue = res.interleaved_queue.clone();
            core.app.queue_dirty = true;
        }
    }

    Ok(res)
}

#[tauri::command]
pub async fn report_now_playing(
    core: CoreState<'_>,
    track: TrackRef,
) -> Result<(), String> {
    if super::common::is_local_or_file_track(&track) {
        return Ok(());
    }
    let secrets_file = {
        let core = lock(&core);
        core.paths.secrets_file.clone()
    };
    tokio::spawn(async move {
        let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
        if let Ok(client) = super::auth::official_client_with_secrets(secrets).await {
            let _ = client.report_now_playing(&track).await;
        }
    });
    Ok(())
}

#[tauri::command]
pub async fn get_platform_now_playing(
    core: CoreState<'_>,
) -> Result<Vec<TrackRef>, String> {
    let secrets_file = {
        let core = lock(&core);
        core.paths.secrets_file.clone()
    };
    let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
    let client = super::auth::official_client_with_secrets(secrets).await?;
    client
        .platform_now_playing()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_platform_charts(
    core: CoreState<'_>,
    limit: Option<usize>,
) -> Result<vessel_core::protocol::PlatformChartsResponse, String> {
    let secrets_file = {
        let core = lock(&core);
        core.paths.secrets_file.clone()
    };
    let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
    let client = super::auth::official_client_with_secrets(secrets).await?;
    client
        .platform_charts(limit.unwrap_or(10))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_public_playlist(
    core: CoreState<'_>,
    id: String,
) -> Result<vessel_core::protocol::PublicPlaylistResponse, String> {
    let secrets_file = {
        let core = lock(&core);
        core.paths.secrets_file.clone()
    };
    let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
    let client = super::auth::official_client_with_secrets(secrets).await?;
    client
        .public_playlist(&id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn start_server_wave(
    core: CoreState<'_>,
    mood: Option<String>,
    language: Option<String>,
    style_cluster_id: Option<String>,
    novelty: Option<String>,
    size: Option<usize>,
    providers: Option<String>,
    exclude_canonical_keys: Option<Vec<String>>,
) -> Result<vessel_core::protocol::ServerWaveChunkResponse, String> {
    let (
        secrets_file,
        storage,
        wave_source,
        wave_providers_cfg,
        rec_providers_cfg,
        excluded_playlist_ids,
        app_library,
    ) = {
        let core = lock(&core);
        (
            core.paths.secrets_file.clone(),
            core.storage.clone(),
            core.config.wave_source.clone(),
            core.config.wave_providers.clone(),
            core.config.recommendation_providers.clone(),
            core.config.excluded_recommendation_playlist_ids.clone(),
            core.app.library.clone(),
        )
    };

    let explicit_filter = providers.as_deref().filter(|s| !s.trim().is_empty());
    let filter_str = explicit_filter
        .or(rec_providers_cfg.as_deref())
        .or(wave_providers_cfg.as_deref());
    let allowed_providers = vessel_core::recommendation::parse_provider_filter(filter_str)
        .unwrap_or_else(|| vessel_core::catalog_domain::DEFAULT_CATALOG_PROVIDERS.to_vec());

    let db_library = storage.library_tracks().unwrap_or_default();
    let effective_library = if db_library.is_empty() {
        &app_library[..]
    } else {
        &db_library[..]
    };
    let history_tracks: Vec<TrackRef> = storage
        .recent_history(40)
        .unwrap_or_default()
        .into_iter()
        .filter(|entry| !entry.skipped)
        .map(|entry| entry.track)
        .collect();
    let (liked_tracks, seed_tracks) = vessel_core::catalog_domain::collect_wave_seeds(
        effective_library,
        &history_tracks,
        60,
        30,
    );

    let req = vessel_core::protocol::ServerWaveStartRequest {
        mood: mood
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("ordinary")
            .to_string(),
        language: language
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("any")
            .to_string(),
        style_cluster_id: style_cluster_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "auto")
            .map(str::to_string),
        novelty: novelty
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("balance")
            .to_string(),
        providers: allowed_providers,
        source_mode: wave_source,
        excluded_playlist_ids,
        liked_tracks,
        seed_tracks,
        exclude_canonical_keys: exclude_canonical_keys.unwrap_or_default(),
        limit: size.unwrap_or(20).clamp(5, 40),
    };

    let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
    let client = super::auth::official_client_with_secrets(secrets).await?;
    client.wave_start(&req).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn next_server_wave(
    core: CoreState<'_>,
    session_id: String,
    size: Option<usize>,
    exclude_canonical_keys: Option<Vec<String>>,
) -> Result<vessel_core::protocol::ServerWaveChunkResponse, String> {
    let (secrets_file, storage) = {
        let core = lock(&core);
        (core.paths.secrets_file.clone(), core.storage.clone())
    };

    let batch = storage.peek_telemetry_batch(20).unwrap_or_default();
    let ack_ids: Vec<i64> = batch.iter().map(|(id, _)| *id).collect();
    let recent_events: Vec<_> = batch
        .into_iter()
        .map(|(_, ev)| ev)
        .filter(|ev| !super::common::is_local_or_file_track(&ev.track))
        .collect();

    let req = vessel_core::protocol::ServerWaveNextRequest {
        session_id,
        recent_events,
        exclude_canonical_keys: exclude_canonical_keys.unwrap_or_default(),
        limit: size.unwrap_or(20).clamp(5, 40),
    };

    let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
    let client = super::auth::official_client_with_secrets(secrets).await?;
    let resp = client.wave_next(&req).await.map_err(|e| e.to_string())?;
    if !ack_ids.is_empty() {
        let _ = storage.ack_telemetry_ids(&ack_ids);
    }
    Ok(resp)
}

#[tauri::command]
pub async fn get_user_taste(
    core: CoreState<'_>,
) -> Result<vessel_core::protocol::UserTasteResponse, String> {
    let secrets_file = {
        let core = lock(&core);
        core.paths.secrets_file.clone()
    };
    let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
    let client = super::auth::official_client_with_secrets(secrets).await?;
    client.user_taste().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_taste_preference(
    core: CoreState<'_>,
    cluster_id: String,
    preference: String,
    artist_norms: Option<Vec<String>>,
) -> Result<vessel_core::protocol::UserTasteResponse, String> {
    let (secrets_file, storage) = {
        let core = lock(&core);
        (core.paths.secrets_file.clone(), core.storage.clone())
    };
    let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
    let client = super::auth::official_client_with_secrets(secrets).await?;
    let req = vessel_core::protocol::SetTastePreferenceRequest {
        cluster_id,
        preference: vessel_core::protocol::TastePreference::from_str(&preference),
        artist_norms: artist_norms.unwrap_or_default(),
    };
    let resp = client
        .set_taste_preference(&req)
        .await
        .map_err(|e| e.to_string())?;
    let _ = tokio::task::spawn_blocking(move || {
        let _ = storage.clear_recommendation_cache();
    })
    .await;
    Ok(resp)
}

#[tauri::command]
pub async fn set_genre_preference(
    core: CoreState<'_>,
    genre_id: String,
    preference: String,
) -> Result<vessel_core::protocol::UserTasteResponse, String> {
    let (secrets_file, storage) = {
        let core = lock(&core);
        (core.paths.secrets_file.clone(), core.storage.clone())
    };
    let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
    let client = super::auth::official_client_with_secrets(secrets).await?;
    let req = vessel_core::protocol::SetGenrePreferenceRequest {
        genre_id,
        preference: vessel_core::protocol::TastePreference::from_str(&preference),
    };
    let resp = client
        .set_genre_preference(&req)
        .await
        .map_err(|e| e.to_string())?;
    let _ = tokio::task::spawn_blocking(move || {
        let _ = storage.clear_recommendation_cache();
    })
    .await;
    Ok(resp)
}

#[tauri::command]
pub async fn get_user_stats(
    core: CoreState<'_>,
    period: Option<String>,
) -> Result<vessel_core::protocol::UserStatsResponse, String> {
    let secrets_file = {
        let core = lock(&core);
        core.paths.secrets_file.clone()
    };
    let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
    let client = super::auth::official_client_with_secrets(secrets).await?;
    let norm = period
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("month");
    client.user_stats(norm).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_user_wrapped(
    core: CoreState<'_>,
    year: Option<i32>,
) -> Result<vessel_core::protocol::WrappedResponse, String> {
    let secrets_file = {
        let core = lock(&core);
        core.paths.secrets_file.clone()
    };
    let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
    let client = super::auth::official_client_with_secrets(secrets).await?;
    client.user_wrapped(year).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn resolve_track_url(
    core: CoreState<'_>,
    url: String,
) -> Result<TrackRef, String> {
    let secrets_file = {
        let core = lock(&core);
        core.paths.secrets_file.clone()
    };
    let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
    let client = super::auth::official_client_with_secrets(secrets).await?;
    let resp = client
        .resolve_track_url(&url)
        .await
        .map_err(|e| e.to_string())?;
    Ok(resp.track)
}

#[tauri::command]
pub async fn resolve_track_by_id(
    core: CoreState<'_>,
    provider: String,
    track_id: String,
) -> Result<TrackRef, String> {
    let secrets_file = {
        let core = lock(&core);
        core.paths.secrets_file.clone()
    };
    let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
    let client = super::auth::official_client_with_secrets(secrets).await?;
    let resp = client
        .resolve_track_by_id(&provider, &track_id)
        .await
        .map_err(|e| e.to_string())?;
    Ok(resp.track)
}

fn sanitize_client_log_for_report(raw: &str, max_chars: usize) -> String {
    let mut out = String::with_capacity(raw.len().min(max_chars));
    let chars: Vec<char> = raw.chars().collect();
    let start = chars.len().saturating_sub(max_chars);
    let slice = &chars[start..];
    let mut i = 0usize;
    while i < slice.len() {
        let rest: String = slice[i..].iter().take(48).collect();
        let low = rest.to_ascii_lowercase();
        if low.starts_with("vsl_") {
            out.push_str("[REDACTED_TOKEN]");
            i += 4;
            while i < slice.len()
                && (slice[i].is_ascii_alphanumeric() || matches!(slice[i], '_' | '-' | '.'))
            {
                i += 1;
            }
            continue;
        }
        if low.starts_with("bearer ") {
            out.push_str("Bearer [REDACTED]");
            i += 7;
            while i < slice.len() && !slice[i].is_whitespace() && slice[i] != '"' {
                i += 1;
            }
            continue;
        }
        if low.starts_with("users\\") || low.starts_with("users/") {
            let sep = slice[i + 5];
            out.push_str("Users");
            out.push(sep);
            out.push_str("<user>");
            i += 6;
            while i < slice.len()
                && slice[i] != '\\'
                && slice[i] != '/'
                && !slice[i].is_whitespace()
            {
                i += 1;
            }
            continue;
        }
        if low.starts_with("/home/") {
            out.push_str("/home/<user>");
            i += 6;
            while i < slice.len() && slice[i] != '/' && !slice[i].is_whitespace() {
                i += 1;
            }
            continue;
        }
        out.push(slice[i]);
        i += 1;
    }
    out
}

#[tauri::command]
pub async fn submit_bug_report(
    core: CoreState<'_>,
    summary: String,
    details: Option<String>,
    include_logs: Option<bool>,
) -> Result<vessel_core::protocol::BugReportResponse, String> {
    let (secrets_file, data_dir) = {
        let core = lock(&core);
        (
            core.paths.secrets_file.clone(),
            core.paths.data_dir.clone(),
        )
    };
    let attach_logs = include_logs.unwrap_or(true);
    let mut combined_log = String::new();
    if attach_logs {
        for fname in ["vessel.log", "startup-debug.log"] {
            let p = data_dir.join(fname);
            if let Ok(bytes) = std::fs::read(&p) {
                let tail_start = bytes.len().saturating_sub(140_000);
                let text = String::from_utf8_lossy(&bytes[tail_start..]);
                if !text.trim().is_empty() {
                    combined_log.push_str(&format!("=== {fname} ===\n"));
                    combined_log.push_str(&text);
                    combined_log.push('\n');
                }
            }
        }
    }
    let sanitized_log = sanitize_client_log_for_report(&combined_log, 220_000);
    let platform = format!("desktop-{}", std::env::consts::OS);
    let req = vessel_core::protocol::BugReportRequest {
        platform,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        summary,
        details: details.unwrap_or_default(),
        log_tail: sanitized_log,
    };
    let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
    let client = super::auth::official_client_with_secrets(secrets).await?;
    client
        .submit_bug_report(&req)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn take_pending_deep_link(core: CoreState<'_>) -> Option<String> {
    let data_dir = {
        let core = lock(&core);
        core.paths.data_dir.clone()
    };
    let path = data_dir.join("pending-deep-link.txt");
    let raw = std::fs::read_to_string(&path).ok()?;
    let _ = std::fs::remove_file(&path);
    let trimmed = raw.trim();
    if trimmed.starts_with("vessel://") && trimmed.len() <= 512 {
        Some(trimmed.to_string())
    } else {
        None
    }
}

#[tauri::command]
pub async fn exclude_track_from_taste(
    core: CoreState<'_>,
    track: TrackRef,
) -> Result<vessel_core::protocol::ExcludeTrackResponse, String> {
    if super::common::is_local_or_file_track(&track) {
        return Err("Локальные треки не отправляются на сервер рекомендаций".to_string());
    }
    let (secrets_file, storage) = {
        let core = lock(&core);
        (core.paths.secrets_file.clone(), core.storage.clone())
    };
    let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
    let client = super::auth::official_client_with_secrets(secrets).await?;
    let req = vessel_core::protocol::ExcludeTrackRequest { track };
    let resp = client.exclude_track(&req).await.map_err(|e| e.to_string())?;
    let _ = tokio::task::spawn_blocking(move || {
        let _ = storage.clear_recommendation_cache();
    })
    .await;
    Ok(resp)
}

#[tauri::command]
pub async fn unexclude_track_from_taste(
    core: CoreState<'_>,
    track: TrackRef,
) -> Result<(), String> {
    if super::common::is_local_or_file_track(&track) {
        return Ok(());
    }
    let (secrets_file, storage) = {
        let core = lock(&core);
        (core.paths.secrets_file.clone(), core.storage.clone())
    };
    let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
    let client = super::auth::official_client_with_secrets(secrets).await?;
    let req = vessel_core::protocol::ExcludeTrackRequest { track };
    client.unexclude_track(&req).await.map_err(|e| e.to_string())?;
    let _ = tokio::task::spawn_blocking(move || {
        let _ = storage.clear_recommendation_cache();
    })
    .await;
    Ok(())
}

#[tauri::command]
pub async fn exclude_artist_from_taste(
    core: CoreState<'_>,
    artist_name: String,
    excluded: bool,
) -> Result<vessel_core::protocol::ExcludeArtistResponse, String> {
    let (secrets_file, storage) = {
        let core = lock(&core);
        (core.paths.secrets_file.clone(), core.storage.clone())
    };
    let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
    let client = super::auth::official_client_with_secrets(secrets).await?;
    let req = vessel_core::protocol::ExcludeArtistRequest {
        artist_name,
        excluded,
    };
    let resp = client.exclude_artist(&req).await.map_err(|e| e.to_string())?;
    let _ = tokio::task::spawn_blocking(move || {
        let _ = storage.clear_recommendation_cache();
    })
    .await;
    Ok(resp)
}

#[tauri::command]
pub async fn start_track_station(
    core: CoreState<'_>,
    seed_track: TrackRef,
    size: Option<usize>,
    providers: Option<String>,
    exclude_canonical_keys: Option<Vec<String>>,
) -> Result<vessel_core::protocol::ServerWaveChunkResponse, String> {
    if super::common::is_local_or_file_track(&seed_track) {
        return Err("Станция по треку недоступна для локальных файлов".to_string());
    }
    let (secrets_file, wave_providers_cfg, rec_providers_cfg) = {
        let core = lock(&core);
        (
            core.paths.secrets_file.clone(),
            core.config.wave_providers.clone(),
            core.config.recommendation_providers.clone(),
        )
    };
    let explicit_filter = providers.as_deref().filter(|s| !s.trim().is_empty());
    let filter_str = explicit_filter
        .or(rec_providers_cfg.as_deref())
        .or(wave_providers_cfg.as_deref());
    let allowed_providers = vessel_core::recommendation::parse_provider_filter(filter_str)
        .unwrap_or_else(|| vessel_core::catalog_domain::DEFAULT_CATALOG_PROVIDERS.to_vec());

    let req = vessel_core::protocol::ServerTrackStationRequest {
        seed_track,
        providers: allowed_providers,
        exclude_canonical_keys: exclude_canonical_keys.unwrap_or_default(),
        limit: size.unwrap_or(20).clamp(8, 40),
    };
    let secrets = vessel_core::secrets::SecretStore::new(secrets_file);
    let client = super::auth::official_client_with_secrets(secrets).await?;
    client.track_station(&req).await.map_err(|e| e.to_string())
}
