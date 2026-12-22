use std::{
    collections::{BTreeMap, HashSet},
    io::{self, Read, Seek, SeekFrom},
    sync::{
        Arc, Condvar, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use anyhow::{Context, Result};
use reqwest::{
    StatusCode,
    blocking::Client,
    header::{CONTENT_LENGTH, CONTENT_RANGE, HeaderMap, HeaderName, HeaderValue, RANGE, USER_AGENT},
};
use symphonia::core::io::MediaSource;

pub(crate) const HTTP_CHUNK_BYTES: usize = 512 * 1024; // 512KB — оптимум по числу запросов к CDN и скорости старта
// UA по умолчанию, если источник не задал свой собственный
const BROWSER_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:140.0) Gecko/20100101 Firefox/140.0";

/// Общий долгоживущий keep-alive HTTP-клиент для аудиопотоков с защитой от DNS-rebinding
/// (`PublicOnlyDnsResolver`) на уровне каждого нового TCP-соединения.
/// Не использует глобальный `.timeout()`, чтобы длинные non-range потоки не обрывались
/// принудительно (range-чанки защищены per-request `.timeout(25s)`, а half-open обрывы
/// детектируются через `tcp_keepalive(30s)`).
fn shared_audio_http_client() -> Result<Client> {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    if let Some(existing) = CLIENT.get() {
        return Ok(existing.clone());
    }
    let built = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .pool_max_idle_per_host(16)
        .pool_idle_timeout(Duration::from_secs(90))
        .tcp_keepalive(Duration::from_secs(30))
        .dns_resolver(Arc::new(crate::config::PublicOnlyDnsResolver::new(cfg!(
            any(test, debug_assertions)
        ))))
        .build()?;
    let _ = CLIENT.set(built.clone());
    Ok(CLIENT.get().cloned().unwrap_or(built))
}

pub(crate) struct ChunkData {
    pub(crate) start: u64,
    pub(crate) bytes: Vec<u8>,
    pub(crate) length: Option<u64>,
    pub(crate) range_supported: bool,
}

/// Общий RAM-буфер для всех инстансов `HttpRangeSource` одного трека и фонового загрузчика.
pub(crate) struct SharedTrackBuffer {
    client: Client,
    url: String,
    headers: HeaderMap,
    range_supported: AtomicBool,
    total_length: Mutex<Option<u64>>,
    chunks: Mutex<BTreeMap<u64, Arc<Vec<u8>>>>,
    in_flight: Mutex<HashSet<u64>>,
    in_flight_cond: Condvar,
    playback_offset: AtomicU64,
    /// Минимальное смещение, начиная с которого источник вернул постоянный HTTP 403/404/410
    /// (`u64::MAX` = ограничений нет). Не даёт декодеру бесконечно долбить мёртвый диапазон.
    blocked_from: AtomicU64,
    /// Защищает от повторных полных рескачиваний через `fetch_without_range` при `range_supported == false`.
    non_range_fallback_attempted: AtomicBool,
    /// Идёт ли уже одиночная последовательная дочитка открытого `200 OK` потока без `Range`.
    non_range_stream_active: AtomicBool,
    /// Флаг отмены буфера при смене трека / `reset()` — немедленно прерывает фоновые и ожидающие потоки.
    cancelled: AtomicBool,
}

const MAX_CACHED_TRACK_CHUNKS: usize = 256; // 128 МиБ при чанке 512 КиБ
const MAX_FALLBACK_SKIP_BYTES: u64 = 64 * 1024 * 1024;

impl SharedTrackBuffer {
    pub(crate) fn new(
        url: &str,
        headers: &BTreeMap<String, String>,
        prefer_range: bool,
    ) -> Result<Arc<Self>> {
        let client = shared_audio_http_client()?;
        let mut headers = normalize_headers(headers)?;
        if !headers.contains_key(USER_AGENT) {
            headers.insert(USER_AGENT, HeaderValue::from_static(BROWSER_UA));
        }

        Self::from_client_and_headers(client, url.to_string(), headers, prefer_range)
    }

    /// Создаёт `SharedTrackBuffer` БЕЗ синхронного сетевого запроса (не блокирует `GuiCore` mutex).
    /// Первый чанк `0..512KB` и остальные чанки загружаются в фоне (`spawn_preloader` / декодер).
    #[allow(dead_code)]
    pub(crate) fn new_deferred(
        url: &str,
        headers: &BTreeMap<String, String>,
        prefer_range: bool,
    ) -> Result<Arc<Self>> {
        Self::new_deferred_with_length(url, headers, prefer_range, None)
    }

    pub(crate) fn new_deferred_with_length(
        url: &str,
        headers: &BTreeMap<String, String>,
        prefer_range: bool,
        initial_length: Option<u64>,
    ) -> Result<Arc<Self>> {
        let client = shared_audio_http_client()?;
        let mut headers = normalize_headers(headers)?;
        if !headers.contains_key(USER_AGENT) {
            headers.insert(USER_AGENT, HeaderValue::from_static(BROWSER_UA));
        }
        Ok(Arc::new(Self {
            client,
            url: url.to_string(),
            headers,
            range_supported: AtomicBool::new(prefer_range),
            total_length: Mutex::new(initial_length.filter(|&n| n > 0)),
            chunks: Mutex::new(BTreeMap::new()),
            in_flight: Mutex::new(HashSet::new()),
            in_flight_cond: Condvar::new(),
            playback_offset: AtomicU64::new(0),
            blocked_from: AtomicU64::new(u64::MAX),
            non_range_fallback_attempted: AtomicBool::new(false),
            non_range_stream_active: AtomicBool::new(false),
            cancelled: AtomicBool::new(false),
        }))
    }

    pub(crate) fn from_client_and_headers(
        client: Client,
        url: String,
        headers: HeaderMap,
        prefer_range: bool,
    ) -> Result<Arc<Self>> {
        let buffer = Arc::new(Self {
            client,
            url,
            headers,
            range_supported: AtomicBool::new(prefer_range),
            total_length: Mutex::new(None),
            chunks: Mutex::new(BTreeMap::new()),
            in_flight: Mutex::new(HashSet::new()),
            in_flight_cond: Condvar::new(),
            playback_offset: AtomicU64::new(0),
            blocked_from: AtomicU64::new(u64::MAX),
            non_range_fallback_attempted: AtomicBool::new(false),
            non_range_stream_active: AtomicBool::new(false),
            cancelled: AtomicBool::new(false),
        });

        // Загружаем первый чанк (0..512KB) синхронно для мгновенного старта воспроизведения.
        let (first_chunk, remaining_stream) = fetch_chunk_bytes_with_stream(
            &buffer.client,
            &buffer.url,
            &buffer.headers,
            buffer.range_supported.load(Ordering::Acquire),
            0,
            None,
            None,
            None,
            None,
        )?;
        let chunk_len = first_chunk.bytes.len() as u64;
        let total_len = first_chunk.length;
        buffer.apply_chunk(
            first_chunk.start,
            first_chunk.bytes,
            total_len,
            first_chunk.range_supported,
        );
        if let Some(resp) = remaining_stream {
            buffer
                .non_range_fallback_attempted
                .store(true, Ordering::Release);
            let next_start = first_chunk.start.saturating_add(chunk_len);
            spawn_non_range_reader(&buffer, next_start, resp, total_len);
        }

        Ok(buffer)
    }

    pub(crate) fn total_length(&self) -> Option<u64> {
        *self.total_length.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub(crate) fn url(&self) -> &str {
        &self.url
    }

    pub(crate) fn headers_match(&self, raw: &BTreeMap<String, String>) -> bool {
        let Ok(mut normalized) = normalize_headers(raw) else {
            return false;
        };
        if !normalized.contains_key(USER_AGENT) {
            normalized.insert(USER_AGENT, HeaderValue::from_static(BROWSER_UA));
        }
        self.headers == normalized
    }

    pub(crate) fn is_blocked(&self) -> bool {
        self.blocked_from.load(Ordering::Acquire) < u64::MAX
    }

    pub(crate) fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
        let _guard = self.in_flight.lock().unwrap_or_else(|p| p.into_inner());
        self.in_flight_cond.notify_all();
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    pub(crate) fn set_playback_offset(&self, offset: u64) {
        let prev = self.playback_offset.swap(offset, Ordering::AcqRel);
        if prev / HTTP_CHUNK_BYTES as u64 != offset / HTTP_CHUNK_BYTES as u64 {
            let _guard = self.in_flight.lock().unwrap_or_else(|p| p.into_inner());
            self.in_flight_cond.notify_all();
        }
    }

    #[allow(dead_code)]
    pub(crate) fn playback_offset(&self) -> u64 {
        self.playback_offset.load(Ordering::Acquire)
    }

    #[allow(dead_code)]
    pub(crate) fn is_range_supported(&self) -> bool {
        self.range_supported.load(Ordering::Acquire)
    }

    #[allow(dead_code)]
    pub(crate) fn cached_chunk_count(&self) -> usize {
        self.chunks.lock().unwrap_or_else(|p| p.into_inner()).len()
    }

    #[allow(dead_code)]
    pub(crate) fn contains_chunk(&self, start: u64) -> bool {
        self.chunks
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .contains_key(&start)
    }

    pub(crate) fn get_chunk(&self, start: u64) -> Option<Arc<Vec<u8>>> {
        self.chunks
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(&start)
            .cloned()
    }

    pub(crate) fn find_covering_chunk(&self, pos: u64) -> Option<(u64, Arc<Vec<u8>>)> {
        let chunks = self.chunks.lock().unwrap_or_else(|p| p.into_inner());
        let (&start, chunk) = chunks.range(..=pos).next_back()?;
        let end = start.saturating_add(chunk.len() as u64);
        if pos < end {
            Some((start, Arc::clone(chunk)))
        } else {
            None
        }
    }

    pub(crate) fn has_short_chunk_ending_before(&self, aligned_start: u64, pos: u64) -> bool {
        let chunks = self.chunks.lock().unwrap_or_else(|p| p.into_inner());
        let Some((&start, chunk)) = chunks.range(..=pos).next_back() else {
            return false;
        };
        if start < aligned_start {
            return false;
        }
        let end = start.saturating_add(chunk.len() as u64);
        !chunk.is_empty() && end <= pos
    }

    pub(crate) fn is_fully_buffered(&self) -> bool {
        let total_length = match *self.total_length.lock().unwrap_or_else(|p| p.into_inner()) {
            Some(len) if len > 0 => len,
            _ => return false,
        };
        let chunks = self.chunks.lock().unwrap_or_else(|p| p.into_inner());
        let mut expected_start = 0u64;
        while expected_start < total_length {
            if let Some(chunk) = chunks.get(&expected_start) {
                if chunk.is_empty() {
                    return false;
                }
                expected_start = expected_start.saturating_add(chunk.len() as u64);
            } else {
                return false;
            }
        }
        true
    }

    pub(crate) fn apply_chunk(
        &self,
        start: u64,
        bytes: Vec<u8>,
        length: Option<u64>,
        range_supported: bool,
    ) {
        if let Some(len) = length.filter(|&l| l > 0) {
            // Авторитетный HTTP Content-Range / Content-Length всегда уточняет
            // предварительный content_length из метаданных провайдера.
            let mut total_len = self.total_length.lock().unwrap_or_else(|p| p.into_inner());
            *total_len = Some(len);
        }
        self.range_supported.store(range_supported, Ordering::Release);
        if bytes.is_empty() {
            return;
        }
        let mut chunks = self.chunks.lock().unwrap_or_else(|p| p.into_inner());
        if chunks.len() >= MAX_CACHED_TRACK_CHUNKS && !chunks.contains_key(&start) {
            let play_pos = self.playback_offset.load(Ordering::Relaxed);
            if let Some(farthest_key) = chunks
                .keys()
                .max_by_key(|&&k| k.abs_diff(play_pos))
                .copied()
            {
                chunks.remove(&farthest_key);
            }
        }
        chunks.insert(start, Arc::new(bytes));
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn ensure_chunk_foreground(
        self: &Arc<Self>,
        start: u64,
    ) -> io::Result<Arc<Vec<u8>>> {
        self.ensure_chunk_foreground_with_cancel(start, None)
            .map(|(_, chunk)| chunk)
    }

    pub(crate) fn ensure_chunk_foreground_with_cancel(
        self: &Arc<Self>,
        start: u64,
        decoder_cancel: Option<&AtomicBool>,
    ) -> io::Result<(u64, Arc<Vec<u8>>)> {
        let is_cancelled = || {
            self.is_cancelled() || decoder_cancel.is_some_and(|c| c.load(Ordering::Acquire))
        };
        if is_cancelled() {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "загрузка фрагмента отменена",
            ));
        }
        if let Some(hit) = self.find_covering_chunk(start) {
            return Ok(hit);
        }
        let blocked_from = self.blocked_from.load(Ordering::Acquire);
        if start >= blocked_from {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                super::AudioError::new(
                    super::AudioErrorKind::StreamAuthExpired,
                    "источник отклонил загрузку этого фрагмента (HTTP 403/404)",
                ),
            ));
        }

        // Если чанк прямо сейчас загружается фоновым preloader'ом или открытым 200 OK стримом — ждём результат.
        {
            let mut in_flight = self.in_flight.lock().unwrap_or_else(|p| p.into_inner());
            let start_wait = std::time::Instant::now();
            while in_flight.contains(&start) || self.non_range_stream_active.load(Ordering::Acquire)
            {
                if is_cancelled() {
                    return Err(io::Error::new(
                        io::ErrorKind::Interrupted,
                        "загрузка фрагмента отменена",
                    ));
                }
                let max_wait = if self.non_range_stream_active.load(Ordering::Acquire) {
                    Duration::from_secs(15)
                } else {
                    Duration::from_secs(5)
                };
                if start_wait.elapsed() > max_wait {
                    break;
                }
                let (guard, _) = self
                    .in_flight_cond
                    .wait_timeout(in_flight, Duration::from_millis(50))
                    .unwrap_or_else(|p| p.into_inner());
                in_flight = guard;
                if is_cancelled() {
                    return Err(io::Error::new(
                        io::ErrorKind::Interrupted,
                        "загрузка фрагмента отменена",
                    ));
                }
                if self.find_covering_chunk(start).is_some()
                    || start >= self.blocked_from.load(Ordering::Acquire)
                {
                    break;
                }
            }
            if let Some(hit) = self.find_covering_chunk(start) {
                return Ok(hit);
            }
            if start >= self.blocked_from.load(Ordering::Acquire) {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    super::AudioError::new(
                        super::AudioErrorKind::StreamAuthExpired,
                        "источник отклонил загрузку этого фрагмента (HTTP 403/404)",
                    ),
                ));
            }
            let waited_non_range = self.non_range_stream_active.load(Ordering::Acquire);
            if waited_non_range && start_wait.elapsed() > Duration::from_secs(15) {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    super::AudioError::new(
                        super::AudioErrorKind::StreamTimeout,
                        "таймаут ожидания фрагмента из non-range потока",
                    ),
                ));
            }
            if !self.range_supported.load(Ordering::Acquire)
                && start > 0
                && self.non_range_fallback_attempted.load(Ordering::Acquire)
            {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    super::AudioError::new(
                        super::AudioErrorKind::StreamRangeUnsupported,
                        "источник не поддерживает HTTP Range",
                    ),
                ));
            }
            in_flight.insert(start);
        }

        // Загружаем чанк синхронно с высоким приоритетом для декодера
        let range_supported = self.range_supported.load(Ordering::Acquire);
        let known_total = self.total_length();
        let result = fetch_chunk_bytes_with_stream(
            &self.client,
            &self.url,
            &self.headers,
            range_supported,
            start,
            known_total,
            Some(&self.non_range_fallback_attempted),
            Some(&self.cancelled),
            decoder_cancel,
        );

        match result {
            Ok((chunk_data, remaining_stream)) => {
                let chunk_len = chunk_data.bytes.len() as u64;
                let total_len = chunk_data.length;
                let is_clean_eof = chunk_data.bytes.is_empty()
                    && total_len.or(known_total).is_some_and(|tot| start >= tot);
                self.apply_chunk(
                    chunk_data.start,
                    chunk_data.bytes,
                    total_len,
                    chunk_data.range_supported,
                );
                if let Some(resp) = remaining_stream {
                    self.non_range_fallback_attempted
                        .store(true, Ordering::Release);
                    let next_start = chunk_data.start.saturating_add(chunk_len);
                    spawn_non_range_reader(self, next_start, resp, total_len);
                }
                {
                    let mut in_flight = self.in_flight.lock().unwrap_or_else(|p| p.into_inner());
                    in_flight.remove(&start);
                    self.in_flight_cond.notify_all();
                }
                if is_clean_eof {
                    return Ok((start, Arc::new(Vec::new())));
                }
                self.find_covering_chunk(start)
                    .or_else(|| self.get_chunk(start).map(|c| (start, c)))
                    .ok_or_else(|| io::Error::other("чанк не найден после загрузки"))
            }
            Err(err) => {
                if is_permanent_chunk_error(&err) {
                    self.blocked_from.fetch_min(start, Ordering::AcqRel);
                }
                {
                    let mut in_flight = self.in_flight.lock().unwrap_or_else(|p| p.into_inner());
                    in_flight.remove(&start);
                    self.in_flight_cond.notify_all();
                }
                Err(err)
            }
        }
    }
}

