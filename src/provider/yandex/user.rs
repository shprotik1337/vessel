use anyhow::{Context, Result, bail};
use serde_json::Value;
use url::Url;
use yandex_music::{
    API_PATH, YandexMusicClient,
    api::{
        playlist::get_playlist::GetPlaylistOptions,
        search::get_search::SearchOptions,
        track::{get_liked_tracks::GetLikedTracksOptions, get_tracks::GetTracksOptions},
    },
    model::search::SearchType,
};

use crate::model::{ProviderKind, TrackRef};

use super::{normalizovat_track, playlist::load_named_playlist_page, playlist_tracks::zagruzit_treki_pleilista};

pub(super) async fn liked_tracks(
    client: &YandexMusicClient,
    profile_url: Option<&str>,
) -> Result<Vec<TrackRef>> {
    if let Some(raw_profile) = profile_url.map(str::trim).filter(|s| !s.is_empty()) {
        return liked_tracks_for_profile(client, raw_profile).await;
    }

    let status = client
        .get_account_status()
        .await
        .context("Yandex Music не отдал статус аккаунта (проверь OAuth-токен)")?;
    let uid = status
        .account
        .uid
        .context("Yandex Music не вернул UID авторизованного аккаунта")?;
    load_liked_tracks_by_uid(client, uid).await
}

async fn load_liked_tracks_by_uid(client: &YandexMusicClient, uid: u64) -> Result<Vec<TrackRef>> {
    if let Ok(library) = client
        .get_liked_tracks(&GetLikedTracksOptions::new(uid))
        .await
    {
        let ids: Vec<String> = library.tracks.into_iter().map(|t| t.id).collect();
        if !ids.is_empty() {
            let mut tracks = Vec::with_capacity(ids.len());
            for chunk in ids.chunks(100) {
                let fetched = client
                    .get_tracks(&GetTracksOptions::new(chunk.iter().cloned()))
                    .await
                    .context("Yandex Music не отдал метаданные лайкнутых треков")?;
                tracks.extend(fetched.into_iter().filter_map(normalizovat_track));
            }
            if !tracks.is_empty() {
                return Ok(tracks);
            }
        }
    }

    // Fallback: стандартный плейлист «Мне нравится» (kind = 3)
    let mut tracks = Vec::new();
    for page in 0..50u32 {
        let mut pl = client
            .get_playlist(
                &GetPlaylistOptions::new(uid, 3)
                    .page(page)
                    .page_size(200)
                    .rich_tracks(true),
            )
            .await
            .context("Yandex Music не отдал список лайков")?;
        let expected = pl
            .pager
            .as_ref()
            .map(|p| p.total as usize)
            .unwrap_or(pl.track_count as usize)
            .max(pl.track_count as usize);
        let loaded = zagruzit_treki_pleilista(client, pl.tracks.take()).await?;
        if loaded.is_empty() {
            break;
        }
        tracks.extend(loaded);
        if tracks.len() >= expected {
            break;
        }
    }
    Ok(tracks)
}

async fn liked_tracks_for_profile(client: &YandexMusicClient, raw: &str) -> Result<Vec<TrackRef>> {
    let owner = extract_owner_from_profile_input(raw)
        .context("не удалось распознать логин или ссылку профиля Yandex Music (ожидается music.yandex.ru/users/... или логин)")?;

    if let Ok(uid) = owner.parse::<u64>() {
        if uid > 0 {
            return load_liked_tracks_by_uid(client, uid).await;
        }
    }

    if let Ok(uid) = resolve_user_id(client, &owner).await {
        return load_liked_tracks_by_uid(client, uid).await;
    }

    // Последний резерв: публичный плейлист лайков kind = 3 напрямую по логину
    let mut tracks = Vec::new();
    for page in 0..50u32 {
        let mut pl = load_named_playlist_page(client, &owner, 3, page, 200).await?;
        if pl.owner.uid > 0 {
            if let Ok(by_uid) = load_liked_tracks_by_uid(client, pl.owner.uid).await {
                if !by_uid.is_empty() {
                    return Ok(by_uid);
                }
            }
        }
        let expected = pl
            .pager
            .as_ref()
            .map(|p| p.total as usize)
            .unwrap_or(pl.track_count as usize)
            .max(pl.track_count as usize);
        let loaded = zagruzit_treki_pleilista(client, pl.tracks.take()).await?;
        if loaded.is_empty() {
            break;
        }
        tracks.extend(loaded);
        if tracks.len() >= expected {
            break;
        }
    }
    Ok(tracks)
}

pub(crate) fn extract_owner_from_profile_input(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(url) = Url::parse(trimmed) {
        let host = url.host_str().unwrap_or_default();
        if ProviderKind::is_yandex_music_host(host) {
            let parts: Vec<&str> = url
                .path_segments()?
                .filter(|s| !s.is_empty())
                .collect();
            if let Some(idx) = parts.iter().position(|p| *p == "users") {
                return parts
                    .get(idx + 1)
                    .copied()
                    .filter(|s| super::playlist_url::is_safe_yandex_path_segment(s))
                    .map(str::to_string);
            }
        }
        return None;
    }
    let clean = trimmed.trim_start_matches('@').trim_matches('/');
    if !super::playlist_url::is_safe_yandex_path_segment(clean) || clean.contains(' ') {
        return None;
    }
    Some(clean.to_string())
}

pub(super) async fn resolve_user_id(client: &YandexMusicClient, login: &str) -> Result<u64> {
    let clean_login = login.trim();
    if !super::playlist_url::is_safe_yandex_path_segment(clean_login) {
        bail!("некорректный логин профиля Yandex Music");
    }
    if let Ok(uid) = clean_login.parse::<u64>() {
        if uid > 0 {
            return Ok(uid);
        }
    }

    // 1. Прямой запрос /users/{login}
    if let Ok(mut url) = Url::parse(API_PATH) {
        if let Ok(mut segs) = url.path_segments_mut() {
            segs.extend(["users", clean_login]);
        }
        if let Ok(resp) = client.inner.get(url).send().await {
            if resp.status().is_success() {
                if let Ok(payload) = resp.json::<Value>().await {
                    if let Some(uid) = payload
                        .pointer("/result/uid")
                        .and_then(|v| v.as_u64().or_else(|| v.as_i64().filter(|x| *x > 0).map(|x| x as u64)))
                    {
                        if uid > 0 {
                            return Ok(uid);
                        }
                    }
                }
            }
        }
    }

    // 2. Пробуем достать owner.uid из стандартного плейлиста лайков (kind = 3)
    if let Ok(pl) = load_named_playlist_page(client, clean_login, 3, 0, 1).await {
        if pl.owner.uid > 0 {
            return Ok(pl.owner.uid);
        }
    }

    // 3. Поиск пользователя/плейлистов по логину
    let expected = clean_login.to_lowercase();
    let result = client
        .search(&SearchOptions::new(clean_login).item_type(SearchType::All))
        .await
        .context("Yandex Music не нашел владельца профиля")?;
    if let Some(users) = result.users
        && let Some(user) = users.results.into_iter().find(|user| {
            user.login.eq_ignore_ascii_case(&expected)
                || user
                    .display_name
                    .as_deref()
                    .is_some_and(|name| name.eq_ignore_ascii_case(&expected))
        })
    {
        return Ok(user.uid);
    }
    if let Some(playlists) = result.playlists
        && let Some(playlist) = playlists
            .results
            .into_iter()
            .find(|playlist| playlist.owner.login.eq_ignore_ascii_case(&expected))
    {
        return Ok(playlist.owner.uid);
    }
    bail!("не удалось определить владельца профиля Yandex Music")
}
