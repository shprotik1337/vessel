use anyhow::{Result, bail};
use serde_json::Value;
use url::Url;

use crate::{
    model::{PlaybackCapability, ProviderKind, TrackOrigin, TrackRef},
    protocol::sanitize_allowed_image_url,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VkProfileTarget {
    OwnerId(i64),
    ScreenName(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VkImportTarget {
    Playlist {
        owner_id: i64,
        playlist_id: i64,
        access_key: Option<String>,
        is_album: bool,
    },
    OwnerAudios(i64),
    ScreenName(String),
}

fn is_valid_screen_name(s: &str) -> bool {
    let len = s.len();
    (2..=64).contains(&len)
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.'))
}

fn is_valid_access_key(s: &str) -> bool {
    let len = s.len();
    (4..=64).contains(&len) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Разбирает пользовательский ввод для переноса лайков ВК:
/// `durov`, `@durov`, `id12345`, `https://vk.com/durov`, `https://vk.ru/audios12345`.
pub fn parse_vk_profile_input(raw: &str) -> Result<VkProfileTarget> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        bail!("Укажите юзернейм или ссылку на профиль ВКонтакте (например, durov или vk.com/durov)");
    }

    // Если передана ссылка (с протоколом или vk.com/... / vk.ru/...)
    let maybe_url = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        Url::parse(trimmed).ok()
    } else if trimmed.starts_with("vk.com/")
        || trimmed.starts_with("vk.ru/")
        || trimmed.starts_with("m.vk.com/")
        || trimmed.starts_with("m.vk.ru/")
    {
        Url::parse(&format!("https://{trimmed}")).ok()
    } else {
        None
    };

    if let Some(url) = maybe_url {
        let host = url.host_str().unwrap_or_default();
        if !ProviderKind::is_vk_host(host) {
            bail!("Ссылка должна вести на vk.com или vk.ru");
        }
        let segs: Vec<&str> = url
            .path_segments()
            .map(|s| s.filter(|p| !p.is_empty()).collect())
            .unwrap_or_default();
        if let Some(first) = segs.first().copied() {
            if let Some(rest) = first.strip_prefix("audios")
                && let Ok(owner_id) = rest.parse::<i64>()
            {
                return Ok(VkProfileTarget::OwnerId(owner_id));
            }
            if first == "music"
                && segs.get(1) == Some(&"my")
            {
                bail!("Укажите ваш юзернейм ВК (например, durov или id123456), а не общую ссылку /music/my");
            }
            return parse_vk_handle(first);
        }
        bail!("Не удалось определить профиль ВКонтакте из ссылки");
    }

    parse_vk_handle(trimmed)
}

fn parse_vk_handle(raw: &str) -> Result<VkProfileTarget> {
    let handle = raw
        .trim()
        .trim_start_matches('@')
        .trim_matches('/')
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .trim();

    if handle.is_empty() {
        bail!("Укажите корректный юзернейм ВКонтакте");
    }
    if let Ok(num) = handle.parse::<i64>()
        && num != 0
    {
        return Ok(VkProfileTarget::OwnerId(num));
    }
    let low = handle.to_ascii_lowercase();
    if let Some(rest) = low.strip_prefix("id")
        && !rest.is_empty()
        && rest.bytes().all(|b| b.is_ascii_digit())
        && let Ok(uid) = rest.parse::<i64>()
        && uid > 0
    {
        return Ok(VkProfileTarget::OwnerId(uid));
    }
    if let Some(rest) = low
        .strip_prefix("club")
        .or_else(|| low.strip_prefix("public"))
        && !rest.is_empty()
        && rest.bytes().all(|b| b.is_ascii_digit())
        && let Ok(gid) = rest.parse::<i64>()
        && gid > 0
    {
        return Ok(VkProfileTarget::OwnerId(-gid));
    }
    if let Some(rest) = low.strip_prefix("audios")
        && let Ok(owner_id) = rest.parse::<i64>()
        && owner_id != 0
    {
        return Ok(VkProfileTarget::OwnerId(owner_id));
    }
    if is_valid_screen_name(handle) {
        return Ok(VkProfileTarget::ScreenName(handle.to_string()));
    }
    bail!("Некорректный юзернейм ВКонтакте: используйте латиницу, цифры, _ или точку")
}

fn parse_playlist_triple(raw: &str) -> Option<(i64, i64, Option<String>)> {
    let cleaned = raw.trim().trim_matches('/');
    // Поддерживаем форматы: "{owner}_{id}", "{owner}_{id}_{key}", "{owner}_{id}/{key}"
    let (main_part, slash_key) = match cleaned.split_once('/') {
        Some((a, b)) => (a, Some(b)),
        None => (cleaned, None),
    };
    let parts: Vec<&str> = main_part.split('_').collect();
    if parts.len() < 2 {
        return None;
    }
    let owner_id = parts[0].parse::<i64>().ok()?;
    let playlist_id = parts[1].parse::<i64>().ok()?;
    let key = if parts.len() >= 3 && is_valid_access_key(parts[2]) {
        Some(parts[2].to_string())
    } else if let Some(sk) = slash_key
        && is_valid_access_key(sk)
    {
        Some(sk.to_string())
    } else {
        None
    };
    Some((owner_id, playlist_id, key))
}

/// Разбирает ссылку на плейлист, альбом или аудиозаписи ВКонтакте.
pub fn parse_vk_playlist_url(url: &Url) -> Result<VkImportTarget> {
    let host = url.host_str().unwrap_or_default();
    if !ProviderKind::is_vk_host(host) {
        bail!("Ожидалась ссылка на vk.com или vk.ru");
    }

    // 1. Query-параметр ?z=audio_playlist{owner}_{id}[/{key}] или ?act=audio_playlist...
    for (k, v) in url.query_pairs() {
        if (k == "z" || k == "act")
            && let Some(rest) = v.strip_prefix("audio_playlist")
            && let Some((owner_id, playlist_id, access_key)) = parse_playlist_triple(rest)
        {
            return Ok(VkImportTarget::Playlist {
                owner_id,
                playlist_id,
                access_key,
                is_album: false,
            });
        }
    }

    let segs: Vec<&str> = url
        .path_segments()
        .map(|s| s.filter(|p| !p.is_empty()).collect())
        .unwrap_or_default();

    // 2. /music/playlist/{owner}_{id}[_{key}] или /music/album/{owner}_{id}[_{key}]
    if segs.len() >= 3
        && segs[0].eq_ignore_ascii_case("music")
        && (segs[1].eq_ignore_ascii_case("playlist") || segs[1].eq_ignore_ascii_case("album"))
    {
        let is_album = segs[1].eq_ignore_ascii_case("album");
        let combined = if segs.len() >= 4 {
            format!("{}/{}", segs[2], segs[3])
        } else {
            segs[2].to_string()
        };
        if let Some((owner_id, playlist_id, access_key)) = parse_playlist_triple(&combined) {
            return Ok(VkImportTarget::Playlist {
                owner_id,
                playlist_id,
                access_key,
                is_album,
            });
        }
    }

    // 3. /audios{owner_id} (например /audios12345 или /audios-147845620)
    if let Some(first) = segs.first().copied() {
        if let Some(rest) = first.strip_prefix("audios")
            && let Ok(owner_id) = rest.parse::<i64>()
        {
            return Ok(VkImportTarget::OwnerAudios(owner_id));
        }
        if first.eq_ignore_ascii_case("audio") {
            bail!("Вставьте ссылку на конкретный плейлист ВК (vk.com/music/playlist/...) или ваш профиль");
        }
        if let Ok(profile) = parse_vk_handle(first) {
            return Ok(match profile {
                VkProfileTarget::OwnerId(id) => VkImportTarget::OwnerAudios(id),
                VkProfileTarget::ScreenName(sn) => VkImportTarget::ScreenName(sn),
            });
        }
    }

    bail!("Не удалось распознать ссылку на плейлист ВКонтакте")
}

/// Извлекает пару `{owner_id}_{audio_id}` (без `access_key`) для `audio.getRecommendations`.
pub fn base_audio_pair(track_id: &str) -> Option<String> {
    let parts: Vec<&str> = track_id.trim().split('_').collect();
    if parts.len() < 2 {
        return None;
    }
    let owner_id = parts[0].parse::<i64>().ok()?;
    let audio_id = parts[1].parse::<i64>().ok()?;
    Some(format!("{owner_id}_{audio_id}"))
}

pub fn extract_thumb_url(thumb: &Value) -> Option<Url> {
    for key in [
        "photo_600",
        "photo_1200",
        "photo_300",
        "photo_270",
        "photo_135",
        "photo_68",
    ] {
        if let Some(raw) = thumb.get(key).and_then(Value::as_str)
            && let Some(clean) = sanitize_allowed_image_url(raw)
            && let Ok(parsed) = Url::parse(&clean)
        {
            return Some(parsed);
        }
    }
    None
}

/// Выбирает самое крупное безопасное изображение из массива VK `[{ url, width, height }]`.
pub fn extract_best_photo_from_array(arr: &[Value]) -> Option<(Url, u64, u64)> {
    arr.iter()
        .filter_map(|entry| {
            let raw = entry.get("url").and_then(Value::as_str)?;
            let clean = sanitize_allowed_image_url(raw)?;
            let parsed = Url::parse(&clean).ok()?;
            let w = entry.get("width").and_then(Value::as_u64).unwrap_or(0);
            let h = entry.get("height").and_then(Value::as_u64).unwrap_or(0);
            Some((parsed, w, h))
        })
        .max_by_key(|(_, w, h)| (*w).saturating_mul(*h).max(*w))
}

/// Извлекает `(avatar_url, header_image_url)` из ответа VK `audio.getArtistById` или элемента `audio.searchArtists`.
pub fn extract_vk_artist_images(artist: &Value) -> (Option<Url>, Option<Url>) {
    let mut avatar: Option<(Url, u64)> = None;
    let mut header: Option<(Url, u64)> = None;

    if let Some(photos) = artist.get("photos").and_then(Value::as_array) {
        for group in photos {
            let kind = group
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_ascii_lowercase();
            let Some(sizes) = group.get("photo").and_then(Value::as_array) else {
                continue;
            };
            let Some((url, w, h)) = extract_best_photo_from_array(sizes) else {
                continue;
            };
            let is_wide = kind.contains("wide")
                || kind.contains("header")
                || (w > 0 && h > 0 && w * 10 > h * 13);
            if is_wide {
                if header.as_ref().is_none_or(|(_, prev_w)| w > *prev_w) {
                    header = Some((url, w));
                }
            } else if avatar.as_ref().is_none_or(|(_, prev_w)| w >= *prev_w) {
                avatar = Some((url, w));
            }
        }
    }

    if avatar.is_none()
        && let Some(sizes) = artist.get("photo").and_then(Value::as_array)
        && let Some((url, w, _)) = extract_best_photo_from_array(sizes)
    {
        avatar = Some((url, w));
    }

    (avatar.map(|(u, _)| u), header.map(|(u, _)| u))
}

/// Преобразует JSON-объект трека VK API в `TrackRef`.
pub fn map_vk_audio_item(item: &Value) -> Option<TrackRef> {
    let owner_id = item.get("owner_id")?.as_i64()?;
    let audio_id = item.get("id")?.as_i64()?;
    let title_base = item.get("title").and_then(Value::as_str)?.trim();
    if title_base.is_empty() {
        return None;
    }
    let subtitle = item
        .get("subtitle")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let title = match subtitle {
        Some(sub) => format!("{title_base} ({sub})"),
        None => title_base.to_string(),
    };

    let mut artists: Vec<String> = Vec::new();
    for field in ["main_artists", "featured_artists"] {
        if let Some(arr) = item.get(field).and_then(Value::as_array) {
            for a in arr {
                if let Some(name) = a.get("name").and_then(Value::as_str).map(str::trim)
                    && !name.is_empty()
                    && !artists.iter().any(|x| x.eq_ignore_ascii_case(name))
                {
                    artists.push(name.to_string());
                }
            }
        }
    }
    if artists.is_empty() {
        if let Some(artist_str) = item.get("artist").and_then(Value::as_str).map(str::trim)
            && !artist_str.is_empty()
        {
            artists.push(artist_str.to_string());
        } else {
            artists.push("Unknown Artist".to_string());
        }
    }

    let access_key = item
        .get("access_key")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| is_valid_access_key(s));
    let id = match access_key {
        Some(k) => format!("{owner_id}_{audio_id}_{k}"),
        None => format!("{owner_id}_{audio_id}"),
    };

    let duration_ms = item
        .get("duration")
        .and_then(Value::as_u64)
        .filter(|&d| d > 0)
        .map(|d| d.saturating_mul(1000));

    let album = item.get("album");
    let artwork_url = album
        .and_then(|a| a.get("thumb"))
        .and_then(extract_thumb_url);
    let album_title = album
        .and_then(|a| a.get("title"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let album_url = album.and_then(|a| {
        let a_owner = a.get("owner_id")?.as_i64()?;
        let a_id = a.get("id")?.as_i64()?;
        let a_key = a.get("access_key").and_then(Value::as_str).filter(|k| is_valid_access_key(k));
        let raw = match a_key {
            Some(k) => format!("https://vk.com/music/album/{a_owner}_{a_id}_{k}"),
            None => format!("https://vk.com/music/album/{a_owner}_{a_id}"),
        };
        Url::parse(&raw).ok()
    });

    let restricted = item
        .get("content_restricted")
        .and_then(Value::as_i64)
        .unwrap_or(0)
        != 0;
    let url_empty = item
        .get("url")
        .and_then(Value::as_str)
        .map(str::trim)
        .is_none_or(str::is_empty);

    let capability = if restricted && url_empty {
        PlaybackCapability::Unavailable {
            reason: "Трек ограничен правообладателем в VK".to_string(),
        }
    } else {
        PlaybackCapability::Full
    };

    let web_url = Url::parse(&format!("https://vk.com/audio{owner_id}_{audio_id}")).ok()?;
    let explicit = item
        .get("is_explicit")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    Some(TrackRef {
        provider: ProviderKind::VkMusic,
        id,
        title,
        artists,
        duration_ms,
        artwork_url,
        web_url,
        capability,
        genres: Vec::new(),
        explicit,
        drm: false,
        isrc: None,
        origin: TrackOrigin::Original,
        album_url,
        album_title,
    })
}