fn spawn_non_range_reader(
    buffer: &Arc<SharedTrackBuffer>,
    start_pos: u64,
    mut response: reqwest::blocking::Response,
    total_len: Option<u64>,
) {
    if buffer.non_range_stream_active.swap(true, Ordering::AcqRel) {
        return;
    }
    let weak = Arc::downgrade(buffer);
    if let Err(err) = thread::Builder::new()
        .name("vessel-non-range-reader".to_string())
        .spawn(move || {
            struct ActiveGuard(std::sync::Weak<SharedTrackBuffer>);
            impl Drop for ActiveGuard {
                fn drop(&mut self) {
                    if let Some(buf) = self.0.upgrade() {
                        buf.non_range_stream_active.store(false, Ordering::Release);
                        let _in_flight = buf.in_flight.lock().unwrap_or_else(|p| p.into_inner());
                        buf.in_flight_cond.notify_all();
                    }
                }
            }
            let _guard = ActiveGuard(weak.clone());
            let mut pos = start_pos;
            loop {
                loop {
                    let Some(buf) = weak.upgrade() else {
                        return;
                    };
                    if buf.is_cancelled() || buf.blocked_from.load(Ordering::Acquire) <= pos {
                        return;
                    }
                    let play_chunk = (buf.playback_offset.load(Ordering::Acquire)
                        / HTTP_CHUNK_BYTES as u64)
                        * HTTP_CHUNK_BYTES as u64;
                    let ahead_count = buf
                        .chunks
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .range(play_chunk..)
                        .count();
                    drop(buf);
                    if ahead_count < MAX_CACHED_TRACK_CHUNKS / 2 {
                        break;
                    }
                    thread::sleep(Duration::from_millis(50));
                }

                let mut chunk = Vec::with_capacity(HTTP_CHUNK_BYTES);
                if let Err(err) = response
                    .by_ref()
                    .take(HTTP_CHUNK_BYTES as u64)
                    .read_to_end(&mut chunk)
                {
                    crate::dlog!("[non-range] ошибка чтения потока на позиции {pos}: {err}");
                    break;
                }
                if chunk.is_empty() {
                    if let Some(buf) = weak.upgrade()
                        && total_len.is_none_or(|tot| pos >= tot)
                    {
                        let mut tl = buf.total_length.lock().unwrap_or_else(|p| p.into_inner());
                        if tl.is_none() {
                            *tl = Some(pos);
                        }
                    }
                    break;
                }
                let read_len = chunk.len() as u64;
                let eof_reached = read_len < HTTP_CHUNK_BYTES as u64;
                let truncated_early = eof_reached
                    && total_len.is_some_and(|tot| pos.saturating_add(read_len) < tot);
                let Some(buf) = weak.upgrade() else {
                    break;
                };
                let effective_len = if eof_reached && !truncated_early {
                    total_len.or(Some(pos.saturating_add(read_len)))
                } else {
                    total_len
                };
                buf.apply_chunk(pos, chunk, effective_len, false);
                {
                    let _in_flight = buf.in_flight.lock().unwrap_or_else(|p| p.into_inner());
                    buf.in_flight_cond.notify_all();
                }
                pos = pos.saturating_add(read_len);
                if truncated_early {
                    if let Some(tot) = total_len {
                        crate::dlog!(
                            "[non-range] поток оборван раньше Content-Length ({pos} < {tot})"
                        );
                    }
                    break;
                }
                if eof_reached {
                    break;
                }
            }
        })
    {
        crate::dlog!("[non-range] не удалось запустить поток дочитывания: {err}");
        buffer.non_range_stream_active.store(false, Ordering::Release);
        let _in_flight = buffer.in_flight.lock().unwrap_or_else(|p| p.into_inner());
        buffer.in_flight_cond.notify_all();
    }
}

