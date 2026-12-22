use std::{
    collections::BTreeMap,
    io::{Read, Write},
    net::TcpListener,
    sync::{Arc, atomic::AtomicBool},
    thread,
};

use url::Url;

use super::manifest::{HlsByteRange, HlsPlaylist, parse_playlist};
use super::source::HlsSource;

#[test]
fn media_playlist_resolves_assets_and_ranges() {
    let base = Url::parse("https://cf-hls-media.sndcdn.com/music/playlist.m3u8").unwrap();
    let body = concat!(
        "#EXTM3U\n",
        "#EXT-X-MAP:URI=\"init.mp4\",BYTERANGE=\"120@0\"\n",
        "#EXTINF:5.5,\n",
        "media.mp4\n",
        "#EXT-X-BYTERANGE:300@120\n",
        "#EXTINF:4,\n",
        "media.mp4\n",
        "#EXT-X-BYTERANGE:250\n",
        "#EXTINF:3.25,\n",
        "media.mp4\n",
    );
    let HlsPlaylist::Media(playlist) = parse_playlist(&base, body).unwrap() else {
        panic!("ожидался media playlist")
    };
    assert_eq!(playlist.segments.len(), 3);
    assert_eq!(playlist.segments[0].duration_ms, 5_500);
    assert_eq!(
        playlist.segments[0].init.as_ref().unwrap().url.as_str(),
        "https://cf-hls-media.sndcdn.com/music/init.mp4"
    );
    assert_eq!(
        playlist.segments[2].asset.byte_range,
        Some(HlsByteRange {
            start: 420,
            length: 250
        })
    );
}

#[test]
fn master_playlist_keeps_variants() {
    let base = Url::parse("https://cf-hls-media.sndcdn.com/master.m3u8").unwrap();
    let body = concat!(
        "#EXTM3U\n",
        "#EXT-X-STREAM-INF:BANDWIDTH=96000,CODECS=\"mp4a.40.2\"\n",
        "low/playlist.m3u8\n",
        "#EXT-X-STREAM-INF:BANDWIDTH=160000,CODECS=\"mp4a.40.2\"\n",
        "high/playlist.m3u8\n",
    );
    let HlsPlaylist::Master(variants) = parse_playlist(&base, body).unwrap() else {
        panic!("ожидался master playlist")
    };
    assert_eq!(variants[1].bandwidth, 160_000);
    assert_eq!(
        variants[1].url.as_str(),
        "https://cf-hls-media.sndcdn.com/high/playlist.m3u8"
    );
}

#[test]
fn encrypted_playlist_is_rejected() {
    let base = Url::parse("https://cf-hls-media.sndcdn.com/playlist.m3u8").unwrap();
    let body = concat!(
        "#EXTM3U\n",
        "#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://license\"\n",
        "#EXTINF:6,\n",
        "data000.m4s\n",
    );
    let error = parse_playlist(&base, body).unwrap_err();
    assert!(error.to_string().contains("зашифрованный HLS"));
}

#[test]
fn source_reads_segments_without_collecting_the_track() {
    let manifest = concat!(
        "#EXTM3U\n",
        "#EXTINF:5,\n",
        "one.aac\n",
        "#EXTINF:5,\n",
        "two.aac\n",
    );
    let (url, server) = spawn_server(vec![
        ("/playlist.m3u8", manifest.as_bytes().to_vec()),
        ("/one.aac", vec![0xff, 0xf1, 1, 2]),
        ("/two.aac", vec![0xff, 0xf1, 3, 4]),
    ]);
    let cancel = Arc::new(AtomicBool::new(false));
    let mut source = HlsSource::open_with_options(&url, &BTreeMap::new(), 0, None, cancel).unwrap();
    let mut bytes = Vec::new();
    source.read_to_end(&mut bytes).unwrap();
    server.join().unwrap();
    assert_eq!(source.extension(), "aac");
    assert_eq!(bytes, vec![0xff, 0xf1, 1, 2, 0xff, 0xf1, 3, 4]);
}

#[test]
fn source_starts_from_segment_near_seek_position() {
    let manifest = concat!(
        "#EXTM3U\n",
        "#EXTINF:5,\n",
        "one.aac\n",
        "#EXTINF:5,\n",
        "two.aac\n",
    );
    let (url, server) = spawn_server(vec![
        ("/playlist.m3u8", manifest.as_bytes().to_vec()),
        ("/two.aac", vec![0xff, 0xf1, 3, 4]),
    ]);
    let cancel = Arc::new(AtomicBool::new(false));
    let mut source = HlsSource::open_with_options(&url, &BTreeMap::new(), 7_000, None, cancel).unwrap();
    let mut bytes = Vec::new();
    source.read_to_end(&mut bytes).unwrap();
    server.join().unwrap();
    assert_eq!(source.start_ms(), 5_000);
    assert_eq!(bytes, vec![0xff, 0xf1, 3, 4]);
}

