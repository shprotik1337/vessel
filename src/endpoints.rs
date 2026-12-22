use crate::ssrf::PublicOnlyDnsResolver;

pub const OFFICIAL_SERVER_ID: &str = "official";
pub const OFFICIAL_SERVER_NAME: &str = "Vessel Server";
pub const OFFICIAL_SERVER_URL: &str = match option_env!("VESSEL_OFFICIAL_SERVER_URL") {
    Some(url) => url,
    None => "",
};
pub const OFFICIAL_SERVER_URL_PL: &str = match option_env!("VESSEL_OFFICIAL_SERVER_URL_PL") {
    Some(url) => url,
    None => "",
};
pub const OFFICIAL_SERVER_URL_EU: &str = match option_env!("VESSEL_OFFICIAL_SERVER_URL_EU") {
    Some(url) => url,
    None => "",
};
pub const OFFICIAL_SERVERS: &[&str] = &[
    OFFICIAL_SERVER_URL,
    OFFICIAL_SERVER_URL_PL,
    OFFICIAL_SERVER_URL_EU,
];

const OFFICIAL_HEALTH_CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(30);
const OFFICIAL_ALL_FAILED_COOLDOWN: std::time::Duration = std::time::Duration::from_secs(5);
const OFFICIAL_FAILED_SERVER_COOLDOWN: std::time::Duration = std::time::Duration::from_secs(60);
const OFFICIAL_PROBE_CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(2500);
const OFFICIAL_PROBE_TOTAL_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(4500);
const OFFICIAL_PRIMARY_GRACE_WINDOW: std::time::Duration = std::time::Duration::from_millis(750);

static ACTIVE_SERVER_INDEX: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

#[derive(Default)]
struct OfficialServerHealthState {
    last_verified_at: Option<std::time::Instant>,
    last_probe_failed_at: Option<std::time::Instant>,
    failed_until: std::collections::HashMap<usize, std::time::Instant>,
}

static OFFICIAL_HEALTH_STATE: std::sync::OnceLock<std::sync::Mutex<OfficialServerHealthState>> =
    std::sync::OnceLock::new();
static OFFICIAL_PROBE_LOCK: std::sync::OnceLock<tokio::sync::Mutex<()>> =
    std::sync::OnceLock::new();
static OFFICIAL_PROBE_CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
static OFFICIAL_ENTRIES: std::sync::OnceLock<Vec<(usize, &'static str)>> =
    std::sync::OnceLock::new();

fn health_state() -> &'static std::sync::Mutex<OfficialServerHealthState> {
    OFFICIAL_HEALTH_STATE.get_or_init(|| std::sync::Mutex::new(OfficialServerHealthState::default()))
}

fn probe_lock() -> &'static tokio::sync::Mutex<()> {
    OFFICIAL_PROBE_LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

fn probe_http_client() -> Option<&'static reqwest::Client> {
    if let Some(client) = OFFICIAL_PROBE_CLIENT.get() {
        return Some(client);
    }
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .dns_resolver(std::sync::Arc::new(PublicOnlyDnsResolver::new(cfg!(any(
            test,
            debug_assertions
        )))))
        .connect_timeout(OFFICIAL_PROBE_CONNECT_TIMEOUT)
        .timeout(OFFICIAL_PROBE_TOTAL_TIMEOUT)
        .build()
        .ok()?;
    Some(OFFICIAL_PROBE_CLIENT.get_or_init(|| client))
}

/// Нормализует базовый URL сервера: убирает пробелы, хвостовые `/` и случайный суффикс `/api/v1`.
pub fn normalize_server_url(raw: &str) -> &str {
    let trimmed = raw.trim().trim_end_matches('/');
    trimmed
        .strip_suffix(crate::protocol::API_PREFIX)
        .unwrap_or(trimmed)
        .trim_end_matches('/')
}

