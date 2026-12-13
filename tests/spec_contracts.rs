use serde_json::Value;
use vessel_core::model::{
    PlaybackCapability, PlaybackSource, ProviderKind, TrackOrigin, TrackRef,
    is_private_external_playlist_url_str, is_private_playlist_title,
};
use vessel_core::protocol::{MAX_CREDENTIALS_HEADER_LEN, UserCredentials};
use vessel_core::provider::download::{is_windows_reserved_device_name, track_file_name};
use vessel_core::updater::{compare_semver, parse_semver};

fn make_track(provider: ProviderKind, id: &str, title: &str, artists: Vec<String>) -> TrackRef {
    TrackRef {
        provider,
        id: id.to_string(),
        title: title.to_string(),
        artists,
        duration_ms: None,
        artwork_url: None,
        web_url: url::Url::parse("https://example.com/track").unwrap(),
        capability: PlaybackCapability::Full,
        genres: Vec::new(),
        explicit: false,
        drm: false,
        isrc: None,
        origin: TrackOrigin::Original,
        album_url: None,
        album_title: None,
    }
}

fn parse_provider(raw: &str) -> ProviderKind {
    match raw {
        "soundcloud" => ProviderKind::SoundCloud,
        "yandex_music" => ProviderKind::YandexMusic,
        "deezer" => ProviderKind::Deezer,
        "spotify" => ProviderKind::Spotify,
        "youtube_music" => ProviderKind::YouTubeMusic,
        "local" => ProviderKind::Local,
        other => panic!("unexpected provider in client-contracts.json: {other}"),
    }
}

#[test]
fn client_contract_golden_vectors_match_vessel_core() {
    let raw = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/spec/vectors/client-contracts.json"
    ))
    .expect("spec/vectors/client-contracts.json must exist");
    let doc: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(doc["schemaVersion"].as_u64(), Some(2));
    assert_eq!(
        doc["constants"]["maxCredentialsHeaderLen"].as_u64(),
        Some(MAX_CREDENTIALS_HEADER_LEN as u64)
    );
    assert_eq!(
        doc["constants"]["tokenPrefixes"]["access"].as_str(),
        Some(vessel_core::protocol::ACCESS_TOKEN_PREFIX)
    );
    assert_eq!(
        doc["constants"]["tokenPrefixes"]["refresh"].as_str(),
        Some(vessel_core::protocol::REFRESH_TOKEN_PREFIX)
    );
    assert_eq!(
        doc["constants"]["tokenPrefixes"]["device"].as_str(),
        Some(vessel_core::protocol::DEVICE_TOKEN_PREFIX)
    );
    assert_eq!(
        doc["constants"]["tokenPrefixes"]["legacy"].as_str(),
        Some(vessel_core::protocol::LEGACY_SESSION_PREFIX)
    );

    // 1. canonicalKey & providerKey
    for item in doc["vectors"]["canonicalKey"].as_array().unwrap() {
        let artists: Vec<String> = item["artists"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        let t = make_track(
            parse_provider(item["provider"].as_str().unwrap()),
            item["trackId"].as_str().unwrap(),
            item["title"].as_str().unwrap(),
            artists,
        );
        assert_eq!(
            t.provider_key(),
            item["expectedProviderKey"].as_str().unwrap(),
            "providerKey failed for {}",
            item["id"]
        );
        assert_eq!(
            t.canonical_key(),
            item["expectedCanonicalKey"].as_str().unwrap(),
            "canonicalKey failed for {}",
            item["id"]
        );
    }

    // 2. playlistPrivacyUrls
    for item in doc["vectors"]["playlistPrivacyUrls"].as_array().unwrap() {
        assert_eq!(
            is_private_external_playlist_url_str(item["url"].as_str().unwrap()),
            item["expectedPrivate"].as_bool().unwrap(),
            "playlistPrivacyUrls failed for {}",
            item["id"]
        );
    }

    // 3. playlistPrivacyTitles
    for item in doc["vectors"]["playlistPrivacyTitles"].as_array().unwrap() {
        assert_eq!(
            is_private_playlist_title(item["title"].as_str().unwrap()),
            item["expectedPrivate"].as_bool().unwrap(),
            "playlistPrivacyTitles failed for {}",
            item["id"]
        );
    }

    // 4. semver & semverCompare
    for item in doc["vectors"]["semver"].as_array().unwrap() {
        let parsed = parse_semver(item["input"].as_str().unwrap());
        if let Some(arr) = item["parsed"].as_array() {
            let expected = (
                arr[0].as_u64().unwrap(),
                arr[1].as_u64().unwrap(),
                arr[2].as_u64().unwrap(),
            );
            assert_eq!(parsed, Some(expected), "semver failed for {}", item["id"]);
        } else {
            assert_eq!(parsed, None, "semver failed for {}", item["id"]);
        }
    }
    for item in doc["vectors"]["semverCompare"].as_array().unwrap() {
        assert_eq!(
            compare_semver(item["a"].as_str().unwrap(), item["b"].as_str().unwrap()),
            item["expected"].as_i64().unwrap() as i32,
            "semverCompare failed for {}",
            item["id"]
        );
    }

    // 5. windowsReservedNames
    for item in doc["vectors"]["windowsReservedNames"].as_array().unwrap() {
        assert_eq!(
            is_windows_reserved_device_name(item["stem"].as_str().unwrap()),
            item["expectedReserved"].as_bool().unwrap(),
            "windowsReservedNames failed for {}",
            item["id"]
        );
    }

    // 6. trackFileNames
    for item in doc["vectors"]["trackFileNames"].as_array().unwrap() {
        let t = make_track(
            ProviderKind::Local,
            "id1",
            item["title"].as_str().unwrap(),
            vec![item["artistFirst"].as_str().unwrap().to_string()],
        );
        let ext = item["ext"].as_str().unwrap();
        let src = PlaybackSource {
            url: url::Url::parse(&format!("https://cdn.example/audio.{ext}")).unwrap(),
            headers: std::collections::BTreeMap::new(),
            mime_type: None,
            supports_range: true,
            expires_at_ms: None,
            capability: PlaybackCapability::Full,
            duration_ms: None,
            content_length: None,
        };
        assert_eq!(
            track_file_name(&t, &src),
            item["expected"].as_str().unwrap(),
            "trackFileNames failed for {}",
            item["id"]
        );
    }

    // 7. credentialsHeader
    for item in doc["vectors"]["credentialsHeader"].as_array().unwrap() {
        let owned;
        let raw_header = if let Some(s) = item["raw"].as_str() {
            s
        } else {
            owned = "A".repeat(item["rawLength"].as_u64().unwrap() as usize);
            &owned
        };
        let res = UserCredentials::decode(raw_header);
        assert_eq!(
            res.is_ok(),
            item["ok"].as_bool().unwrap(),
            "credentialsHeader ok mismatch for {}",
            item["id"]
        );
        if let Ok(creds) = res {
            assert_eq!(
                creds.is_empty(),
                item["emptyEffective"].as_bool().unwrap(),
                "credentialsHeader emptyEffective mismatch for {}",
                item["id"]
            );
        }
    }
}