#[test]
fn b2_vk_music_hls_manifest_accepted_and_foreign_host_rejected() {
    let vk_base = Url::parse("https://cs9-1v4.vkuseraudio.net/p1/index.m3u8").unwrap();
    let vk_body = concat!(
        "#EXTM3U\n",
        "#EXTINF:4.0,\n",
        "seg-0.ts\n",
        "#EXTINF:4.0,\n",
        "https://cs9-2v4.vkuseraudio.net/p1/seg-1.ts\n",
    );
    let HlsPlaylist::Media(playlist) = parse_playlist(&vk_base, vk_body).unwrap() else {
        panic!("ожидался media playlist для VK Музыки")
    };
    assert_eq!(playlist.segments.len(), 2);

    let evil_body = concat!(
        "#EXTM3U\n",
        "#EXTINF:4.0,\n",
        "https://evil.attacker.example/seg.ts\n",
    );
    assert!(
        parse_playlist(&vk_base, evil_body).is_err(),
        "чужой домен в HLS-плейлисте должен отклоняться"
    );

    let ssrf_body = concat!(
        "#EXTM3U\n",
        "#EXTINF:4.0,\n",
        "https://10.0.0.1/internal.ts\n",
    );
    assert!(
        parse_playlist(&vk_base, ssrf_body).is_err(),
        "приватный IP в HLS-плейлисте должен отклоняться"
    );
}

#[test]
fn b2_hls_follows_safe_redirect_and_caches_playlist_for_seek() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let manifest = concat!(
        "#EXTM3U\n",
        "#EXTINF:5,\n",
        "one.aac\n",
        "#EXTINF:5,\n",
        "two.aac\n",
    );
    let server = thread::spawn(move || {
        // 1) /redirect.m3u8 -> 302 /playlist.m3u8
        // 2) /playlist.m3u8 -> 200 manifest
        // 3) /one.aac -> 200 (первое открытие с pos=0)
        // 4) /two.aac -> 200 (второе открытие с pos=7000 — БЕЗ повторного GET /redirect.m3u8!)
        let expected = vec![
            ("/redirect.m3u8", true, Vec::new()),
            ("/playlist.m3u8", false, manifest.as_bytes().to_vec()),
            ("/one.aac", false, vec![0xff, 0xf1, 1, 2]),
            ("/two.aac", false, vec![0xff, 0xf1, 3, 4]),
        ];
        for (expected_path, is_redirect, body) in expected {
            let (mut socket, _) = listener.accept().unwrap();
            let mut request = [0u8; 4096];
            let read = socket.read(&mut request).unwrap();
            let req = String::from_utf8_lossy(&request[..read]);
            assert!(
                req.starts_with(&format!("GET {expected_path} ")),
                "ожидался GET {expected_path}, получено: {req}"
            );
            if is_redirect {
                write!(
                    socket,
                    "HTTP/1.1 302 Found\r\nLocation: /playlist.m3u8\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                )
                .unwrap();
            } else {
                write!(
                    socket,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                )
                .unwrap();
                socket.write_all(&body).unwrap();
            }
        }
    });

    let url = Url::parse(&format!("http://{address}/redirect.m3u8")).unwrap();
    let cancel1 = Arc::new(AtomicBool::new(false));
    let source1 = HlsSource::open_with_options(&url, &BTreeMap::new(), 0, None, cancel1).unwrap();
    assert_eq!(source1.start_ms(), 0);
    drop(source1);

    // Повторное открытие при перемотке должно взять плейлист из LRU-кэша и сразу запросить /two.aac.
    let cancel2 = Arc::new(AtomicBool::new(false));
    let mut source2 =
        HlsSource::open_with_options(&url, &BTreeMap::new(), 7_000, None, cancel2).unwrap();
    let mut bytes = Vec::new();
    source2.read_to_end(&mut bytes).unwrap();
    server.join().unwrap();
    assert_eq!(source2.start_ms(), 5_000);
    assert_eq!(bytes, vec![0xff, 0xf1, 3, 4]);
}

fn spawn_server(responses: Vec<(&str, Vec<u8>)>) -> (Url, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let responses = responses
        .into_iter()
        .map(|(path, body)| (path.to_string(), body))
        .collect::<Vec<_>>();
    let server = thread::spawn(move || {
        for (expected_path, body) in responses {
            let (mut socket, _) = listener.accept().unwrap();
            let mut request = [0u8; 4096];
            let read = socket.read(&mut request).unwrap();
            let request = String::from_utf8_lossy(&request[..read]);
            assert!(request.starts_with(&format!("GET {expected_path} ")));
            write!(
                socket,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .unwrap();
            socket.write_all(&body).unwrap();
        }
    });
    (
        Url::parse(&format!("http://{address}/playlist.m3u8")).unwrap(),
        server,
    )
}

#[test]
fn c3_hls_manifest_allows_vk_mycdn_me_host() {
    let manifest = "#EXTM3U\n#EXTINF:5.0,\nhttps://cs1-23v4.vkuseraudio.net/seg1.ts\n#EXTINF:5.0,\nhttps://audio.mycdn.me/seg2.ts\n#EXT-X-ENDLIST\n";
    let base = Url::parse("https://audio.mycdn.me/playlist.m3u8").unwrap();
    let HlsPlaylist::Media(playlist) =
        parse_playlist(&base, manifest).expect("mycdn.me HLS segments must be allowed")
    else {
        panic!("expected media playlist");
    };
    assert_eq!(playlist.segments.len(), 2);
    assert_eq!(
        playlist.segments[1].asset.url.host_str(),
        Some("audio.mycdn.me")
    );
}

#[test]
fn d2_hls_source_aborts_immediately_when_cancelled() {
    let cancel = Arc::new(AtomicBool::new(true));
    let url = Url::parse("http://127.0.0.1:9/playlist.m3u8").unwrap();
    let err = HlsSource::open_with_options(&url, &BTreeMap::new(), 0, None, cancel)
        .err()
        .expect("cancelled HlsSource::open_with_options must fail immediately");
    assert!(
        err.to_string().contains("отменена"),
        "expected cancellation error, got: {err:#}"
    );
}