pub(crate) fn spawn_preloader(
    buffer: Arc<SharedTrackBuffer>,
    cancel: Arc<AtomicBool>,
) -> Option<JoinHandle<()>> {
    match thread::Builder::new()
        .name("vessel-preloader".to_string())
        .spawn(move || {
            run_preloader(buffer, cancel);
        })
    {
        Ok(handle) => Some(handle),
        Err(err) => {
            crate::dlog!("[preload] failed to spawn vessel-preloader thread: {err}");
            None
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum PreloadNext {
    Fetch(u64),
    WaitWindow,
    Done,
}

fn run_preloader(buffer: Arc<SharedTrackBuffer>, cancel: Arc<AtomicBool>) {
    crate::dlog!("[preload] background preloader started");

    let mut consecutive_errors = 0;
    while !cancel.load(Ordering::Acquire) && !buffer.is_cancelled() {
        let target_start = match buffer.total_length() {
            Some(len) if len > 0 => {
                if !buffer.range_supported.load(Ordering::Acquire) {
                    crate::dlog!("[preload] range unsupported, stopping preloader");
                    break;
                }
                match select_next_missing_chunk(&buffer, len) {
                    PreloadNext::Fetch(next_chunk) => next_chunk,
                    PreloadNext::WaitWindow => {
                        // Скользящее окно (64 МиБ вперёд) для длинного трека (>128 МиБ) заполнено:
                        // ждём сдвига `playback_offset` или отмены вместо преждевременного выхода.
                        let guard = buffer.in_flight.lock().unwrap_or_else(|p| p.into_inner());
                        let _ = buffer
                            .in_flight_cond
                            .wait_timeout(guard, Duration::from_millis(500))
                            .unwrap_or_else(|p| p.into_inner());
                        continue;
                    }
                    PreloadNext::Done => {
                        crate::dlog!("[preload] track fully preloaded ({len} bytes)");
                        break;
                    }
                }
            }
            _ => {
                // Первый чанк ещё не загружен (deferred init): подхватываем 0..512KB в фоне,
                // если декодер ещё не начал его качать.
                let chunk0_busy_or_ready = {
                    let in_flight = buffer.in_flight.lock().unwrap_or_else(|p| p.into_inner());
                    in_flight.contains(&0)
                        || buffer
                            .chunks
                            .lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .contains_key(&0)
                };
                if chunk0_busy_or_ready {
                    thread::sleep(Duration::from_millis(50));
                    continue;
                }
                0
            }
        };

        // Регистрируем чанк в in_flight
        {
            let mut in_flight = buffer.in_flight.lock().unwrap_or_else(|p| p.into_inner());
            if in_flight.contains(&target_start)
                || buffer
                    .chunks
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .get(&target_start)
                    .is_some_and(|c| !c.is_empty())
            {
                thread::sleep(Duration::from_millis(20));
                continue;
            }
            in_flight.insert(target_start);
        }

        let range_supported = buffer.range_supported.load(Ordering::Acquire);
        let known_total = buffer.total_length();
        let fetch_result = fetch_chunk_bytes_with_stream(
            &buffer.client,
            &buffer.url,
            &buffer.headers,
            range_supported,
            target_start,
            known_total,
            Some(&buffer.non_range_fallback_attempted),
            Some(cancel.as_ref()),
            None,
        );

        match fetch_result {
            Ok((chunk_data, remaining_stream)) => {
                consecutive_errors = 0;
                let chunk_len = chunk_data.bytes.len() as u64;
                let total_len = chunk_data.length;
                buffer.apply_chunk(
                    chunk_data.start,
                    chunk_data.bytes,
                    total_len,
                    chunk_data.range_supported,
                );
                if let Some(resp) = remaining_stream {
                    buffer
                        .non_range_fallback_attempted
                        .store(true, Ordering::Release);
                    let next_start = chunk_data.start.saturating_add(chunk_len);
                    spawn_non_range_reader(&buffer, next_start, resp, total_len);
                    let mut in_flight = buffer.in_flight.lock().unwrap_or_else(|p| p.into_inner());
                    in_flight.remove(&target_start);
                    buffer.in_flight_cond.notify_all();
                    break;
                }
            }
            Err(err) => {
                consecutive_errors += 1;
                crate::dlog!("[preload] error fetching chunk {target_start}: {err}");
                let permanent = is_permanent_chunk_error(&err);
                if permanent {
                    buffer
                        .blocked_from
                        .fetch_min(target_start, Ordering::AcqRel);
                }
                if permanent || consecutive_errors >= 5 {
                    crate::dlog!("[preload] unrecoverable HTTP error, stopping preloader");
                    let mut in_flight = buffer.in_flight.lock().unwrap_or_else(|p| p.into_inner());
                    in_flight.remove(&target_start);
                    buffer.in_flight_cond.notify_all();
                    break;
                }
                // Снимаем `in_flight` ДО 300ms паузы, чтобы foreground-декодер не ждал sleep прелоадера.
                {
                    let mut in_flight = buffer.in_flight.lock().unwrap_or_else(|p| p.into_inner());
                    in_flight.remove(&target_start);
                    buffer.in_flight_cond.notify_all();
                }
                thread::sleep(Duration::from_millis(300));
                continue;
            }
        }

        // Снимаем регистрацию из in_flight и оповещаем ожидающих СТРОГО ПОСЛЕ apply_chunk
        {
            let mut in_flight = buffer.in_flight.lock().unwrap_or_else(|p| p.into_inner());
            in_flight.remove(&target_start);
            buffer.in_flight_cond.notify_all();
        }

        if cancel.load(Ordering::Acquire) {
            crate::dlog!("[preload] preloader cancelled");
            break;
        }
    }
    crate::dlog!("[preload] background preloader exited");
}

fn select_next_missing_chunk(buffer: &SharedTrackBuffer, total_length: u64) -> PreloadNext {
    // Единый порядок захвата мьютексов (in_flight -> chunks), как в ensure_chunk_foreground и run_preloader,
    // чтобы исключить ABBA deadlock.
    let in_flight = buffer.in_flight.lock().unwrap_or_else(|p| p.into_inner());
    let chunks = buffer.chunks.lock().unwrap_or_else(|p| p.into_inner());

    let playback_offset = buffer.playback_offset.load(Ordering::Acquire);
    let current_chunk_start =
        (playback_offset / HTTP_CHUNK_BYTES as u64) * HTTP_CHUNK_BYTES as u64;

    let max_cache_bytes = (MAX_CACHED_TRACK_CHUNKS as u64) * (HTTP_CHUNK_BYTES as u64);
    let exceeds_cache_budget = total_length > max_cache_bytes;
    let forward_limit = if exceeds_cache_budget {
        // Для длинных треков (> 128 МиБ) качаем только скользящее окно вперёд (до 64 МиБ),
        // иначе apply_chunk вытесняет дальние чанки, а preloader бесконечно перекачивает их по кругу.
        let ahead_bytes = ((MAX_CACHED_TRACK_CHUNKS / 2) as u64) * (HTTP_CHUNK_BYTES as u64);
        current_chunk_start
            .saturating_add(ahead_bytes)
            .min(total_length)
    } else {
        total_length
    };

    // 1. Приоритетный поиск вперед от текущей позиции воспроизведения (в пределах окна),
    //    с учётом фактического покрытия коротких 206-чанков (< HTTP_CHUNK_BYTES).
    let mut pos = current_chunk_start;
    while pos < forward_limit {
        if let Some((&start, chunk)) = chunks.range(..=pos).next_back() {
            let end = start.saturating_add(chunk.len() as u64);
            if !chunk.is_empty() && end > pos {
                pos = end;
                continue;
            }
        }
        if !in_flight.contains(&pos) {
            return PreloadNext::Fetch(pos);
        }
        pos = ((pos / HTTP_CHUNK_BYTES as u64) + 1).saturating_mul(HTTP_CHUNK_BYTES as u64);
    }

    // 2. Поиск от начала файла до текущей позиции — только если весь трек помещается в кэш
    if !exceeds_cache_budget {
        let mut pos = 0u64;
        while pos < current_chunk_start && pos < total_length {
            if let Some((&start, chunk)) = chunks.range(..=pos).next_back() {
                let end = start.saturating_add(chunk.len() as u64);
                if !chunk.is_empty() && end > pos {
                    pos = end;
                    continue;
                }
            }
            if !in_flight.contains(&pos) {
                return PreloadNext::Fetch(pos);
            }
            pos = ((pos / HTTP_CHUNK_BYTES as u64) + 1).saturating_mul(HTTP_CHUNK_BYTES as u64);
        }
        return PreloadNext::Done;
    }

    if forward_limit >= total_length {
        PreloadNext::Done
    } else {
        PreloadNext::WaitWindow
    }
}

pub(crate) struct HttpRangeSource {
    buffer: Arc<SharedTrackBuffer>,
    position: u64,
    cancel: Option<Arc<AtomicBool>>,
    decoder_cancel: Option<Arc<AtomicBool>>,
}

impl Drop for HttpRangeSource {
    fn drop(&mut self) {
        if let Some(cancel) = &self.cancel {
            cancel.store(true, Ordering::Release);
            self.buffer.cancel();
        }
    }
}

impl HttpRangeSource {
    #[allow(dead_code)]
    pub(crate) fn open(
        url: &str,
        headers: &BTreeMap<String, String>,
        prefer_range: bool,
    ) -> Result<Self> {
        Self::open_with_cancel(url, headers, prefer_range, None)
    }

    pub(crate) fn open_with_cancel(
        url: &str,
        headers: &BTreeMap<String, String>,
        prefer_range: bool,
        decoder_cancel: Option<Arc<AtomicBool>>,
    ) -> Result<Self> {
        let buffer = SharedTrackBuffer::new(url, headers, prefer_range)?;
        let cancel = Arc::new(AtomicBool::new(false));
        let _ = spawn_preloader(Arc::clone(&buffer), Arc::clone(&cancel));
        Ok(Self {
            buffer,
            position: 0,
            cancel: Some(cancel),
            decoder_cancel,
        })
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn from_shared_buffer(buffer: Arc<SharedTrackBuffer>) -> Self {
        Self::from_shared_buffer_with_cancel(buffer, None)
    }

    pub(crate) fn from_shared_buffer_with_cancel(
        buffer: Arc<SharedTrackBuffer>,
        decoder_cancel: Option<Arc<AtomicBool>>,
    ) -> Self {
        Self {
            buffer,
            position: 0,
            cancel: None,
            decoder_cancel,
        }
    }

    #[allow(dead_code)]
    pub(crate) fn shared_buffer(&self) -> Arc<SharedTrackBuffer> {
        Arc::clone(&self.buffer)
    }
}

fn is_permanent_chunk_error(err: &io::Error) -> bool {
    matches!(
        err.kind(),
        io::ErrorKind::PermissionDenied | io::ErrorKind::NotFound | io::ErrorKind::Unsupported
    )
}

fn http_status_error(status: StatusCode) -> io::Error {
    let msg = format!("источник вернул HTTP {status}");
    match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => io::Error::new(
            io::ErrorKind::PermissionDenied,
            super::AudioError::new(super::AudioErrorKind::StreamAuthExpired, msg),
        ),
        StatusCode::NOT_FOUND | StatusCode::GONE => io::Error::new(
            io::ErrorKind::NotFound,
            super::AudioError::new(super::AudioErrorKind::StreamAuthExpired, msg),
        ),
        StatusCode::TOO_MANY_REQUESTS => io::Error::new(
            io::ErrorKind::WouldBlock,
            super::AudioError::new(super::AudioErrorKind::StreamRateLimited, msg),
        ),
        StatusCode::REQUEST_TIMEOUT
        | StatusCode::INTERNAL_SERVER_ERROR
        | StatusCode::BAD_GATEWAY
        | StatusCode::SERVICE_UNAVAILABLE
        | StatusCode::GATEWAY_TIMEOUT => io::Error::new(
            io::ErrorKind::TimedOut,
            super::AudioError::new(super::AudioErrorKind::StreamTimeout, msg),
        ),
        _ => io::Error::other(msg),
    }
}

fn fetch_chunk_bytes_with_stream(
    client: &Client,
    url: &str,
    headers: &HeaderMap,
    range_supported: bool,
    start: u64,
    known_total: Option<u64>,
    fallback_guard: Option<&AtomicBool>,
    cancel: Option<&AtomicBool>,
    extra_cancel: Option<&AtomicBool>,
) -> io::Result<(ChunkData, Option<reqwest::blocking::Response>)> {
    let is_cancelled = || {
        cancel.is_some_and(|c| c.load(Ordering::Acquire))
            || extra_cancel.is_some_and(|c| c.load(Ordering::Acquire))
    };
    let mut last_error = None;
    for attempt in 0..3 {
        if is_cancelled() {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "загрузка фрагмента отменена",
            ));
        }
        match fetch_chunk_once(
            client,
            url,
            headers,
            range_supported,
            start,
            known_total,
            fallback_guard,
            cancel,
            extra_cancel,
        ) {
            Ok(data) => return Ok(data),
            Err(error) => {
                // Постоянные ошибки (401/403/404/410, Unsupported) не ретраим,
                // а вот транзиентный обрыв чанка (`UnexpectedEof`) и `429` ретраим с паузой.
                let no_retry = is_permanent_chunk_error(&error)
                    || error.kind() == io::ErrorKind::InvalidInput
                    || error.kind() == io::ErrorKind::Interrupted;
                if no_retry {
                    return Err(error);
                }
                let backoff_ms = if error.kind() == io::ErrorKind::WouldBlock {
                    500 * (attempt + 1)
                } else {
                    200 * (attempt + 1)
                };
                last_error = Some(error);
                if attempt < 2 {
                    for _ in 0..(backoff_ms / 25).max(1) {
                        if is_cancelled() {
                            return Err(io::Error::new(
                                io::ErrorKind::Interrupted,
                                "загрузка фрагмента отменена",
                            ));
                        }
                        thread::sleep(Duration::from_millis(25));
                    }
                }
            }
        }
    }
    Err(last_error.unwrap_or_else(|| io::Error::other("источник не ответил")))
}

/// Быстрая синхронная проверка схемы/хоста/литерального IP до отправки запроса.
/// Фактический DNS-резолв и проверка всех возвращённых IP выполняются один раз при открытии
/// нового TCP-соединения через `PublicOnlyDnsResolver`, сохраняя HTTP/2 и TLS keep-alive пул.
fn validate_stream_url_syntax(url: &url::Url, allow_debug_local: bool) -> io::Result<()> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "запрещённая схема аудиопотока",
        ));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "URL аудиопотока не должен содержать учётные данные",
        ));
    }
    let Some(host) = url.host_str() else {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "отсутствует хост аудиопотока",
        ));
    };
    let lower = host.trim_end_matches('.').to_ascii_lowercase();
    if lower.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "пустой хост аудиопотока",
        ));
    }
    if !allow_debug_local
        && (lower == "localhost"
            || lower.ends_with(".localhost")
            || lower.ends_with(".local")
            || lower.ends_with(".internal")
            || lower.ends_with(".arpa"))
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "подключение к локальному или внутреннему хосту запрещено",
        ));
    }
    let clean = lower.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = clean.parse::<std::net::IpAddr>() {
        if crate::config::is_forbidden_ip(ip, allow_debug_local) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "подключение к приватному IP запрещено",
            ));
        }
    }
    Ok(())
}

