//! Stream resolution по методу Kopuz (EUPL-1.2):
//! - **Premium (cookies):** WEB_REMIX + нативный sig/n decipher, без PO token.
//! - **Аноним:** ANDROID_VR + content PO token (botguard) — у нас POT-минтинг
//!   пока не реализован, поэтому этот путь только если формат отдаст plain URL.
//! - iOS/IPADOS сознательно НЕ используются: их URL rate-limited до ~1 MiB,
//!   отсюда и была проблема «треки по 1 минуте».

use anyhow::{Context, Result, bail};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::model::{PlaybackCapability, PlaybackSource};

use super::client::YoutubeClient;
use super::clients::{
    ANDROID_VR_1_43_32, ANDROID_VR_1_61_48, ANDROID_VR_1_65_10, TVHTML5, VISIONOS, WEB_REMIX,
    clients_http, is_googlevideo_host, with_googlevideo_range_param,
};
use super::decipher;
use super::innertube::{self, PlayerExtras};

/// Структура аудио-формата из streamingData.
pub struct AudioStream {
    pub url: String,
    pub mime: String,
    pub bitrate: u64,
}

/// Результат резолва стрима: готовый PlaybackSource.
pub struct ResolvedStream {
    pub source: PlaybackSource,
    /// true, если URL выдерживает глубокие range-запросы (seek не умрёт на 403).
    pub range_safe: bool,
    pub content_length: u64,
    pub duration_ms: Option<u64>,
}

/// Достаёт лучший аудио-стрим из player-ответа (adaptiveFormats).
/// Предпочитаем aac/m4a (symphonia умеет), затем opus/webm. Только audio-only.
pub fn best_audio(player: &Value) -> Result<AudioStream> {
    let status = player
        .pointer("/playabilityStatus/status")
        .and_then(Value::as_str)
        .unwrap_or("");
    if status != "OK" {
        let reason = player
            .pointer("/playabilityStatus/reason")
            .and_then(Value::as_str)
            .unwrap_or("неизвестно");
        bail!("YouTube не отдал стрим: {reason}");
    }
    let formats = player
        .pointer("/streamingData/adaptiveFormats")
        .and_then(Value::as_array)
        .context("нет адаптивных форматов")?;

    // сортируем: сначала audio-only с наилучшим качеством, игнорируя video
    let mut candidates: Vec<AudioStream> = formats
        .iter()
        .filter_map(|item| {
            let mime = item.get("mimeType").and_then(Value::as_str)?.to_string();
            if !mime.starts_with("audio/") {
                return None;
            }
            // нужны либо plain url, либо signatureCipher — оба decipherable
            if item.get("url").and_then(Value::as_str).is_none()
                && item
                    .get("signatureCipher")
                    .and_then(Value::as_str)
                    .is_none()
            {
                return None;
            }
            let bitrate = item.get("bitrate").and_then(Value::as_u64).unwrap_or(0);
            Some(AudioStream {
                url: String::new(),
                mime,
                bitrate,
            })
        })
        .collect();
    if candidates.is_empty() {
        bail!("YouTube не отдал аудио-форматы");
    }

    // Symphonia умеет aac (isomp4) и vorbis, но НЕ opus — поэтому opus берём
    // только если aac/m4a нет. Сначала сортируем по совместимости, потом по битрейту.
    candidates.sort_by(|a, b| {
        let compat = |c: &AudioStream| -> u8 {
            if c.mime.contains("audio/mp4") || c.mime.contains("audio/x-m4a") {
                2 // aac — лучший выбор для плеера
            } else if c.mime.contains("ogg") || c.mime.contains("vorbis") {
                1
            } else {
                0 // opus и прочее
            }
        };
        compat(b).cmp(&compat(a)).then(b.bitrate.cmp(&a.bitrate))
    });
    // url подставим при decipher — тут вернём по mime/bitrate как маркер,
    // реальный выбор происходит в resolve_stream.
    Ok(candidates.remove(0))
}

/// Превращает AudioStream в PlaybackSource для плеера (legacy-совместимость).
pub fn stream_source(stream: AudioStream, title_hint: Option<&str>) -> Result<PlaybackSource> {
    let url = url::Url::parse(&stream.url).context("YouTube отдал битую ссылку стрима")?;
    let mime_type = stream
        .mime
        .split(';')
        .next()
        .map(str::trim)
        .map(str::to_string);
    let _ = title_hint;
    let content_length = url_query_u64(&url, "clen");
    let expires_at_ms = url_query_u64(&url, "expire").and_then(|s| i64::try_from(s.saturating_mul(1000)).ok());
    Ok(PlaybackSource {
        url,
        headers: BTreeMap::new(),
        mime_type,
        supports_range: true,
        expires_at_ms,
        capability: PlaybackCapability::Full,
        duration_ms: None,
        content_length,
    })
}

pub(crate) fn url_query_u64(url: &url::Url, key: &str) -> Option<u64> {
    url.query_pairs()
        .find(|(k, _)| k == key)
        .and_then(|(_, v)| v.parse::<u64>().ok())
        .filter(|&n| n > 0)
}

// ---- Kopuz-путь -------------------------------------------------------------

/// Публичный хелпер для отладки: base.js + signatureTimestamp.
pub async fn decipher_player_js(
    http: &reqwest::Client,
    video_id: &str,
) -> anyhow::Result<(String, u64)> {
    decipher::player_js(http, video_id, None).await
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AnonProfile {
    VisionOs,
    TvHtml5,
    AndroidVr16510,
    AndroidVr16148,
    AndroidVr14332,
}

impl AnonProfile {
    const DEFAULT_ORDER: [Self; 5] = [
        Self::VisionOs,
        Self::TvHtml5,
        Self::AndroidVr16510,
        Self::AndroidVr16148,
        Self::AndroidVr14332,
    ];

    fn is_android_vr(self) -> bool {
        matches!(
            self,
            Self::AndroidVr16510 | Self::AndroidVr16148 | Self::AndroidVr14332
        )
    }

    fn label(self) -> &'static str {
        match self {
            Self::VisionOs => "VISIONOS",
            Self::TvHtml5 => "TVHTML5",
            Self::AndroidVr16510 => "ANDROID_VR_1_65_10+POT",
            Self::AndroidVr16148 => "ANDROID_VR_1_61_48+POT",
            Self::AndroidVr14332 => "ANDROID_VR_1_43_32+POT",
        }
    }
}

struct ProfileHealth {
    last_working: Option<AnonProfile>,
    web_remix_failures: u8,
    web_remix_cooldown_until: Option<Instant>,
}