pub(crate) fn collect_unique_entries<'a>(raw_urls: &[&'a str]) -> Vec<(usize, &'a str)> {
    let mut out: Vec<(usize, &'a str)> = Vec::new();
    for (idx, &raw) in raw_urls.iter().enumerate() {
        let normalized = normalize_server_url(raw);
        if normalized.is_empty() {
            continue;
        }
        if out
            .iter()
            .any(|(_, existing)| existing.eq_ignore_ascii_case(normalized))
        {
            continue;
        }
        out.push((idx, normalized));
    }
    out
}

fn official_server_entries() -> &'static [(usize, &'static str)] {
    OFFICIAL_ENTRIES
        .get_or_init(|| collect_unique_entries(OFFICIAL_SERVERS))
        .as_slice()
}

/// Список всех уникальных непустых официальных URL (основной + резервные PL/EU).
pub fn official_server_urls() -> Vec<&'static str> {
    official_server_entries()
        .iter()
        .map(|(_, url)| *url)
        .collect()
}

pub fn has_official_servers() -> bool {
    !official_server_entries().is_empty()
}

pub fn has_official_server_fallback() -> bool {
    official_server_entries().len() > 1
}

pub fn primary_official_server_url() -> &'static str {
    official_server_entries()
        .first()
        .map(|(_, url)| *url)
        .unwrap_or("")
}

pub fn is_official_server_url(url: &str) -> bool {
    let normalized = normalize_server_url(url);
    if normalized.is_empty() {
        return false;
    }
    official_server_entries()
        .iter()
        .any(|(_, candidate)| candidate.eq_ignore_ascii_case(normalized))
}

pub fn active_official_server_index() -> usize {
    ACTIVE_SERVER_INDEX.load(std::sync::atomic::Ordering::Acquire)
}

pub fn active_official_server_url() -> &'static str {
    let idx = active_official_server_index();
    if let Some((_, url)) = official_server_entries().iter().find(|(i, _)| *i == idx) {
        return url;
    }
    if let Some(&raw) = OFFICIAL_SERVERS.get(idx) {
        let normalized = normalize_server_url(raw);
        if !normalized.is_empty() {
            return normalized;
        }
    }
    primary_official_server_url()
}

/// Возвращает актуальный URL для официального сервера (`id == "official"`):
/// при наличии вшитых официальных серверов всегда берёт активный (с учётом EU-failover),
/// и только в dev-сборках без `VESSEL_OFFICIAL_SERVER_URL*` падает на URL из `config.toml`.
pub fn resolve_official_server_url(configured_url: &str) -> String {
    let active = active_official_server_url();
    if !active.is_empty() {
        active.to_string()
    } else {
        normalize_server_url(configured_url).to_string()
    }
}

pub fn set_active_official_server_index(idx: usize) {
    if idx < OFFICIAL_SERVERS.len() {
        ACTIVE_SERVER_INDEX.store(idx, std::sync::atomic::Ordering::Release);
        if let Ok(mut state) = health_state().lock() {
            state.last_verified_at = None;
        }
    }
}

/// Отмечает успешный ответ официального сервера, продлевая TTL кэша health-пробы.
pub fn mark_official_server_healthy(url: &str) {
    let normalized = normalize_server_url(url);
    if normalized.is_empty() {
        return;
    }
    let Some((idx, _)) = official_server_entries()
        .iter()
        .find(|(_, candidate)| candidate.eq_ignore_ascii_case(normalized))
        .copied()
    else {
        return;
    };
    let now = std::time::Instant::now();
    if let Ok(mut state) = health_state().lock() {
        state.failed_until.remove(&idx);
        state.last_probe_failed_at = None;
        if active_official_server_index() == idx {
            state.last_verified_at = Some(now);
        }
    }
}

pub(crate) async fn probe_official_health(client: &reqwest::Client, base_url: &str) -> bool {
    let url = format!("{}/api/v1/health", normalize_server_url(base_url));
    let Ok(resp) = client.get(&url).send().await else {
        return false;
    };
    if !resp.status().is_success() {
        return false;
    }
    let Some(bytes) =
        crate::http_util::read_response_bytes_capped(resp, 16 * 1024).await
    else {
        return false;
    };
    let Ok(body) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return false;
    };
    body.get("ok").and_then(|v| v.as_bool()).unwrap_or(false)
}