fn send_blocking_get_safe_redirects(
    client: &Client,
    raw_url: &str,
    headers: &HeaderMap,
    range_value: Option<String>,
) -> io::Result<reqwest::blocking::Response> {
    let mut current = url::Url::parse(raw_url).map_err(io_error)?;
    let initial_origin = (
        current.scheme().to_string(),
        current.host_str().unwrap_or_default().to_ascii_lowercase(),
        current.port_or_known_default(),
    );
    let mut same_origin = true;

    for _ in 0..=3 {
        let allow_debug_local = cfg!(any(test, debug_assertions))
            && current.scheme() == "http"
            && matches!(
                current.host_str(),
                Some("127.0.0.1" | "localhost" | "[::1]" | "::1")
            );
        validate_stream_url_syntax(&current, allow_debug_local)?;

        let mut filtered = HeaderMap::new();
        for (name, val) in headers.iter() {
            if !same_origin && crate::http_util::is_sensitive_header_name(name.as_str()) {
                continue;
            }
            filtered.append(name.clone(), val.clone());
        }
        if !filtered.contains_key(USER_AGENT) {
            filtered.insert(USER_AGENT, HeaderValue::from_static(BROWSER_UA));
        }

        let mut req = client.get(current.clone()).headers(filtered);
        if let Some(ref r) = range_value {
            // Таймаут 25с ставим на ограниченный Range-чанк,
            // чтобы быстрые ретраи срабатывали при зависании CDN.
            req = req
                .timeout(Duration::from_secs(25))
                .header(RANGE, r.clone());
        } else {
            // Для non-range 200 OK потоков ставим верхний потолок 600с, чтобы
            // «вечный» half-open сокет не мог навсегда подвесить воркер (плюс tcp_keepalive(30s) + cancel).
            req = req.timeout(Duration::from_secs(600));
        }
        let resp = req.send().map_err(reqwest_to_io_error)?;
        if resp.status().is_redirection() {
            let loc = resp
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| io::Error::other("пустой Location в редиректе потока"))?;
            let next = current.join(loc).map_err(io_error)?;
            let next_origin = (
                next.scheme().to_string(),
                next.host_str().unwrap_or_default().to_ascii_lowercase(),
                next.port_or_known_default(),
            );
            if next_origin != initial_origin {
                same_origin = false;
            }
            current = next;
            continue;
        }
        return Ok(resp);
    }
    Err(io::Error::other("превышено число редиректов аудиопотока"))
}

