use serde_json::json;
use url::Url;

use super::*;

#[test]
fn parses_vk_profile_handles_and_urls() {
    assert_eq!(
        parse_vk_profile_input("durov").unwrap(),
        VkProfileTarget::ScreenName("durov".into())
    );
    assert_eq!(
        parse_vk_profile_input("@durov").unwrap(),
        VkProfileTarget::ScreenName("durov".into())
    );
    assert_eq!(
        parse_vk_profile_input("id123456").unwrap(),
        VkProfileTarget::OwnerId(123456)
    );
    assert_eq!(
        parse_vk_profile_input("https://vk.com/id98765").unwrap(),
        VkProfileTarget::OwnerId(98765)
    );
    assert_eq!(
        parse_vk_profile_input("https://vk.ru/audios-147845620").unwrap(),
        VkProfileTarget::OwnerId(-147845620)
    );
    assert_eq!(
        parse_vk_profile_input("https://m.vk.com/my_user.name?from=share").unwrap(),
        VkProfileTarget::ScreenName("my_user.name".into())
    );
    assert!(parse_vk_profile_input("https://spotify.com/user/123").is_err());
}

#[test]
fn parses_vk_playlist_and_album_urls() {
    let pl = Url::parse("https://vk.com/music/playlist/-147845620_3968_abc123def").unwrap();
    assert_eq!(
        parse_vk_playlist_url(&pl).unwrap(),
        VkImportTarget::Playlist {
            owner_id: -147845620,
            playlist_id: 3968,
            access_key: Some("abc123def".into()),
            is_album: false,
        }
    );

    let album = Url::parse("https://vk.ru/music/album/-20001234_555_key999").unwrap();
    assert_eq!(
        parse_vk_playlist_url(&album).unwrap(),
        VkImportTarget::Playlist {
            owner_id: -20001234,
            playlist_id: 555,
            access_key: Some("key999".into()),
            is_album: true,
        }
    );

    let z_url = Url::parse("https://vk.com/audio?z=audio_playlist12345_67/secretKey1").unwrap();
    assert_eq!(
        parse_vk_playlist_url(&z_url).unwrap(),
        VkImportTarget::Playlist {
            owner_id: 12345,
            playlist_id: 67,
            access_key: Some("secretKey1".into()),
            is_album: false,
        }
    );

    let audios = Url::parse("https://vk.com/audios12345").unwrap();
    assert_eq!(
        parse_vk_playlist_url(&audios).unwrap(),
        VkImportTarget::OwnerAudios(12345)
    );
}

#[test]
fn maps_vk_audio_item_and_validates_artwork_cdn() {
    let raw = json!({
        "owner_id": 474499267,
        "id": 456520687,
        "access_key": "k12345678",
        "artist": "Playboi Carti",
        "title": "Sky",
        "duration": 193,
        "is_explicit": true,
        "url": "https://psv4.vkuseraudio.net/s/v1/ac/test.mp3",
        "album": {
            "owner_id": -2000111,
            "id": 777,
            "access_key": "albkey99",
            "title": "Whole Lotta Red",
            "thumb": {
                "photo_600": "https://sun9-42.userapi.com/impg/cover600.jpg"
            }
        }
    });
    let tr = map_vk_audio_item(&raw).expect("track must map");
    assert_eq!(tr.provider, ProviderKind::VkMusic);
    assert_eq!(tr.id, "474499267_456520687_k12345678");
    assert_eq!(base_audio_pair(&tr.id).as_deref(), Some("474499267_456520687"));
    assert_eq!(tr.duration_ms, Some(193_000));
    assert!(tr.explicit);
    assert_eq!(tr.album_title.as_deref(), Some("Whole Lotta Red"));
    assert_eq!(
        tr.artwork_url.as_ref().map(Url::as_str),
        Some("https://sun9-42.userapi.com/impg/cover600.jpg")
    );
}

#[test]
fn extracts_vk_artist_avatar_and_wide_header_and_blocks_unknown_cdn() {
    let raw = json!({
        "name": "Kai Angel",
        "photos": [
            {
                "type": "crop",
                "photo": [
                    { "url": "https://sun9-15.userapi.com/impg/small.jpg", "width": 135, "height": 135 },
                    { "url": "https://sun9-15.userapi.com/impg/large.jpg", "width": 600, "height": 600 }
                ]
            },
            {
                "type": "wide",
                "photo": [
                    { "url": "https://sun9-15.userapi.com/impg/banner.jpg", "width": 1440, "height": 600 }
                ]
            }
        ]
    });
    let (avatar, header) = extract_vk_artist_images(&raw);
    assert_eq!(
        avatar.as_ref().map(Url::as_str),
        Some("https://sun9-15.userapi.com/impg/large.jpg")
    );
    assert_eq!(
        header.as_ref().map(Url::as_str),
        Some("https://sun9-15.userapi.com/impg/banner.jpg")
    );

    let evil = json!({
        "photo": [
            { "url": "https://evil.tracker.example/pixel.jpg", "width": 600, "height": 600 }
        ]
    });
    assert_eq!(extract_vk_artist_images(&evil), (None, None));
}