async fn wait_until_optional(deadline: Option<tokio::time::Instant>) {
    match deadline {
        Some(dl) => tokio::time::sleep_until(dl).await,
        None => std::future::pending().await,
    }
}

/// Параллельно проверяет кандидатов с небольшим grace-окном для `preferred_idx`:
/// - если `preferred_idx` ответил `ok` — возвращаем его мгновенно;
/// - если `preferred_idx` быстро упал (TCP RST / connection refused) — сразу возвращаем первый здоровый резерв;
/// - если `preferred_idx` «висит» (DPI/blackhole drop), а резерв уже ответил `ok` — ждём не дольше `grace_window` и переключаемся на резерв.
pub(crate) async fn select_best_candidate_with_probe<'a, F, Fut>(
    candidates: &[(usize, &'a str)],
    preferred_idx: usize,
    grace_window: std::time::Duration,
    probe: F,
) -> Option<(usize, &'a str)>
where
    F: Fn(&'a str) -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    use futures_util::stream::{FuturesUnordered, StreamExt};

    if candidates.is_empty() {
        return None;
    }
    if candidates.len() == 1 {
        let (idx, url) = candidates[0];
        return if probe(url).await {
            Some((idx, url))
        } else {
            None
        };
    }

    let mut in_flight = FuturesUnordered::new();
    for &(idx, url) in candidates {
        let fut = probe(url);
        in_flight.push(async move { (idx, url, fut.await) });
    }

    let mut preferred_pending = candidates.iter().any(|(idx, _)| *idx == preferred_idx);
    let mut fallback_winner: Option<(usize, &'a str)> = None;
    let mut grace_deadline: Option<tokio::time::Instant> = None;

    loop {
        tokio::select! {
            biased;
            maybe = in_flight.next() => {
                let Some((idx, url, ok)) = maybe else {
                    return fallback_winner;
                };
                if idx == preferred_idx {
                    preferred_pending = false;
                    if ok {
                        return Some((idx, url));
                    }
                    if fallback_winner.is_some() {
                        return fallback_winner;
                    }
                } else if ok {
                    if !preferred_pending {
                        return Some((idx, url));
                    }
                    if fallback_winner.is_none() {
                        fallback_winner = Some((idx, url));
                        grace_deadline = Some(tokio::time::Instant::now() + grace_window);
                    }
                }
            }
            _ = wait_until_optional(grace_deadline), if grace_deadline.is_some() => {
                return fallback_winner;
            }
        }
    }
}

fn has_fresh_health_cache(now: std::time::Instant) -> bool {
    let Ok(state) = health_state().lock() else {
        return false;
    };
    if let Some(verified) = state.last_verified_at {
        if now.duration_since(verified) < OFFICIAL_HEALTH_CACHE_TTL {
            return true;
        }
    }
    if let Some(failed) = state.last_probe_failed_at {
        if now.duration_since(failed) < OFFICIAL_ALL_FAILED_COOLDOWN {
            return true;
        }
    }
    false
}

pub async fn resolve_best_official_server_url() -> &'static str {
    let entries = official_server_entries();
    if entries.is_empty() {
        return "";
    }
    if entries.len() == 1 {
        let (idx, url) = entries[0];
        ACTIVE_SERVER_INDEX.store(idx, std::sync::atomic::Ordering::Release);
        return url;
    }

    let now = std::time::Instant::now();
    if has_fresh_health_cache(now) {
        return active_official_server_url();
    }

    let _guard = probe_lock().lock().await;
    let now = std::time::Instant::now();
    if has_fresh_health_cache(now) {
        return active_official_server_url();
    }

    let current_url = active_official_server_url();
    let current_idx = active_official_server_index();
    let preferred_idx = {
        let state = health_state().lock().ok();
        let in_cooldown = |idx: usize| -> bool {
            state
                .as_ref()
                .and_then(|s| s.failed_until.get(&idx))
                .is_some_and(|until| *until > now)
        };
        if entries.iter().any(|(i, _)| *i == current_idx) && !in_cooldown(current_idx) {
            current_idx
        } else {
            entries
                .iter()
                .find(|(i, _)| !in_cooldown(*i))
                .map(|(i, _)| *i)
                .unwrap_or(entries[0].0)
        }
    };

    let Some(http) = probe_http_client() else {
        return current_url;
    };

    if let Some((winner_idx, winner_url)) = select_best_candidate_with_probe(
        entries,
        preferred_idx,
        OFFICIAL_PRIMARY_GRACE_WINDOW,
        |url| probe_official_health(http, url),
    )
    .await
    {
        let finished_at = std::time::Instant::now();
        ACTIVE_SERVER_INDEX.store(winner_idx, std::sync::atomic::Ordering::Release);
        if let Ok(mut state) = health_state().lock() {
            state.last_verified_at = Some(finished_at);
            state.last_probe_failed_at = None;
            state.failed_until.remove(&winner_idx);
            if winner_idx != preferred_idx {
                state
                    .failed_until
                    .insert(preferred_idx, finished_at + OFFICIAL_FAILED_SERVER_COOLDOWN);
            }
        }
        if !winner_url.eq_ignore_ascii_case(current_url) {
            crate::dlog!(
                "[server] switched active official server: {} -> {}",
                current_url,
                winner_url
            );
        }
        return winner_url;
    }

    if let Ok(mut state) = health_state().lock() {
        state.last_verified_at = None;
        state.last_probe_failed_at = Some(std::time::Instant::now());
    }
    current_url
}

/// Переключает активный официальный сервер после сетевого сбоя `failed_url`.
/// Возвращает `Some(new_url)`, если удалось найти живой резервный сервер (или соседний
/// конкурентный запрос уже переключил клиент на другой URL).
pub async fn failover_official_server_url(failed_url: &str) -> Option<&'static str> {
    let entries = official_server_entries();
    if entries.len() < 2 {
        return None;
    }

    let failed_norm = normalize_server_url(failed_url);
    let failed_idx = entries
        .iter()
        .find(|(_, url)| url.eq_ignore_ascii_case(failed_norm))
        .map(|(idx, _)| *idx)?;

    // Быстрый путь: другой параллельный запрос уже успел переключить сервер.
    let current_now = active_official_server_url();
    if active_official_server_index() != failed_idx
        && !current_now.is_empty()
        && !current_now.eq_ignore_ascii_case(failed_norm)
    {
        return Some(current_now);
    }

    let _guard = probe_lock().lock().await;
    let current_after_lock = active_official_server_url();
    if active_official_server_index() != failed_idx
        && !current_after_lock.is_empty()
        && !current_after_lock.eq_ignore_ascii_case(failed_norm)
    {
        return Some(current_after_lock);
    }

    let now = std::time::Instant::now();
    if let Ok(mut state) = health_state().lock() {
        state
            .failed_until
            .insert(failed_idx, now + OFFICIAL_FAILED_SERVER_COOLDOWN);
        state.last_verified_at = None;
    }

    let alternatives: Vec<(usize, &'static str)> = entries
        .iter()
        .copied()
        .filter(|(idx, _)| *idx != failed_idx)
        .collect();
    let preferred_alt = alternatives.first().map(|(i, _)| *i)?;

    let http = probe_http_client()?;
    if let Some((winner_idx, winner_url)) = select_best_candidate_with_probe(
        &alternatives,
        preferred_alt,
        OFFICIAL_PRIMARY_GRACE_WINDOW,
        |url| probe_official_health(http, url),
    )
    .await
    {
        let finished_at = std::time::Instant::now();
        ACTIVE_SERVER_INDEX.store(winner_idx, std::sync::atomic::Ordering::Release);
        if let Ok(mut state) = health_state().lock() {
            state.last_verified_at = Some(finished_at);
            state.last_probe_failed_at = None;
            state.failed_until.remove(&winner_idx);
        }
        crate::dlog!(
            "[server] runtime failover: {} -> {}",
            failed_norm,
            winner_url
        );
        return Some(winner_url);
    }

    if let Ok(mut state) = health_state().lock() {
        state.last_probe_failed_at = Some(std::time::Instant::now());
    }
    None
}