#[allow(clippy::too_many_arguments)]
fn fetch_chunk_once(
    client: &Client,
    url: &str,
    headers: &HeaderMap,
    range_supported: bool,
    start: u64,
    known_total: Option<u64>,
    fallback_guard: Option<&AtomicBool>,
    cancel: Option<&AtomicBool>,
    extra_cancel: Option<&AtomicBool>,
) -> io::Result<(ChunkData, Option<reqwest::blocking::Response>)> {
    if cancel.is_some_and(|c| c.load(Ordering::Acquire))
        || extra_cancel.is_some_and(|c| c.load(Ordering::Acquire))
    {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "загрузка фрагмента отменена",
        ));
    }
    if let Some(total) = known_total
        && start >= total
    {
        return Ok((
            ChunkData {
                start,
                bytes: Vec::new(),
                length: Some(total),
                range_supported,
            },
            None,
        ));
    }
    if !range_supported && start > 0 {
        let can_try = fallback_guard.is_some_and(|g| !g.swap(true, Ordering::AcqRel));
        if can_try {
            return fetch_without_range(client, url, headers, start, cancel, extra_cancel);
        }
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            super::AudioError::new(
                super::AudioErrorKind::StreamRangeUnsupported,
                "источник не поддерживает HTTP Range",
            ),
        ));
    }
    let raw_end = start.saturating_add(HTTP_CHUNK_BYTES as u64 - 1);
    let end = match known_total {
        Some(total) if total > 0 => raw_end.min(total - 1),
        _ => raw_end,
    };
    let clamped_span = usize::try_from(end.saturating_sub(start).saturating_add(1))
        .unwrap_or(HTTP_CHUNK_BYTES)
        .min(HTTP_CHUNK_BYTES);
    crate::dlog!("[http] fetch range {start}-{end} (chunk={clamped_span})");
    let range_val = if range_supported {
        Some(format!("bytes={start}-{end}"))
    } else {
        None
    };
    let response = send_blocking_get_safe_redirects(client, url, headers, range_val)?;
    let status = response.status();
    // YouTube CDN блокирует range-запросы на поздние чанки (403).
    // Пробуем без Range максимум один раз на трек и дочитываем открытый поток последовательно.
    if status == StatusCode::FORBIDDEN && start > 0 {
        drop(response);
        let can_try = fallback_guard.is_some_and(|g| !g.swap(true, Ordering::AcqRel));
        if !can_try {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                super::AudioError::new(
                    super::AudioErrorKind::StreamAuthExpired,
                    "повторный fallback без HTTP Range запрещён",
                ),
            ));
        }
        return fetch_without_range(client, url, headers, start, cancel, extra_cancel);
    }
    if status == StatusCode::RANGE_NOT_SATISFIABLE {
        let total = dlina_iz_range(response.headers()).or(known_total);
        if let Some(total) = total
            && start >= total
        {
            return Ok((
                ChunkData {
                    start,
                    bytes: Vec::new(),
                    length: Some(total),
                    range_supported: true,
                },
                None,
            ));
        }
    }
    if !status.is_success() {
        return Err(http_status_error(status));
    }
    let resp_headers = response.headers().clone();
    let partial = status == StatusCode::PARTIAL_CONTENT;
    if start > 0 && !partial {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            super::AudioError::new(
                super::AudioErrorKind::StreamRangeUnsupported,
                "сервер игнорирует HTTP Range",
            ),
        ));
    }
    let (parsed_range, parsed_cr_span) = if partial {
        let has_cr = resp_headers.contains_key(CONTENT_RANGE);
        let parsed = parse_content_range(&resp_headers);
        if has_cr {
            let Some((cr_start, cr_end, cr_total)) = parsed else {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    super::AudioError::new(
                        super::AudioErrorKind::StreamRangeUnsupported,
                        "некорректный заголовок Content-Range в 206-ответе",
                    ),
                ));
            };
            if cr_start != start || cr_end < cr_start {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    super::AudioError::new(
                        super::AudioErrorKind::StreamRangeUnsupported,
                        format!(
                            "сервер вернул несовпадающий Content-Range ({cr_start}-{cr_end}, ожидалось {start})"
                        ),
                    ),
                ));
            }
            let span = cr_end.saturating_sub(cr_start).saturating_add(1);
            (cr_total, usize::try_from(span).ok())
        } else if start > 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                super::AudioError::new(
                    super::AudioErrorKind::StreamRangeUnsupported,
                    "206-ответ без Content-Range для смещения > 0",
                ),
            ));
        } else {
            (None, None)
        }
    } else {
        (None, None)
    };
    let resp_content_len = resp_headers
        .get(CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|&n| n > 0);
    let length = if partial {
        parsed_range.or(known_total)
    } else if start == 0 {
        resp_content_len.or(known_total)
    } else {
        known_total
    };
    let expected_chunk_bytes: Option<usize> = if partial {
        let by_cl = resp_content_len.and_then(|n| usize::try_from(n).ok());
        let by_total = length
            .and_then(|tot| tot.checked_sub(start))
            .map(|rem| rem.min(HTTP_CHUNK_BYTES as u64) as usize);
        by_cl.or(parsed_cr_span).or(by_total)
    } else {
        resp_content_len.map(|n| n.min(HTTP_CHUNK_BYTES as u64) as usize)
    };
    let read_cap = if partial {
        clamped_span
    } else {
        HTTP_CHUNK_BYTES
    };
    let mut response = response;
    let mut chunk = Vec::with_capacity(read_cap);
    response
        .by_ref()
        .take(read_cap as u64)
        .read_to_end(&mut chunk)?;
    if let Some(expected) = expected_chunk_bytes {
        let min_expected = expected.min(read_cap);
        if chunk.len() < min_expected {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                super::AudioError::new(
                    super::AudioErrorKind::StreamTruncated,
                    format!(
                        "усечённый чанк на позиции {start}: получено {} из {min_expected} байт",
                        chunk.len()
                    ),
                ),
            ));
        }
    }
    let eof = chunk.len() < read_cap
        || length.is_some_and(|tot| start.saturating_add(chunk.len() as u64) >= tot);
    let remaining_stream = if start == 0 && !partial && !eof {
        Some(response)
    } else {
        None
    };
    let final_length = if !partial && eof {
        length.or(Some(chunk.len() as u64))
    } else {
        length
    };
    Ok((
        ChunkData {
            start,
            bytes: chunk,
            length: final_length,
            range_supported: partial,
        },
        remaining_stream,
    ))
}

