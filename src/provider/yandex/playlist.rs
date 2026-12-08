use anyhow::{Context, Result};
use serde_json::Value;
use url::Url;
use yandex_music::{
    API_PATH, YandexMusicClient, api::playlist::get_playlist::GetPlaylistOptions,
    model::playlist::Playlist,
};

use crate::provider::ImportedPlaylist;

use super::{
    YandexPlaylistRef, parse_playlist_url, playlist_tracks::zagruzit_treki_pleilista,
    user::resolve_user_id, uuid_playlist::load_uuid_playlist,
};

const PAGE_SIZE: u32 = 200;
const MAX_PAGES: u32 = 100;

pub(super) async fn import_playlist(
    client: &YandexMusicClient,
    source_url: &Url,
) -> Result<ImportedPlaylist> {
    let playlist_ref = parse_playlist_url(source_url)
        .context("не удалось разобрать ссылку на плейлист Yandex Music")?;
    // Пагинация в API Яндекс Музыки 0-индексная: первая страница — page = 0.
    let (resolved, mut first) = match load_first_page(client, playlist_ref).await {
        Ok(res) => res,
        Err(err) => return Err(err),
    };
    let title = first.title.clone();
    let description = first
        .description_formatted
        .clone()
        .or_else(|| first.description.clone())
        .unwrap_or_default();
    let expected = first
        .pager
        .as_ref()
        .map(|p| p.total as usize)
        .unwrap_or(first.track_count as usize)
        .max(first.track_count as usize);
    let cover_url = first
        .cover
        .uri
        .as_deref()
        .or_else(|| first.cover.items_uri.first().map(String::as_str))
        .or(Some(first.og_image.as_str()))
        .and_then(super::mapping::cover_url);
    let mut tracks = zagruzit_treki_pleilista(client, first.tracks.take()).await?;

    let mut page = 1;
    while tracks.len() < expected && page < MAX_PAGES {
        let mut next = load_page(client, &resolved, page).await?;
        let loaded = zagruzit_treki_pleilista(client, next.tracks.take()).await?;
        if loaded.is_empty() {
            break;
        }
        tracks.extend(loaded);
        page += 1;
    }

    // Сто страниц это уже не плейлист, а личное дело на весь архив, дальше без фанатизма))))
    Ok(ImportedPlaylist {
        title,
        description,
        source_url: source_url.clone(),
        cover_url,
        tracks,
    })
}

async fn load_first_page(
    client: &YandexMusicClient,
    playlist_ref: YandexPlaylistRef,
) -> Result<(YandexPlaylistRef, Playlist)> {
    match playlist_ref {
        YandexPlaylistRef::Named { login, kind } => {
            if let Ok(pl) = load_named_playlist_page(client, &login, kind, 0, PAGE_SIZE).await {
                let next_ref = if pl.owner.uid > 0 {
                    YandexPlaylistRef::Numeric {
                        user_id: pl.owner.uid,
                        kind,
                    }
                } else {
                    YandexPlaylistRef::Named { login, kind }
                };
                return Ok((next_ref, pl));
            }
            let user_id = resolve_user_id(client, &login).await?;
            let resolved = YandexPlaylistRef::Numeric { user_id, kind };
            let pl = load_page(client, &resolved, 0).await?;
            Ok((resolved, pl))
        }
        other => {
            let pl = load_page(client, &other, 0).await?;
            Ok((other, pl))
        }
    }
}

pub(super) async fn load_named_playlist_page(
    client: &YandexMusicClient,
    login: &str,
    kind: u32,
    page: u32,
    page_size: u32,
) -> Result<Playlist> {
    if !super::playlist_url::is_safe_yandex_path_segment(login) {
        anyhow::bail!("некорректный логин владельца плейлиста Yandex Music");
    }
    let mut url = Url::parse(API_PATH).context("неверный адрес API Yandex Music")?;
    url.path_segments_mut()
        .map_err(|_| anyhow::anyhow!("адрес API Yandex Music нельзя изменить"))?
        .extend(["users", login, "playlists", &kind.to_string()]);
    url.query_pairs_mut()
        .append_pair("page", &page.to_string())
        .append_pair("pageSize", &page_size.to_string())
        .append_pair("richTracks", "true");
    let payload: Value = client
        .inner
        .get(url)
        .send()
        .await
        .context("Yandex Music не отдал плейлист по логину")?
        .error_for_status()
        .context("Yandex Music отклонил плейлист по логину")?
        .json()
        .await
        .context("Yandex Music вернул непонятный ответ для плейлиста")?;
    let result = payload.get("result").cloned().unwrap_or(payload);
    serde_json::from_value(result).context("не удалось разобрать плейлист Yandex Music")
}

async fn load_page(
    client: &YandexMusicClient,
    playlist_ref: &YandexPlaylistRef,
    page: u32,
) -> Result<Playlist> {
    match playlist_ref {
        YandexPlaylistRef::Numeric { user_id, kind } => client
            .get_playlist(
                &GetPlaylistOptions::new(*user_id, *kind)
                    .page(page)
                    .page_size(PAGE_SIZE)
                    .rich_tracks(true),
            )
            .await
            .context("Yandex Music не отдал страницу плейлиста"),
        YandexPlaylistRef::Named { login, kind } => {
            load_named_playlist_page(client, login, *kind, page, PAGE_SIZE).await
        }
        YandexPlaylistRef::Uuid(uuid) => load_uuid_playlist(client, uuid, page, PAGE_SIZE).await,
    }
}