const WEB_REMIX_FAILURES_BEFORE_COOLDOWN: u8 = 3;
const WEB_REMIX_COOLDOWN: Duration = Duration::from_secs(5 * 60);

static PROFILE_HEALTH: Mutex<ProfileHealth> = Mutex::new(ProfileHealth {
    last_working: None,
    web_remix_failures: 0,
    web_remix_cooldown_until: None,
});

fn ordered_anon_profiles() -> Vec<AnonProfile> {
    let preferred = PROFILE_HEALTH
        .lock()
        .ok()
        .and_then(|g| g.last_working);
    let mut out = Vec::with_capacity(AnonProfile::DEFAULT_ORDER.len());
    if let Some(p) = preferred {
        out.push(p);
    }
    for p in AnonProfile::DEFAULT_ORDER {
        if Some(p) != preferred {
            out.push(p);
        }
    }
    out
}

fn record_anon_success(profile: AnonProfile) {
    if let Ok(mut g) = PROFILE_HEALTH.lock() {
        g.last_working = Some(profile);
    }
}

fn is_web_remix_in_cooldown() -> bool {
    let Ok(mut g) = PROFILE_HEALTH.lock() else {
        return false;
    };
    if let Some(until) = g.web_remix_cooldown_until {
        if Instant::now() < until {
            return true;
        }
        g.web_remix_cooldown_until = None;
    }
    false
}

fn record_web_remix_success() {
    if let Ok(mut g) = PROFILE_HEALTH.lock() {
        g.web_remix_failures = 0;
        g.web_remix_cooldown_until = None;
    }
}

fn record_web_remix_failure() {
    if let Ok(mut g) = PROFILE_HEALTH.lock() {
        g.web_remix_failures = g.web_remix_failures.saturating_add(1);
        if g.web_remix_failures >= WEB_REMIX_FAILURES_BEFORE_COOLDOWN {
            g.web_remix_failures = 0;
            g.web_remix_cooldown_until = Some(Instant::now() + WEB_REMIX_COOLDOWN);
            crate::dlog!("[Playback] WEB_REMIX ушёл в 5-минутный cooldown после серии сбоев");
        }
    }
}

/// Полный резолв стрима YouTube с динамическим выбором живого профиля и обязательной пробой > 1 MiB.
///
/// 1. С пользовательскими cookies: `WEB_REMIX` + decipher + `&pot=` + обязательная проба.
/// 2. Без cookies (или после отказа `WEB_REMIX`): `last_working_profile`, затем
///    `VISIONOS` → `TVHTML5` (с `sts` + JS decipher) → `ANDROID_VR (1.65.10 / 1.61.48 / 1.43.32) + POT`.
/// 3. Фолбэк: анонимный `WEB_REMIX` (если не в cooldown) → `ANDROID_VR` без POT.
pub async fn resolve_stream(client: &YoutubeClient, video_id: &str) -> Result<ResolvedStream> {
    let http = clients_http();
    let cookie_raw = client.cookie_value();
    let cookie = if cookie_raw.is_empty() {
        None
    } else {
        Some(cookie_raw.as_str())
    };

    // 1. Premium / залогиненный аккаунт (есть cookies): WEB_REMIX отдаёт 256k AAC
    if cookie.is_some() && !is_web_remix_in_cooldown() {
        match try_web_remix(&http, client, cookie, video_id).await {
            Ok(stream) => {
                record_web_remix_success();
                crate::dlog!(
                    "[Playback] WEB_REMIX ok: clen={} range_safe={}",
                    stream.content_length,
                    stream.range_safe
                );
                return Ok(stream);
            }
            Err(error) => {
                record_web_remix_failure();
                crate::dlog!("[Playback] WEB_REMIX путь не удался: {error:#}");
            }
        }
    }

    // 2. Аноним / сервер: пробуем сначала последний рабочий профиль, затем по цепочке.
    let mut skip_android_vr = false;
    for profile in ordered_anon_profiles() {
        if skip_android_vr && profile.is_android_vr() {
            continue;
        }
        let attempt = match profile {
            AnonProfile::VisionOs => try_visionos(&http, client, cookie, video_id).await,
            AnonProfile::TvHtml5 => try_tvhtml5(&http, client, video_id).await,
            AnonProfile::AndroidVr16510 => {
                try_android_vr_pot(&http, client, cookie, video_id, ANDROID_VR_1_65_10).await
            }
            AnonProfile::AndroidVr16148 => {
                try_android_vr_pot(&http, client, cookie, video_id, ANDROID_VR_1_61_48).await
            }
            AnonProfile::AndroidVr14332 => {
                try_android_vr_pot(&http, client, cookie, video_id, ANDROID_VR_1_43_32).await
            }
        };
        match attempt {
            Ok(stream) => {
                record_anon_success(profile);
                crate::dlog!(
                    "[Playback] {} ok: clen={} range_safe={}",
                    profile.label(),
                    stream.content_length,
                    stream.range_safe
                );
                return Ok(stream);
            }
            Err(error) => {
                let msg = format!("{error:#}");
                if profile.is_android_vr() && msg.contains("LOGIN_REQUIRED") {
                    skip_android_vr = true;
                }
                crate::dlog!("[Playback] {} путь не удался: {msg}", profile.label());
            }
        }
    }

    // 3. Фолбэк: анонимный WEB_REMIX (если не пробовали в п.1 и не в cooldown)
    if cookie.is_none() && !is_web_remix_in_cooldown() {
        match try_web_remix(&http, client, cookie, video_id).await {
            Ok(stream) => {
                record_web_remix_success();
                crate::dlog!(
                    "[Playback] WEB_REMIX (fallback) ok: clen={} range_safe={}",
                    stream.content_length,
                    stream.range_safe
                );
                return Ok(stream);
            }
            Err(error) => {
                record_web_remix_failure();
                crate::dlog!("[Playback] WEB_REMIX fallback не удался: {error:#}");
            }
        }
    }

    // 4. Последний фолбэк: ANDROID_VR без POT
    match try_android_vr(&http, cookie, video_id).await {
        Ok(stream) => {
            crate::dlog!(
                "[Playback] ANDROID_VR (без POT): clen={} range_safe={}",
                stream.content_length,
                stream.range_safe
            );
            Ok(stream)
        }
        Err(error) => {
            crate::dlog!("[Playback] ANDROID_VR путь не удался: {error:#}");
            bail!("все пути стрима не сработали")
        }
    }
}