/// Range-запрос отклонён: качаем файл без Range (однократно) и отдаём оставшийся открытый поток.
fn fetch_without_range(
    client: &Client,
    url: &str,
    headers: &HeaderMap,
    start: u64,
    cancel: Option<&AtomicBool>,
    extra_cancel: Option<&AtomicBool>,
) -> io::Result<(ChunkData, Option<reqwest::blocking::Response>)> {
    if start > MAX_FALLBACK_SKIP_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            super::AudioError::new(
                super::AudioErrorKind::StreamRangeUnsupported,
                "слишком большое смещение без поддержки HTTP Range",
            ),
        ));
    }
    let response = send_blocking_get_safe_redirects(client, url, headers, None)?;
    let status = response.status();
    if !status.is_success() {
        return Err(http_status_error(status));
    }
    let resp_headers = response.headers().clone();
    let length = dlina_iz_range(&resp_headers).or_else(|| {
        resp_headers
            .get(CONTENT_LENGTH)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse().ok())
    });
    let partial = status == StatusCode::PARTIAL_CONTENT;
    let skip = if partial { 0 } else { start };
    let mut response = response;
    if skip > 0 {
        let mut remaining = skip;
        let mut discard_buf = [0u8; 64 * 1024];
        while remaining > 0 {
            if cancel.is_some_and(|c| c.load(Ordering::Acquire))
                || extra_cancel.is_some_and(|c| c.load(Ordering::Acquire))
            {
                return Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "загрузка фрагмента отменена",
                ));
            }
            let want = (remaining as usize).min(discard_buf.len());
            let read_n = response.read(&mut discard_buf[..want])?;
            if read_n == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    super::AudioError::new(
                        super::AudioErrorKind::StreamTruncated,
                        format!("стрим обрезан сервером на позиции {start}"),
                    ),
                ));
            }
            remaining -= read_n as u64;
        }
    }
    let mut chunk = Vec::with_capacity(HTTP_CHUNK_BYTES);
    response
        .by_ref()
        .take(HTTP_CHUNK_BYTES as u64)
        .read_to_end(&mut chunk)?;
    if chunk.is_empty() && length.is_none_or(|len| start < len) {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            super::AudioError::new(
                super::AudioErrorKind::StreamTruncated,
                format!("стрим обрезан сервером на позиции {start}"),
            ),
        ));
    }
    let eof = chunk.len() < HTTP_CHUNK_BYTES;
    let remaining_stream = if !eof { Some(response) } else { None };
    let final_length = if eof {
        length.or(Some(start.saturating_add(chunk.len() as u64)))
    } else {
        length
    };
    Ok((
        ChunkData {
            start,
            bytes: chunk,
            length: final_length,
            range_supported: false,
        },
        remaining_stream,
    ))
}

