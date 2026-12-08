use url::Url;

use crate::model::ProviderKind;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum YandexPlaylistRef {
    Numeric { user_id: u64, kind: u32 },
    Named { login: String, kind: u32 },
    Uuid(String),
}

pub(super) fn is_safe_yandex_path_segment(seg: &str) -> bool {
    let trimmed = seg.trim();
    !trimmed.is_empty()
        && trimmed == seg
        && trimmed.len() <= 128
        && trimmed != "."
        && trimmed != ".."
        && !trimmed.contains(['/', '\\', '?', '#', '%', '\0'])
        && !trimmed.chars().any(|c| c.is_control())
}

pub fn parse_playlist_url(url: &Url) -> Option<YandexPlaylistRef> {
    let host = url.host_str()?.to_ascii_lowercase();
    if !ProviderKind::is_yandex_music_host(&host) {
        return None;
    }
    let parts = url
        .path_segments()?
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>();
    match parts.as_slice() {
        ["users", owner, "playlists", kind, ..] => parse_owner_playlist(owner, kind),
        ["users", owner, "likes", ..] => parse_owner_playlist(owner, "3"),
        ["playlists", uuid, ..] if is_safe_yandex_path_segment(uuid) => {
            Some(YandexPlaylistRef::Uuid(uuid.to_string()))
        }
        ["iframe"] => {
            let frag = url.fragment()?.trim();
            let rest = frag.strip_prefix("playlist/")?;
            let mut segs = rest.split('/').filter(|s| !s.is_empty());
            let owner = segs.next()?;
            let kind = segs.next()?;
            parse_owner_playlist(owner, kind)
        }
        _ => None,
    }
}

fn parse_owner_playlist(owner: &str, kind: &str) -> Option<YandexPlaylistRef> {
    if !is_safe_yandex_path_segment(owner) {
        return None;
    }
    let kind = kind.parse().ok()?;
    if let Ok(user_id) = owner.parse() {
        Some(YandexPlaylistRef::Numeric { user_id, kind })
    } else {
        Some(YandexPlaylistRef::Named {
            login: owner.to_string(),
            kind,
        })
    }
}