async fn try_web_remix(
    http: &reqwest::Client,
    client: &YoutubeClient,
    cookie: Option<&str>,
    video_id: &str,
) -> Result<ResolvedStream> {
    // base.js качаем с cookie (если есть) — watch-страницы реже CAPTCHA'тся
    let (base_js, sts) = decipher::player_js(http, video_id, cookie).await?;

    let visitor_data = client.get_visitor_data().await;
    let mut content_pot = None;

    if let Some(pot) = client.fetch_po_token(video_id).await {
        content_pot = Some(pot);
    } else {
        for attempt in 0..3 {
            match super::botguard::mint_pot(video_id).await {
                Ok(pot) => {
                    content_pot = Some(pot);
                    break;
                }
                Err(e) => {
                    crate::dlog!(
                        "[Playback] Content POT mint failed (попытка {}): {e:#}",
                        attempt + 1
                    );
                }
            }
        }
    }

    let _pot_ok = content_pot.is_some();

    let player = innertube::player(
        WEB_REMIX,
        video_id,
        cookie,
        PlayerExtras {
            signature_timestamp: Some(sts),
            content_pot: content_pot.as_deref(),
            visitor_data: if visitor_data.is_empty() {
                None
            } else {
                Some(&visitor_data)
            },
            ..Default::default()
        },
    )
    .await?;
    let status = player
        .pointer("/playabilityStatus/status")
        .and_then(Value::as_str)
        .unwrap_or("");
    if status != "OK" {
        let reason = player
            .pointer("/playabilityStatus/reason")
            .and_then(Value::as_str)
            .unwrap_or("неизвестно");
        bail!("playability {status}: {reason}");
    }
    let formats = player
        .pointer("/streamingData/adaptiveFormats")
        .and_then(Value::as_array)
        .context("нет adaptiveFormats")?
        .clone();

    // лучший audio: совместимость (aac > webm) → битрейт
    let mut candidates: Vec<&Value> = formats
        .iter()
        .filter(|f| {
            f.get("mimeType")
                .and_then(Value::as_str)
                .is_some_and(|m| m.starts_with("audio/"))
                && (f.get("signatureCipher").is_some() || f.get("url").is_some())
        })
        .collect();
    candidates.sort_by(|a, b| {
        let compat = |f: &Value| -> u8 {
            let m = f.get("mimeType").and_then(Value::as_str).unwrap_or("");
            if m.contains("audio/mp4") || m.contains("audio/x-m4a") {
                2
            } else if m.contains("ogg") || m.contains("vorbis") {
                1
            } else {
                0
            }
        };
        let bitrate = |f: &Value| f.get("bitrate").and_then(Value::as_u64).unwrap_or(0);
        compat(b).cmp(&compat(a)).then(bitrate(b).cmp(&bitrate(a)))
    });
    let best = candidates.first().context("нет аудио-форматов")?;

    let mime = best
        .get("mimeType")
        .and_then(Value::as_str)
        .unwrap_or("audio/mp4")
        .to_string();
    let content_length = best
        .get("contentLength")
        .and_then(Value::as_str)
        .and_then(|s| s.parse().ok())
        .or_else(|| best.get("contentLength").and_then(Value::as_u64))
        .unwrap_or(0);
    let duration_ms = player
        .pointer("/videoDetails/lengthSeconds")
        .and_then(Value::as_str)
        .and_then(|s| s.parse::<u64>().ok())
        .map(|s| s.saturating_mul(1000));

    let mut url = decipher::deciphered_url(http, &base_js, best)
        .await
        .context("decipher")?;
    if let Some(ref pot) = content_pot {
        let mut parsed = url::Url::parse(&url).context("некорректный URL потока YouTube")?;
        parsed.query_pairs_mut().append_pair("pot", pot);
        url = parsed.into();
    }

    let mut source = stream_source(
        AudioStream {
            url,
            mime: mime.clone(),
            bitrate: 0,
        },
        None,
    )?;
    let effective_clen = if content_length > 0 {
        content_length
    } else {
        source.content_length.unwrap_or(0)
    };
    if effective_clen > 0 {
        source.content_length = Some(effective_clen);
    }
    source
        .headers
        .insert("User-Agent".to_string(), WEB_REMIX.user_agent.to_string());
    match probe_stream_url_alive(http, &source.url, &source.headers, effective_clen).await {
        ProbeResult::Alive(final_url) => {
            source.url = final_url;
            Ok(ResolvedStream {
                source,
                range_safe: true,
                content_length: effective_clen,
                duration_ms,
            })
        }
        ProbeResult::OneMibCap => bail!("WEB_REMIX: узел вернул HTTP 403 (1 MiB cap)"),
        ProbeResult::Unreachable => bail!("WEB_REMIX: узел недоступен при пробе"),
    }
}