impl Read for HttpRangeSource {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        if self.buffer.is_cancelled()
            || self
                .decoder_cancel
                .as_ref()
                .is_some_and(|c| c.load(Ordering::Acquire))
        {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "загрузка фрагмента отменена",
            ));
        }
        if output.is_empty() {
            return Ok(0);
        }
        let total_length = self.buffer.total_length();
        if total_length.is_some_and(|length| self.position >= length) {
            return Ok(0);
        }

        // 1. Проверяем, покрывает ли уже загруженный чанк (вкл. нестандартной длины после короткого 206) текущую позицию.
        let (chunk_start, chunk) = if let Some(hit) = self.buffer.find_covering_chunk(self.position)
        {
            hit
        } else {
            let aligned_start = (self.position / HTTP_CHUNK_BYTES as u64) * HTTP_CHUNK_BYTES as u64;
            // Если по выровненному ключу уже лежит короткий 206-чанк, который не дотянул до `self.position`,
            // запрашиваем следующий диапазон строго начиная с `self.position` (без ложного EOF!).
            let fetch_start = if self.buffer.has_short_chunk_ending_before(aligned_start, self.position) {
                self.position
            } else {
                aligned_start
            };
            self.buffer
                .ensure_chunk_foreground_with_cancel(fetch_start, self.decoder_cancel.as_deref())?
        };

        let offset = (self.position - chunk_start) as usize;
        if offset >= chunk.len() {
            let fresh_total = self.buffer.total_length();
            if fresh_total.is_some_and(|len| self.position >= len) || chunk.is_empty() {
                return Ok(0);
            }
            // Короткий валидный 206-ответ (< 512 KiB) при `self.position < total`: докачиваем с `self.position`.
            let next_start = self.position;
            let (next_chunk_start, next_chunk) = self
                .buffer
                .ensure_chunk_foreground_with_cancel(next_start, self.decoder_cancel.as_deref())?;
            let next_offset = (self.position.saturating_sub(next_chunk_start)) as usize;
            if next_offset >= next_chunk.len() {
                return Ok(0);
            }
            let count = output.len().min(next_chunk.len() - next_offset);
            output[..count].copy_from_slice(&next_chunk[next_offset..next_offset + count]);
            self.position += count as u64;
            self.buffer.set_playback_offset(self.position);
            return Ok(count);
        }

        let count = output.len().min(chunk.len() - offset);
        output[..count].copy_from_slice(&chunk[offset..offset + count]);
        self.position += count as u64;
        self.buffer.set_playback_offset(self.position);

        Ok(count)
    }
}

