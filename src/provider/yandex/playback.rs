use std::collections::BTreeMap;

use anyhow::{Context, Result, ensure};
use url::Url;
use yandex_music::{
    YandexMusicClient,
    api::track::{
        get_download_info::GetDownloadInfoOptions,
        get_file_info::{Codec, GetFileInfoOptions},
    },
    model::info::file_info::{Quality, TrackFileInfo},
};

use crate::model::{PlaybackCapability, PlaybackSource, ProviderKind, TrackRef};

pub(super) async fn poluchit_istochnik(
    client: &YandexMusicClient,
    track: &TrackRef,
) -> Result<PlaybackSource> {
    ensure!(
        track.provider == ProviderKind::YandexMusic,
        "трек принадлежит другому провайдеру"
    );
    ensure!(
        track.capability.can_play(),
        "трек недоступен этому аккаунту"
    );

    // Если трек уже скачан в кэш — играем из локального файла
    if let Some(source) = crate::provider::cache::cached_source(track) {
        return Ok(source);
    }

    // 1. Пробуем Lossless / 320 kbps без шифрования (FLAC → MP3 → AAC)
    let file_info = match client
        .get_file_info(
            &GetFileInfoOptions::new(&track.id)
                .quality(Quality::Lossless)
                .codecs([Codec::Flac, Codec::Mp3, Codec::Aac, Codec::AacMp4])
                .is_encrypted(false),
        )
        .await
    {
        Ok(info) if vybrat_url_potoka(&info).is_some() => Some(info),
        _ => {
            // 2. Фолбэк на Normal (192 kbps AAC/MP3)
            client
                .get_file_info(
                    &GetFileInfoOptions::new(&track.id)
                        .quality(Quality::Normal)
                        .codecs([Codec::Mp3, Codec::Aac, Codec::AacMp4])
                        .is_encrypted(false),
                )
                .await
                .ok()
        }
    };

    if let Some(info) = file_info
        && let Some(url) = vybrat_url_potoka(&info)
    {
        return Ok(PlaybackSource {
            url,
            headers: BTreeMap::new(),
            mime_type: codec_mime_type(&info.codec).map(str::to_string),
            supports_range: true,
            expires_at_ms: None,
            capability: PlaybackCapability::Full,
            duration_ms: track.duration_ms,
            content_length: None,
        });
    }

    // 3. Последний фолбэк: /tracks/{id}/download-info (классический MP3 320/192)
    let variants = client
        .get_download_info(&GetDownloadInfoOptions::new(&track.id))
        .await
        .context("Yandex Music не выдал источник аудио")?;
    let best = variants
        .into_iter()
        .filter(|v| !v.preview)
        .max_by_key(|v| v.bitrate_in_kbps)
        .context("Yandex Music не вернул полный вариант загрузки")?;
    let codec = best.codec.clone();
    let (validated_info_url, pinned_addrs) =
        crate::config::validate_public_url_resolved(&best.download_info_url, true, false)
            .await
            .context("небезопасный download_info_url Yandex Music")?;
    let mut http_builder = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(std::time::Duration::from_secs(10))
        .timeout(std::time::Duration::from_secs(20))
        .dns_resolver(std::sync::Arc::new(
            crate::config::PublicOnlyDnsResolver::strict(),
        ));
    if let Some(host) = validated_info_url.host_str() {
        http_builder = http_builder.resolve_to_addrs(host, &pinned_addrs);
    }
    let http = http_builder
        .build()
        .context("не удалось создать HTTP-клиент загрузки Yandex Music")?;
    let direct = best
        .get_direct_link(&http)
        .await
        .context("не удалось получить прямую ссылку Yandex Music")?;
    let url = crate::config::validate_public_url(&direct, true, false)
        .await
        .context("некорректный или небезопасный URL аудио Yandex Music")?;
    ensure!(
        url.scheme() == "https",
        "Yandex Music вернул небезопасный URL аудио (требуется HTTPS)"
    );

    Ok(PlaybackSource {
        url,
        headers: BTreeMap::new(),
        mime_type: codec_mime_type(&codec).map(str::to_string),
        supports_range: true,
        expires_at_ms: None,
        capability: PlaybackCapability::Full,
        duration_ms: track.duration_ms,
        content_length: None,
    })
}

fn vybrat_url_potoka(info: &TrackFileInfo) -> Option<Url> {
    info.urls
        .iter()
        .map(String::as_str)
        .chain(std::iter::once(info.url.as_str()))
        .filter(|value| {
            let normalized = value.to_ascii_lowercase();
            !normalized.contains("preview") && !normalized.contains("snippet")
        })
        .find_map(|value| {
            let url = Url::parse(value).ok()?;
            (url.scheme() == "https" && url.host_str().is_some()).then_some(url)
        })
}

fn codec_mime_type(codec: &str) -> Option<&'static str> {
    match codec.to_ascii_lowercase().as_str() {
        "mp3" => Some("audio/mpeg"),
        "aac" | "he-aac" => Some("audio/aac"),
        "aac-mp4" | "he-aac-mp4" => Some("audio/mp4"),
        "flac" => Some("audio/flac"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file_info(urls: Vec<String>, fallback: &str) -> TrackFileInfo {
        TrackFileInfo {
            bitrate: 320,
            codec: "mp3".to_string(),
            gain: false,
            quality: "nq".to_string(),
            real_id: "1".to_string(),
            size: 123,
            track_id: "1".to_string(),
            transport: "raw".to_string(),
            url: fallback.to_string(),
            urls,
        }
    }

    #[test]
    fn secure_full_stream_is_preferred() {
        let info = file_info(
            vec![
                "http://cdn.example/track.mp3".to_string(),
                "https://cdn.example/track.mp3".to_string(),
            ],
            "https://cdn.example/fallback.mp3",
        );
        assert_eq!(
            vybrat_url_potoka(&info).unwrap().as_str(),
            "https://cdn.example/track.mp3"
        );
    }

    #[test]
    fn preview_is_rejected_even_when_it_looks_convenient() {
        let info = file_info(
            vec!["https://cdn.example/preview.mp3".to_string()],
            "https://cdn.example/full.mp3",
        );
        assert_eq!(
            vybrat_url_potoka(&info).unwrap().as_str(),
            "https://cdn.example/full.mp3"
        );
    }
}