/// TVHTML5 (Cobalt) + web player `signatureTimestamp` + V8 decipher (`n`/`sig`) + обязательная проба.
async fn try_tvhtml5(
    http: &reqwest::Client,
    client: &YoutubeClient,
    video_id: &str,
) -> Result<ResolvedStream> {
    let (base_js, sts) = decipher::player_js(http, video_id, None).await?;
    let mut visitor_data = client.get_visitor_data().await;
    let mut player = innertube::player(
        TVHTML5,
        video_id,
        None,
        PlayerExtras {
            visitor_data: (!visitor_data.is_empty()).then_some(visitor_data.as_str()),
            signature_timestamp: Some(sts),
            ..Default::default()
        },
    )
    .await?;

    if player
        .pointer("/playabilityStatus/status")
        .and_then(Value::as_str)
        == Some("LOGIN_REQUIRED")
    {
        client.invalidate_local_visitor_data();
        visitor_data = client.get_visitor_data().await;
        player = innertube::player(
            TVHTML5,
            video_id,
            None,
            PlayerExtras {
                visitor_data: (!visitor_data.is_empty()).then_some(visitor_data.as_str()),
                signature_timestamp: Some(sts),
                ..Default::default()
            },
        )
        .await?;
    }

    let status = player
        .pointer("/playabilityStatus/status")
        .and_then(Value::as_str)
        .unwrap_or("");
    if status != "OK" {
        let reason = player
            .pointer("/playabilityStatus/reason")
            .and_then(Value::as_str)
            .unwrap_or("неизвестно");
        bail!("TVHTML5 playability {status}: {reason}");
    }

    let formats = player
        .pointer("/streamingData/adaptiveFormats")
        .and_then(Value::as_array)
        .context("TVHTML5: нет adaptiveFormats")?;
    let mut candidates: Vec<&Value> = formats
        .iter()
        .filter(|f| {
            f.get("mimeType")
                .and_then(Value::as_str)
                .is_some_and(|m| m.starts_with("audio/"))
                && (f.get("signatureCipher").is_some() || f.get("url").is_some())
        })
        .collect();
    candidates.sort_by(|a, b| {
        let compat = |f: &Value| -> u8 {
            let m = f.get("mimeType").and_then(Value::as_str).unwrap_or("");
            if m.contains("audio/mp4") || m.contains("audio/x-m4a") {
                2
            } else if m.contains("ogg") || m.contains("vorbis") {
                1
            } else {
                0
            }
        };
        let bitrate = |f: &Value| f.get("bitrate").and_then(Value::as_u64).unwrap_or(0);
        compat(b).cmp(&compat(a)).then(bitrate(b).cmp(&bitrate(a)))
    });
    let best = candidates.first().context("TVHTML5: нет аудио-форматов")?;
    let mime = best
        .get("mimeType")
        .and_then(Value::as_str)
        .unwrap_or("audio/mp4")
        .to_string();
    let content_length = best
        .get("contentLength")
        .and_then(Value::as_str)
        .and_then(|s| s.parse().ok())
        .or_else(|| best.get("contentLength").and_then(Value::as_u64))
        .unwrap_or(0);
    let duration_ms = player
        .pointer("/videoDetails/lengthSeconds")
        .and_then(Value::as_str)
        .and_then(|s| s.parse::<u64>().ok())
        .map(|s| s.saturating_mul(1000));

    let url = decipher::deciphered_url(http, &base_js, best)
        .await
        .context("TVHTML5 decipher")?;
    let mut source = stream_source(
        AudioStream {
            url,
            mime,
            bitrate: 0,
        },
        None,
    )?;
    let effective_clen = if content_length > 0 {
        content_length
    } else {
        source.content_length.unwrap_or(0)
    };
    if effective_clen > 0 {
        source.content_length = Some(effective_clen);
    }
    source
        .headers
        .insert("User-Agent".to_string(), TVHTML5.user_agent.to_string());

    match probe_stream_url_alive(http, &source.url, &source.headers, effective_clen).await {
        ProbeResult::Alive(final_url) => {
            source.url = final_url;
            Ok(ResolvedStream {
                source,
                range_safe: true,
                content_length: effective_clen,
                duration_ms,
            })
        }
        ProbeResult::OneMibCap => bail!("TVHTML5: узел вернул HTTP 403 (1 MiB cap)"),
        ProbeResult::Unreachable => bail!("TVHTML5: узел недоступен при пробе"),
    }
}

async fn try_android_vr(
    http: &reqwest::Client,
    cookie: Option<&str>,
    video_id: &str,
) -> Result<ResolvedStream> {
    let player = innertube::player(
        ANDROID_VR_1_65_10,
        video_id,
        cookie,
        PlayerExtras::default(),
    )
    .await?;
    let mut stream = stream_plain_client(player, ANDROID_VR_1_65_10.user_agent)?;
    if let ProbeResult::Alive(final_url) = probe_stream_url_alive(
        http,
        &stream.source.url,
        &stream.source.headers,
        stream.content_length,
    )
    .await
    {
        stream.source.url = final_url;
        stream.range_safe = true;
    }
    Ok(stream)
}

/// ANDROID_VR + content POT + visitor_data — снимает 1 MiB cap + обязательная проба.
async fn try_android_vr_pot(
    http: &reqwest::Client,
    client: &YoutubeClient,
    cookie: Option<&str>,
    video_id: &str,
    target_client: super::clients::YouTubeClient,
) -> Result<ResolvedStream> {
    let visitor_data = client.get_visitor_data().await;
    let pot_result = async {
        if let Some(pot) = client.fetch_po_token(video_id).await {
            return Ok(pot);
        }
        super::botguard::mint_pot(video_id).await
    };
    let pot = pot_result.await.context("POT mint")?;

    let player = innertube::player(
        target_client,
        video_id,
        cookie,
        PlayerExtras {
            content_pot: Some(&pot),
            visitor_data: if visitor_data.is_empty() {
                None
            } else {
                Some(&visitor_data)
            },
            signature_timestamp: None,
        },
    )
    .await?;
    let mut stream = stream_plain_client(player, target_client.user_agent)?;
    if !pot.is_empty() {
        stream.source.url.query_pairs_mut().append_pair("pot", &pot);
    }
    match probe_stream_url_alive(
        http,
        &stream.source.url,
        &stream.source.headers,
        stream.content_length,
    )
    .await
    {
        ProbeResult::Alive(final_url) => {
            stream.source.url = final_url;
            stream.range_safe = true;
            Ok(stream)
        }
        ProbeResult::OneMibCap => bail!("{}: узел вернул HTTP 403 (1 MiB cap)", target_client.client_version),
        ProbeResult::Unreachable => bail!("{}: узел недоступен при пробе", target_client.client_version),
    }
}