impl Seek for HttpRangeSource {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let total_length = self.buffer.total_length();
        let target = match from {
            SeekFrom::Start(position) => position as i128,
            SeekFrom::Current(offset) => self.position as i128 + offset as i128,
            SeekFrom::End(offset) => {
                total_length
                    .ok_or_else(|| io::Error::new(io::ErrorKind::Unsupported, "длина неизвестна"))?
                    as i128
                    + offset as i128
            }
        };
        if target < 0 || target > u64::MAX as i128 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "позиция вне источника",
            ));
        }
        let target = target as u64;
        let range_supported = self.buffer.range_supported.load(Ordering::Acquire);
        if !range_supported && !self.buffer.is_fully_buffered() && target != self.position {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                super::AudioError::new(
                    super::AudioErrorKind::StreamRangeUnsupported,
                    "источник не поддерживает HTTP Range",
                ),
            ));
        }
        self.position = target;
        // НЕ двигаем `buffer.playback_offset` внутри `Seek::seek`, чтобы пробные прыжки
        // Symphonia (например, в конец MP3 ради ID3v1-тега) не сбивали окно preloader'а.
        // Реальный `playback_offset` обновляется в `Read::read` и явном `AudioEngine::seek_to`.
        Ok(target)
    }
}

impl MediaSource for HttpRangeSource {
    fn is_seekable(&self) -> bool {
        self.buffer.range_supported.load(Ordering::Acquire) || self.buffer.is_fully_buffered()
    }

    fn byte_len(&self) -> Option<u64> {
        self.buffer.total_length()
    }
}

fn normalize_headers(headers: &BTreeMap<String, String>) -> Result<HeaderMap> {
    let mut parsed = HeaderMap::new();
    for (name, value) in headers {
        parsed.insert(
            HeaderName::from_bytes(name.as_bytes()).context("неверное имя HTTP-заголовка")?,
            HeaderValue::from_str(value).context("неверное значение HTTP-заголовка")?,
        );
    }
    Ok(parsed)
}

fn parse_content_range(headers: &HeaderMap) -> Option<(u64, u64, Option<u64>)> {
    let raw = headers.get(CONTENT_RANGE)?.to_str().ok()?.trim();
    let rest = raw
        .strip_prefix("bytes ")
        .or_else(|| raw.strip_prefix("BYTES "))?
        .trim();
    let (range_part, total_part) = rest.rsplit_once('/')?;
    let total_str = total_part.trim();
    let total = if total_str == "*" {
        None
    } else {
        let parsed: u64 = total_str.parse().ok()?;
        if parsed == 0 {
            return None;
        }
        Some(parsed)
    };
    let (start_s, end_s) = range_part.trim().split_once('-')?;
    let start: u64 = start_s.trim().parse().ok()?;
    let end: u64 = end_s.trim().parse().ok()?;
    if start > end {
        return None;
    }
    if let Some(tot) = total
        && end >= tot
    {
        return None;
    }
    Some((start, end, total))
}

pub(super) fn dlina_iz_range(headers: &HeaderMap) -> Option<u64> {
    let raw = headers.get(CONTENT_RANGE)?.to_str().ok()?.trim();
    let rest = raw
        .strip_prefix("bytes ")
        .or_else(|| raw.strip_prefix("BYTES "))?
        .trim();
    let (range_part, total_part) = rest.rsplit_once('/')?;
    let total_str = total_part.trim();
    if total_str == "*" {
        return None;
    }
    let total: u64 = total_str.parse().ok()?;
    if total == 0 {
        return None;
    }
    if range_part.trim() != "*" {
        let (start_s, end_s) = range_part.trim().split_once('-')?;
        let start: u64 = start_s.trim().parse().ok()?;
        let end: u64 = end_s.trim().parse().ok()?;
        if start > end || end >= total {
            return None;
        }
    }
    Some(total)
}

fn reqwest_to_io_error(error: reqwest::Error) -> io::Error {
    if error.is_timeout() {
        io::Error::new(io::ErrorKind::TimedOut, error)
    } else {
        io::Error::other(error)
    }
}

fn io_error(error: impl std::fmt::Display) -> io::Error {
    io::Error::other(error.to_string())
}

#[cfg(test)]
mod c3_tests {
    use super::*;

    #[test]
    fn c3_dlina_iz_range_validates_bounds_and_wildcard() {
        let mut h = HeaderMap::new();
        h.insert(CONTENT_RANGE, HeaderValue::from_static("bytes 0-511/1024"));
        assert_eq!(dlina_iz_range(&h), Some(1024));

        h.insert(CONTENT_RANGE, HeaderValue::from_static("bytes */2048"));
        assert_eq!(dlina_iz_range(&h), Some(2048));

        // Wildcard total, zero total, inverted start>end, end>=total must all be rejected.
        for bad in [
            "bytes 0-511/*",
            "bytes 0-0/0",
            "bytes 512-100/1024",
            "bytes 0-1024/1024",
            "items 0-511/1024",
        ] {
            h.insert(CONTENT_RANGE, HeaderValue::from_static(bad));
            assert_eq!(dlina_iz_range(&h), None, "must reject Content-Range: {bad}");
        }
    }

    #[test]
    fn c3_select_next_missing_chunk_fills_short_206_gap() {
        let total_len = HTTP_CHUNK_BYTES as u64 * 2;
        let buffer = SharedTrackBuffer::new_deferred_with_length(
            "https://example.com/audio.mp3",
            &BTreeMap::new(),
            true,
            Some(total_len),
        )
        .unwrap();
        // Сервер отдал короткий 206 чанк на 128 КиБ вместо полных 512 КиБ.
        let short_len = 128 * 1024usize;
        buffer.apply_chunk(0, vec![0u8; short_len], Some(total_len), true);
        assert_eq!(
            select_next_missing_chunk(&buffer, total_len),
            PreloadNext::Fetch(short_len as u64),
            "preloader must fill the exact gap left by a short 206 response"
        );
    }

    #[test]
    fn d2_covering_chunk_and_authoritative_total_length_update() {
        let buffer = Arc::new(
            SharedTrackBuffer::new_deferred_with_length(
                "https://example.com/audio.mp3",
                &BTreeMap::new(),
                true,
                Some(1000),
            )
            .unwrap(),
        );
        // Авторитетный Content-Range total обязан обновить неточную мета-длину 1000.
        buffer.apply_chunk(0, vec![0xAAu8; 256], Some(2 * 1024 * 1024), true);
        assert_eq!(buffer.total_length(), Some(2 * 1024 * 1024));

        // Невыровненный чанк [100..600): ensure_chunk_foreground_with_cancel(250) обязан
        // найти его через find_covering_chunk мгновенно, без 15с зависания.
        buffer.apply_chunk(100, vec![0xBBu8; 500], Some(2 * 1024 * 1024), false);
        let (chunk_start, data) = buffer
            .ensure_chunk_foreground_with_cancel(250, None)
            .expect("covering unaligned chunk must be returned immediately");
        assert!(chunk_start <= 250 && chunk_start + data.len() as u64 > 250);
    }
}