fn validate_probe_https_url(url: &url::Url) -> bool {
    let allow_test_http = cfg!(test)
        && url.scheme() == "http"
        && matches!(
            url.host_str(),
            Some("127.0.0.1" | "localhost" | "[::1]" | "::1")
        );
    if (url.scheme() != "https" && !allow_test_http)
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let lower = host.trim_end_matches('.').to_ascii_lowercase();
    if lower.is_empty()
        || (!allow_test_http && (lower == "localhost" || lower.ends_with(".localhost")))
        || lower.ends_with(".local")
        || lower.ends_with(".internal")
        || lower.ends_with(".arpa")
    {
        return false;
    }
    let clean = lower.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = clean.parse::<std::net::IpAddr>()
        && crate::config::is_forbidden_ip(ip, allow_test_http)
    {
        return false;
    }
    true
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ProbeResult {
    Alive(url::Url),
    OneMibCap,
    Unreachable,
}

const VISIONOS_DEEP_PROBE_OFFSET: u64 = 1_179_648;
const VISIONOS_DEEP_PROBE_THRESHOLD: u64 = 1_245_184;

/// Проверяет доступность URL потока через общий keep-alive HTTP-клиент (`PublicOnlyDnsResolver` + `Policy::none`)
/// и при успехе возвращает финальный URL (после безопасных HTTPS-редиректов, без служебного `range=`),
/// одновременно прогревая TCP+TLS пул.
///
/// Для `*.googlevideo.com` использует нативный query-параметр `?range={offset}-{offset}` (без HTTP `Range:`)
/// и проверяет, что ответ действительно ограничен (не вернул весь файл целиком при игнорировании range).
async fn probe_stream_url_alive(
    http: &reqwest::Client,
    url: &url::Url,
    headers: &BTreeMap<String, String>,
    content_length: u64,
) -> ProbeResult {
    let mut current = url.clone();
    let is_googlevideo = current.host_str().is_some_and(is_googlevideo_host);
    let deep_probe = content_length == 0 || content_length > VISIONOS_DEEP_PROBE_THRESHOLD;
    let probe_offset = if deep_probe {
        VISIONOS_DEEP_PROBE_OFFSET
    } else if is_googlevideo && content_length > 1 {
        content_length - 1
    } else {
        0
    };

    for _hop in 0..=3 {
        if !validate_probe_https_url(&current) {
            return ProbeResult::Unreachable;
        }
        let hop_is_gv = current.host_str().is_some_and(is_googlevideo_host);
        let req_url = if hop_is_gv {
            match with_googlevideo_range_param(&current, probe_offset, probe_offset) {
                Ok(u) => u,
                Err(_) => return ProbeResult::Unreachable,
            }
        } else {
            current.clone()
        };
        let mut builder = http
            .get(req_url)
            .timeout(std::time::Duration::from_millis(3500));
        if !hop_is_gv {
            builder = builder.header(
                reqwest::header::RANGE,
                format!("bytes={probe_offset}-{probe_offset}"),
            );
        }
        for (k, v) in headers {
            if !k.eq_ignore_ascii_case("cookie") && !k.eq_ignore_ascii_case("authorization") {
                builder = builder.header(k, v);
            }
        }
        match builder.send().await {
            Ok(resp) if resp.status() == reqwest::StatusCode::PARTIAL_CONTENT => {
                if resp.content_length().is_some_and(|n| n <= 4096) {
                    let _ = resp.bytes().await;
                }
                return ProbeResult::Alive(current);
            }
            Ok(resp) if resp.status().is_success() => {
                // На `googlevideo` `?range=N-N` отвечает `200 OK` ровно на 1 байт.
                // Если сервер проигнорировал range и начал отдавать весь файл (> 4096 байт)
                // на deep-пробе — не считаем такой URL range-безопасным!
                if resp.content_length().is_some_and(|n| n > 4096) && probe_offset > 0 {
                    return ProbeResult::Unreachable;
                }
                if resp.content_length().is_some_and(|n| n <= 4096) {
                    let _ = resp.bytes().await;
                }
                return ProbeResult::Alive(current);
            }
            Ok(resp) if resp.status() == reqwest::StatusCode::FORBIDDEN => {
                return ProbeResult::OneMibCap;
            }
            Ok(resp)
                if resp.status() == reqwest::StatusCode::RANGE_NOT_SATISFIABLE
                    && content_length == 0
                    && deep_probe
                    && probe_offset > 0 =>
            {
                let retry_url = if hop_is_gv {
                    match with_googlevideo_range_param(&current, 0, 0) {
                        Ok(u) => u,
                        Err(_) => return ProbeResult::Unreachable,
                    }
                } else {
                    current.clone()
                };
                let mut retry_builder = http
                    .get(retry_url)
                    .timeout(std::time::Duration::from_millis(3500));
                if !hop_is_gv {
                    retry_builder = retry_builder.header(reqwest::header::RANGE, "bytes=0-0");
                }
                for (k, v) in headers {
                    if !k.eq_ignore_ascii_case("cookie")
                        && !k.eq_ignore_ascii_case("authorization")
                    {
                        retry_builder = retry_builder.header(k, v);
                    }
                }
                match retry_builder.send().await {
                    Ok(r) if r.status() == reqwest::StatusCode::PARTIAL_CONTENT => {
                        if r.content_length().is_some_and(|n| n <= 4096) {
                            let _ = r.bytes().await;
                        }
                        return ProbeResult::Alive(current);
                    }
                    Ok(r) if r.status().is_success() => {
                        if r.content_length().is_some_and(|n| n <= 4096) {
                            let _ = r.bytes().await;
                        }
                        return ProbeResult::Alive(current);
                    }
                    Ok(r) if r.status() == reqwest::StatusCode::FORBIDDEN => {
                        return ProbeResult::OneMibCap;
                    }
                    _ => return ProbeResult::Unreachable,
                }
            }
            Ok(resp) if resp.status().is_redirection() => {
                let Some(loc) = resp
                    .headers()
                    .get(reqwest::header::LOCATION)
                    .and_then(|v| v.to_str().ok())
                else {
                    return ProbeResult::Unreachable;
                };
                let Ok(next) = current.join(loc.trim()) else {
                    return ProbeResult::Unreachable;
                };
                if !validate_probe_https_url(&next) {
                    return ProbeResult::Unreachable;
                }
                // Если редирект вернул URL со служебным `range=` от нашей пробы, убираем его,
                // чтобы не зашить 1-байтовый range в финальный URL воспроизведения.
                current = strip_query_param(&next, "range").unwrap_or(next);
            }
            _ => return ProbeResult::Unreachable,
        }
    }
    ProbeResult::Unreachable
}

fn strip_query_param(url: &url::Url, key: &str) -> Option<url::Url> {
    let raw = url.as_str();
    let (base_and_query, fragment) = match raw.split_once('#') {
        Some((before, frag)) => (before, Some(frag)),
        None => (raw, None),
    };
    let (base, query) = base_and_query.split_once('?')?;
    let kept: Vec<&str> = query
        .split('&')
        .filter(|part| {
            !part.is_empty()
                && !part
                    .split_once('=')
                    .is_some_and(|(k, _)| k.eq_ignore_ascii_case(key))
        })
        .collect();
    let mut out = String::from(base);
    if !kept.is_empty() {
        out.push('?');
        out.push_str(&kept.join("&"));
    }
    if let Some(frag) = fragment {
        out.push('#');
        out.push_str(frag);
    }
    url::Url::parse(&out).ok()
}

async fn try_visionos_attempt(
    http: &reqwest::Client,
    client: &YoutubeClient,
    cookie: Option<&str>,
    video_id: &str,
) -> Result<std::result::Result<ResolvedStream, ProbeResult>> {
    let visitor_data = client.get_visitor_data().await;
    let player = innertube::player(
        VISIONOS,
        video_id,
        cookie,
        PlayerExtras {
            visitor_data: if visitor_data.is_empty() {
                None
            } else {
                Some(&visitor_data)
            },
            ..Default::default()
        },
    )
    .await?;

    let mut stream = stream_plain_client(player, VISIONOS.user_agent)?;
    stream.range_safe = true;
    match probe_stream_url_alive(
        http,
        &stream.source.url,
        &stream.source.headers,
        stream.content_length,
    )
    .await
    {
        ProbeResult::Alive(final_url) => {
            stream.source.url = final_url;
            crate::dlog!("[Playback] VISIONOS stream probe OK");
            Ok(Ok(stream))
        }
        other => Ok(Err(other)),
    }
}

async fn try_visionos(
    http: &reqwest::Client,
    client: &YoutubeClient,
    cookie: Option<&str>,
    video_id: &str,
) -> Result<ResolvedStream> {
    match try_visionos_attempt(http, client, cookie, video_id).await? {
        Ok(stream) => Ok(stream),
        Err(ProbeResult::OneMibCap) => {
            crate::dlog!(
                "[Playback] VISIONOS probe получил HTTP 403 (1 MiB cap) — сбрасываем visitorData и повторяем раз"
            );
            client.invalidate_local_visitor_data();
            match try_visionos_attempt(http, client, cookie, video_id).await? {
                Ok(stream) => Ok(stream),
                Err(_) => bail!("VISIONOS: узел отклонил Range после обновления visitorData"),
            }
        }
        Err(ProbeResult::Unreachable | ProbeResult::Alive(_)) => {
            bail!("VISIONOS: узел недоступен")
        }
    }
}

#[cfg(test)]
fn stream_android_vr(player: Value) -> Result<ResolvedStream> {
    stream_plain_client(player, ANDROID_VR_1_61_48.user_agent)
}

fn stream_plain_client(player: Value, user_agent: &str) -> Result<ResolvedStream> {
    let status = player
        .pointer("/playabilityStatus/status")
        .and_then(Value::as_str)
        .unwrap_or("");
    if status != "OK" {
        let reason = player
            .pointer("/playabilityStatus/reason")
            .and_then(Value::as_str)
            .unwrap_or("неизвестно");
        bail!("playability {status}: {reason}");
    }
    let formats = player
        .pointer("/streamingData/adaptiveFormats")
        .and_then(Value::as_array)
        .context("нет adaptiveFormats")?;

    // Symphonia умеет aac (mp4/m4a) и vorbis, но НЕ opus (webm).
    // Предпочитаем aac/mp4 (2), затем vorbis/ogg (1), затем остальное (0).
    let compat = |f: &Value| -> u8 {
        let m = f.get("mimeType").and_then(Value::as_str).unwrap_or("");
        if m.contains("audio/mp4") || m.contains("audio/x-m4a") {
            2
        } else if m.contains("ogg") || m.contains("vorbis") {
            1
        } else {
            0
        }
    };

    let best = formats
        .iter()
        .filter(|f| {
            f.get("mimeType")
                .and_then(Value::as_str)
                .is_some_and(|m| m.starts_with("audio/"))
                && f.get("url").and_then(Value::as_str).is_some()
        })
        .max_by_key(|f| {
            let bitrate = f.get("bitrate").and_then(Value::as_u64).unwrap_or(0);
            (compat(f), bitrate)
        })
        .context("нет plain audio форматов")?;

    let mime = best
        .get("mimeType")
        .and_then(Value::as_str)
        .unwrap_or("audio/mp4")
        .to_string();
    let content_length = best
        .get("contentLength")
        .and_then(Value::as_str)
        .and_then(|s| s.parse().ok())
        .or_else(|| best.get("contentLength").and_then(Value::as_u64))
        .unwrap_or(0);
    let duration_ms = player
        .pointer("/videoDetails/lengthSeconds")
        .and_then(Value::as_str)
        .and_then(|s| s.parse::<u64>().ok())
        .map(|s| s.saturating_mul(1000));
    let url = best.get("url").and_then(Value::as_str).context("нет url")?;

    let mut source = stream_source(
        AudioStream {
            url: url.to_string(),
            mime,
            bitrate: 0,
        },
        None,
    )?;
    let effective_clen = if content_length > 0 {
        content_length
    } else {
        source.content_length.unwrap_or(0)
    };
    if effective_clen > 0 {
        source.content_length = Some(effective_clen);
    }
    source
        .headers
        .insert("User-Agent".to_string(), user_agent.to_string());
    Ok(ResolvedStream {
        source,
        range_safe: false,
        content_length: effective_clen,
        duration_ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_stream_android_vr_selects_aac_over_opus() {
        let player = json!({
            "playabilityStatus": {
                "status": "OK"
            },
            "streamingData": {
                "adaptiveFormats": [
                    {
                        "mimeType": "audio/webm; codecs=\"opus\"",
                        "bitrate": 160000,
                        "url": "https://example.com/opus"
                    },
                    {
                        "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                        "bitrate": 128000,
                        "url": "https://example.com/aac"
                    }
                ]
            },
            "videoDetails": {
                "lengthSeconds": "180"
            }
        });

        let resolved = stream_android_vr(player).expect("should resolve stream");
        assert_eq!(resolved.source.url.as_str(), "https://example.com/aac");
        assert_eq!(resolved.source.mime_type.as_deref(), Some("audio/mp4"));
    }

    #[tokio::test]
    #[ignore = "hits live YouTube CDN"]
    #[cfg(feature = "desktop-client")]
    async fn test_live_resolve_and_fetch() {
        let client = YoutubeClient::new().expect("client");
        let stream = resolve_stream(&client, "dQw4w9WgXcQ").await;
        println!(
            "Live resolve result: {:?}",
            stream
                .as_ref()
                .map(|s| (&s.source.url, s.range_safe, s.content_length))
        );
        let stream = stream.expect("resolve failed");

        tokio::task::spawn_blocking(move || {
            let mut source = crate::audio::HttpRangeSource::open(
                stream.source.url.as_str(),
                &stream.source.headers,
                stream.source.supports_range,
            )
            .expect("open HttpRangeSource");

            use std::io::Read;
            let mut buf = vec![0u8; 512 * 1024];

            let mut total_read = 0usize;
            let mut chunk_index = 0usize;
            loop {
                let n = source.read(&mut buf).expect("read");
                if n == 0 {
                    break;
                }
                total_read += n;
                println!(
                    "Read chunk {chunk_index}: {n} bytes (total: {total_read}/{})",
                    stream.content_length
                );
                chunk_index += 1;
            }
            println!("Finished reading entire stream: {total_read} bytes");
            assert_eq!(total_read as u64, stream.content_length);
        })
        .await
        .expect("task join");
    }

    #[tokio::test]
    #[ignore]
    #[cfg(feature = "desktop-client")]
    async fn test_live_twin_team() {
        use crate::provider::MusicProvider;
        let provider = super::super::YouTubeMusicProvider::new().unwrap();
        let page = provider
            .search("Playboi Carti - Twin Team (feat. Lil Uzi Vert)", None)
            .await
            .unwrap();
        println!("YTM search returned {} tracks:", page.tracks.len());
        for t in &page.tracks[..5.min(page.tracks.len())] {
            println!(
                "  Track: id={} title='{}' artists={:?}",
                t.id, t.title, t.artists
            );
        }
        let client = super::YoutubeClient::new().unwrap();
        let stream = super::resolve_stream(&client, "anmYryzI_9w")
            .await
            .expect("resolve_stream failed");
        println!(
            "resolve_stream result: URL={} safe={} clen={}",
            stream.source.url, stream.range_safe, stream.content_length
        );

        tokio::task::spawn_blocking(move || {
            let mut source = crate::audio::HttpRangeSource::open(
                stream.source.url.as_str(),
                &stream.source.headers,
                stream.source.supports_range,
            )
            .expect("open HttpRangeSource");

            use std::io::Read;
            let mut buf = vec![0u8; 512 * 1024];
            let mut total_read = 0usize;
            for chunk_index in 0..10 {
                match source.read(&mut buf) {
                    Ok(0) => {
                        println!("EOF reached at {total_read} bytes");
                        break;
                    }
                    Ok(n) => {
                        total_read += n;
                        println!(
                            "Read chunk {chunk_index}: {n} bytes (total: {total_read}/{})",
                            stream.content_length
                        );
                    }
                    Err(e) => {
                        panic!("Read chunk {chunk_index} FAILED: {e:#}");
                    }
                }
            }
            assert_eq!(total_read as u64, stream.content_length);
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    #[ignore = "hits remote server"]
    #[cfg(feature = "desktop-client")]
    async fn test_live_youtube_server_twin_team() {
        use crate::model::{PlaybackCapability, ProviderKind, TrackRef};
        use crate::provider::remote::ServerClient;

        let server_url = std::env::var("VESSEL_TEST_SERVER_URL")
            .unwrap_or_else(|_| "http://127.0.0.1:7700".to_string());
        let token = match std::env::var("VESSEL_TEST_SERVER_TOKEN") {
            Ok(t) if !t.is_empty() => t,
            _ => {
                // Пытаемся взять локальный токен сервера из secrets.json, если есть
                if let Ok(paths) = crate::config::AppPaths::discover() {
                    let secrets = crate::secrets::SecretStore::new(paths.secrets_file);
                    secrets
                        .get(crate::secrets::SecretKey::SessionToken)
                        .ok()
                        .flatten()
                        .or_else(|| {
                            // Проверяем сохраненные server tokens
                            if let Ok(content) =
                                std::fs::read_to_string(paths.data_dir.join("secrets.json"))
                            {
                                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&content)
                                {
                                    if let Some(obj) = val.get("values").and_then(|v| v.as_object())
                                    {
                                        for (k, v) in obj {
                                            if k.starts_with("vessel-server:") {
                                                return v.as_str().map(String::from);
                                            }
                                        }
                                    }
                                }
                            }
                            None
                        })
                        .unwrap_or_default()
                } else {
                    String::new()
                }
            }
        };

        if token.is_empty() {
            println!(
                "[Server Test] Токен сервера не задан (VESSEL_TEST_SERVER_TOKEN), пропускаем."
            );
            return;
        }
        let client = ServerClient::new(&server_url, &token).expect("ServerClient");

        let track = TrackRef {
            provider: ProviderKind::YouTubeMusic,
            id: "anmYryzI_9w".to_string(),
            title: "TWIN TRIM".to_string(),
            artists: vec!["Playboi Carti".to_string(), "Lil Uzi Vert".to_string()],
            duration_ms: Some(94_825),
            artwork_url: None,
            web_url: url::Url::parse("https://music.youtube.com/watch?v=anmYryzI_9w").unwrap(),
            capability: PlaybackCapability::Full,
            genres: vec![],
            explicit: false,
            drm: false,
            isrc: None,
            origin: crate::model::TrackOrigin::Original,
            album_url: None,
            album_title: None,
        };

        println!(
            "[Server Test] Resolving track anmYryzI_9w via server relay: {}",
            server_url
        );
        let source = match client.playback_source(&track, true).await {
            Ok(s) => s,
            Err(e) => {
                println!("[Server Test] playback_source error: {e:#}");
                panic!("Failed to resolve via server: {e:#}");
            }
        };

        println!("[Server Test] Resolved source URL: {}", source.url);
        assert!(
            source.url.as_str().contains("/api/v1/s/"),
            "Should be routed through server relay"
        );

        tokio::task::spawn_blocking(move || {
            let mut stream_source = crate::audio::HttpRangeSource::open(
                source.url.as_str(),
                &source.headers,
                source.supports_range,
            )
            .expect("open HttpRangeSource via server");

            let stream = symphonia::core::io::MediaSourceStream::new(
                Box::new(stream_source),
                Default::default(),
            );
            let mut hint = symphonia::core::formats::probe::Hint::new();
            if let Some(mime) = source.mime_type.as_deref() {
                hint.mime_type(mime);
            }
            let probed = symphonia::default::get_probe().probe(
                &hint,
                stream,
                Default::default(),
                Default::default(),
            );
            match probed {
                Ok(mut format) => {
                    let track = format.default_track(symphonia::core::formats::TrackType::Audio);
                    println!(
                        "[Server Test] Symphonia probe OK! Track: {:?}",
                        track.is_some()
                    );
                }
                Err(e) => {
                    panic!("[Server Test] Symphonia probe FAILED: {e:#}");
                }
            }
            println!("[Server Test] УСПЕХ! Стрим через сервер полностью декодируется Symphonia.");
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn test_probe_stream_url_alive_deep_and_zero_clen() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        async fn spawn_mock_probe_server(
            ranges_seen: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
            handler: impl Fn(&str) -> (&'static str, &'static [u8]) + Send + Sync + 'static,
        ) -> (url::Url, tokio::task::JoinHandle<()>) {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let handler = std::sync::Arc::new(handler);
            let handle = tokio::spawn(async move {
                while let Ok((mut sock, _)) = listener.accept().await {
                    let ranges_seen = ranges_seen.clone();
                    let handler = handler.clone();
                    tokio::spawn(async move {
                        let mut buf = vec![0u8; 4096];
                        let n = sock.read(&mut buf).await.unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]).to_string();
                        let range = req
                            .lines()
                            .find_map(|l| {
                                let (k, v) = l.split_once(':')?;
                                k.trim().eq_ignore_ascii_case("range")
                                    .then(|| v.trim().to_string())
                            })
                            .unwrap_or_default();
                        ranges_seen.lock().unwrap().push(range.clone());
                        let (status_line, body) = handler(&range);
                        let resp = format!(
                            "{status_line}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        );
                        let _ = sock.write_all(resp.as_bytes()).await;
                        let _ = sock.write_all(body).await;
                    });
                }
            });
            (url::Url::parse(&format!("http://127.0.0.1:{}/videoplayback", addr.port())).unwrap(), handle)
        }

        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        let headers = BTreeMap::new();

        // 1. clen > 1.18 MiB: пробит bytes=1179648-1179648 и ловит 403 -> OneMibCap
        let seen1 = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let (url1, h1) = spawn_mock_probe_server(seen1.clone(), |r| {
            if r == "bytes=1179648-1179648" {
                ("HTTP/1.1 403 Forbidden", b"")
            } else {
                ("HTTP/1.1 206 Partial Content", b"x")
            }
        })
        .await;
        let res1 = probe_stream_url_alive(&http, &url1, &headers, 2_000_000).await;
        h1.abort();
        assert_eq!(res1, ProbeResult::OneMibCap);
        assert_eq!(*seen1.lock().unwrap(), vec!["bytes=1179648-1179648"]);

        // 2. clen == 0: 1179648 даёт 416 -> fallback bytes=0-0 даёт 206 -> Alive
        let seen2 = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let (url2, h2) = spawn_mock_probe_server(seen2.clone(), |r| {
            if r == "bytes=1179648-1179648" {
                ("HTTP/1.1 416 Range Not Satisfiable", b"")
            } else {
                ("HTTP/1.1 206 Partial Content", b"x")
            }
        })
        .await;
        let res2 = probe_stream_url_alive(&http, &url2, &headers, 0).await;
        h2.abort();
        assert_eq!(res2, ProbeResult::Alive(url2));
        assert_eq!(
            *seen2.lock().unwrap(),
            vec!["bytes=1179648-1179648", "bytes=0-0"]
        );

        // 3. clen <= 1_245_184: сразу bytes=0-0 -> Alive
        let seen3 = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let (url3, h3) =
            spawn_mock_probe_server(seen3.clone(), |_| ("HTTP/1.1 206 Partial Content", b"x"))
                .await;
        let res3 = probe_stream_url_alive(&http, &url3, &headers, 500_000).await;
        h3.abort();
        assert_eq!(res3, ProbeResult::Alive(url3));
        assert_eq!(*seen3.lock().unwrap(), vec!["bytes=0-0"]);
    }

    #[test]
    fn test_googlevideo_range_param_and_strip() {
        let raw = url::Url::parse(
            "https://rr1---sn-test.googlevideo.com/videoplayback?expire=1799999999&sparams=expire%2Cei%2Cip&sig=ABC%3D%3D&clen=3500000",
        )
        .unwrap();
        let ranged = with_googlevideo_range_param(&raw, 3_145_728, 3_499_999).unwrap();
        assert_eq!(
            ranged.as_str(),
            "https://rr1---sn-test.googlevideo.com/videoplayback?expire=1799999999&sparams=expire%2Cei%2Cip&sig=ABC%3D%3D&clen=3500000&range=3145728-3499999"
        );
        let replaced = with_googlevideo_range_param(&ranged, 0, 524_287).unwrap();
        assert_eq!(
            replaced.as_str(),
            "https://rr1---sn-test.googlevideo.com/videoplayback?expire=1799999999&sparams=expire%2Cei%2Cip&sig=ABC%3D%3D&clen=3500000&range=0-524287"
        );
        let stripped = strip_query_param(&replaced, "range").unwrap();
        assert_eq!(stripped.as_str(), raw.as_str());
    }

    #[test]
    fn test_sw_js_visitor_data_parser() {
        let payload = ")]}'\n[[null,null,[[[null,null,null,null,null,null,null,null,null,null,null,null,null,\"Cgt0ZXN0VmlzaXRvckRhdGExMjM0NTY%3D\"]]]]]";
        assert_eq!(
            super::innertube::parse_visitor_data_from_sw_js(payload).as_deref(),
            Some("Cgt0ZXN0VmlzaXRvckRhdGExMjM0NTY%3D")
        );
    }

    /// Живой end-to-end тест (запускается вручную `-- --ignored --nocapture`):
    /// резолвит реальные треки YouTube и вычитывает их чанками по 512 KiB через `?range=`
    /// до самого последнего байта `clen - 1`.
    #[tokio::test]
    #[ignore]
    async fn live_youtube_full_track_to_last_byte() {
        let client = YoutubeClient::new().expect("YoutubeClient");
        let http = clients_http();
        // 3 реальных трека разной длины (обычный, популярный, длинный)
        let video_ids = ["dQw4w9WgXcQ", "fJ9rUzIMcZQ", "kJQP7kiw5Fk"];
        for vid in video_ids {
            let stream = resolve_stream(&client, vid)
                .await
                .unwrap_or_else(|e| panic!("resolve_stream failed for {vid}: {e:#}"));
            assert!(
                stream.range_safe,
                "track {vid} must resolve with range_safe=true"
            );
            let total = stream
                .source
                .content_length
                .or((stream.content_length > 0).then_some(stream.content_length))
                .expect("content_length must be known");
            assert!(total > 512 * 1024, "track {vid} too small: {total}");
            let mut pos = 0u64;
            let chunk_size = 512 * 1024u64;
            let mut chunks_ok = 0usize;
            while pos < total {
                let end = pos.saturating_add(chunk_size - 1).min(total - 1);
                let expected = (end - pos + 1) as usize;
                let url = with_googlevideo_range_param(&stream.source.url, pos, end).unwrap();
                let mut req = http.get(url);
                for (k, v) in &stream.source.headers {
                    req = req.header(k, v);
                }
                let resp = req
                    .send()
                    .await
                    .unwrap_or_else(|e| panic!("chunk {pos}-{end} send failed for {vid}: {e}"));
                assert!(
                    resp.status().is_success(),
                    "chunk {pos}-{end} for {vid} returned HTTP {}",
                    resp.status()
                );
                let bytes = resp.bytes().await.expect("chunk body");
                assert_eq!(
                    bytes.len(),
                    expected,
                    "chunk {pos}-{end} for {vid} truncated: got {} of {expected}",
                    bytes.len()
                );
                pos = end + 1;
                chunks_ok += 1;
            }
            assert_eq!(pos, total);
            println!(
                "[LIVE OK] video={vid} total={total} bytes chunks={chunks_ok} last_byte={}",
                total - 1
            );
        }
    }
}
