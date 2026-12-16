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

    pub(crate) fn set_playback_offset(&self, offset: u64) {
        self.playback_offset.store(offset, Ordering::Release);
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
        if let Some(len) = length {
            let mut total_len = self.total_length.lock().unwrap_or_else(|p| p.into_inner());
            if total_len.is_none() {
                *total_len = Some(len);
            }
        }
        self.range_supported.store(range_supported, Ordering::Release);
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

    pub(crate) fn ensure_chunk_foreground(
        self: &Arc<Self>,
        start: u64,
    ) -> io::Result<Arc<Vec<u8>>> {
        if let Some(chunk) = self.get_chunk(start) {
            return Ok(chunk);
        }
        let blocked_from = self.blocked_from.load(Ordering::Acquire);
        if start >= blocked_from {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "источник отклонил загрузку этого фрагмента (HTTP 403/404)",
            ));
        }

        // Если чанк прямо сейчас загружается фоновым preloader'ом или открытым 200 OK стримом — ждём результат.
        {
            let mut in_flight = self.in_flight.lock().unwrap_or_else(|p| p.into_inner());
            let start_wait = std::time::Instant::now();
            while in_flight.contains(&start) || self.non_range_stream_active.load(Ordering::Acquire)
            {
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
                if self
                    .chunks
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .contains_key(&start)
                    || start >= self.blocked_from.load(Ordering::Acquire)
                {
                    break;
                }
            }
            if let Some(chunk) = self.get_chunk(start) {
                return Ok(chunk);
            }
            if start >= self.blocked_from.load(Ordering::Acquire) {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "источник отклонил загрузку этого фрагмента (HTTP 403/404)",
                ));
            }
            if !self.range_supported.load(Ordering::Acquire)
                && start > 0
                && self.non_range_fallback_attempted.load(Ordering::Acquire)
            {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "источник не поддерживает HTTP Range",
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
        );

        match result {
            Ok((chunk_data, remaining_stream)) => {
                let chunk_len = chunk_data.bytes.len() as u64;
                let total_len = chunk_data.length;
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
                self.get_chunk(start)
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
    let _ = thread::Builder::new()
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
                    if buf.blocked_from.load(Ordering::Acquire) <= pos {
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
                if eof_reached
                    && let Some(tot) = total_len
                    && pos.saturating_add(read_len) < tot
                {
                    crate::dlog!(
                        "[non-range] поток оборван раньше Content-Length ({} < {tot})",
                        pos.saturating_add(read_len)
                    );
                    break;
                }
                let Some(buf) = weak.upgrade() else {
                    break;
                };
                let effective_len = if eof_reached {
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
                if eof_reached {
                    break;
                }
            }
        });
}

pub(crate) fn spawn_preloader(
    buffer: Arc<SharedTrackBuffer>,
    cancel: Arc<AtomicBool>,
) -> JoinHandle<()> {
    thread::Builder::new()
        .name("vessel-preloader".to_string())
        .spawn(move || {
            run_preloader(buffer, cancel);
        })
        .expect("spawn vessel-preloader thread")
}

fn run_preloader(buffer: Arc<SharedTrackBuffer>, cancel: Arc<AtomicBool>) {
    crate::dlog!("[preload] background preloader started");

    let mut consecutive_errors = 0;
    while !cancel.load(Ordering::Acquire) {
        let target_start = match buffer.total_length() {
            Some(len) if len > 0 => {
                if !buffer.range_supported.load(Ordering::Acquire) {
                    crate::dlog!("[preload] range unsupported, stopping preloader");
                    break;
                }
                let Some(next_chunk) = select_next_missing_chunk(&buffer, len) else {
                    crate::dlog!("[preload] track fully preloaded ({len} bytes)");
                    break;
                };
                next_chunk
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
                    .contains_key(&target_start)
            {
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
                let err_str = err.to_string();
                let permanent = is_permanent_chunk_error(&err)
                    || err_str.contains("403")
                    || err_str.contains("404");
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
                thread::sleep(Duration::from_millis(300));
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

fn select_next_missing_chunk(buffer: &SharedTrackBuffer, total_length: u64) -> Option<u64> {
    // Единый порядок захвата мьютексов (in_flight -> chunks), как в ensure_chunk_foreground и run_preloader,
    // чтобы исключить ABBA deadlock.
    let in_flight = buffer.in_flight.lock().unwrap_or_else(|p| p.into_inner());
    let chunks = buffer.chunks.lock().unwrap_or_else(|p| p.into_inner());

    let is_missing = |start: u64| -> bool {
        !chunks.contains_key(&start) && !in_flight.contains(&start)
    };

    let playback_offset = buffer.playback_offset.load(Ordering::Acquire);
    let current_chunk_start =
        (playback_offset / HTTP_CHUNK_BYTES as u64) * HTTP_CHUNK_BYTES as u64;

    // 1. Приоритетный поиск вперед от текущей позиции воспроизведения до конца файла
    let mut pos = current_chunk_start;
    while pos < total_length {
        if is_missing(pos) {
            return Some(pos);
        }
        pos = pos.saturating_add(HTTP_CHUNK_BYTES as u64);
    }

    // 2. Поиск от начала файла до текущей позиции воспроизведения
    let mut pos = 0u64;
    while pos < current_chunk_start && pos < total_length {
        if is_missing(pos) {
            return Some(pos);
        }
        pos = pos.saturating_add(HTTP_CHUNK_BYTES as u64);
    }

    None
}

pub(crate) struct HttpRangeSource {
    buffer: Arc<SharedTrackBuffer>,
    position: u64,
}

impl HttpRangeSource {
    pub(crate) fn open(
        url: &str,
        headers: &BTreeMap<String, String>,
        prefer_range: bool,
    ) -> Result<Self> {
        let buffer = SharedTrackBuffer::new(url, headers, prefer_range)?;
        let cancel = Arc::new(AtomicBool::new(false));
        let _ = spawn_preloader(Arc::clone(&buffer), cancel);
        Ok(Self::from_shared_buffer(buffer))
    }

    pub(crate) fn from_shared_buffer(buffer: Arc<SharedTrackBuffer>) -> Self {
        Self {
            buffer,
            position: 0,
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
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
            io::Error::new(io::ErrorKind::PermissionDenied, msg)
        }
        StatusCode::NOT_FOUND | StatusCode::GONE => io::Error::new(io::ErrorKind::NotFound, msg),
        StatusCode::TOO_MANY_REQUESTS => io::Error::new(io::ErrorKind::WouldBlock, msg),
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
) -> io::Result<(ChunkData, Option<reqwest::blocking::Response>)> {
    let mut last_error = None;
    for attempt in 0..3 {
        match fetch_chunk_once(
            client,
            url,
            headers,
            range_supported,
            start,
            known_total,
            fallback_guard,
        ) {
            Ok(data) => return Ok(data),
            Err(error) => {
                // Постоянные ошибки (401/403/404/410, Unsupported) не ретраим,
                // а вот транзиентный обрыв чанка (`UnexpectedEof`) и `429` ретраим с паузой.
                let no_retry = is_permanent_chunk_error(&error)
                    || error.kind() == io::ErrorKind::InvalidInput;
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
                    thread::sleep(Duration::from_millis(backoff_ms));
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
            // Таймаут 25с ставим только на ограниченный Range-чанк,
            // чтобы не убивать длинный открытый 200 OK поток через 30 секунд.
            req = req
                .timeout(Duration::from_secs(25))
                .header(RANGE, r.clone());
        }
        let resp = req.send().map_err(io_error)?;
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

fn fetch_chunk_once(
    client: &Client,
    url: &str,
    headers: &HeaderMap,
    range_supported: bool,
    start: u64,
    known_total: Option<u64>,
    fallback_guard: Option<&AtomicBool>,
) -> io::Result<(ChunkData, Option<reqwest::blocking::Response>)> {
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
            return fetch_without_range(client, url, headers, start);
        }
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "источник не поддерживает HTTP Range",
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
                "повторный fallback без HTTP Range запрещён",
            ));
        }
        return fetch_without_range(client, url, headers, start);
    }
    if status == StatusCode::RANGE_NOT_SATISFIABLE
        && let Some(total) = known_total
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
    if !status.is_success() {
        return Err(http_status_error(status));
    }
    let resp_headers = response.headers().clone();
    let partial = status == StatusCode::PARTIAL_CONTENT;
    if start > 0 && !partial {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "сервер игнорирует HTTP Range",
        ));
    }
    let length = dlina_iz_range(&resp_headers)
        .or(known_total)
        .or_else(|| {
            if start == 0 && !partial {
                resp_headers
                    .get(CONTENT_LENGTH)
                    .and_then(|value| value.to_str().ok())
                    .and_then(|value| value.parse().ok())
            } else {
                None
            }
        });
    let resp_content_len = resp_headers
        .get(CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok());
    let expected_chunk_bytes: Option<usize> = if partial {
        let by_cl = resp_content_len.and_then(|n| usize::try_from(n).ok());
        let by_total = length
            .and_then(|tot| tot.checked_sub(start))
            .map(|rem| rem.min(HTTP_CHUNK_BYTES as u64) as usize);
        by_cl.or(by_total)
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
        .read_to_end(&mut chunk)
        .map_err(io_error)?;
    if let Some(expected) = expected_chunk_bytes
        && expected <= read_cap
        && chunk.len() < expected
    {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            format!(
                "усечённый чанк на позиции {start}: получено {} из {expected} байт",
                chunk.len()
            ),
        ));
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
) -> io::Result<(ChunkData, Option<reqwest::blocking::Response>)> {
    if start > MAX_FALLBACK_SKIP_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "слишком большое смещение без поддержки HTTP Range",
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
        let skipped = io::copy(&mut response.by_ref().take(skip), &mut io::sink())
            .map_err(io_error)?;
        if skipped < skip {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                format!("стрим обрезан сервером на позиции {start}"),
            ));
        }
    }
    let mut chunk = Vec::with_capacity(HTTP_CHUNK_BYTES);
    response
        .by_ref()
        .take(HTTP_CHUNK_BYTES as u64)
        .read_to_end(&mut chunk)
        .map_err(io_error)?;
    if chunk.is_empty() && length.is_none_or(|len| start < len) {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            format!("стрим обрезан сервером на позиции {start}"),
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
        if output.is_empty() {
            return Ok(0);
        }
        let total_length = self.buffer.total_length();
        if total_length.is_some_and(|length| self.position >= length) {
            return Ok(0);
        }

        let chunk_start = (self.position / HTTP_CHUNK_BYTES as u64) * HTTP_CHUNK_BYTES as u64;
        let chunk = self.buffer.ensure_chunk_foreground(chunk_start)?;

        let offset = (self.position - chunk_start) as usize;
        if offset >= chunk.len() {
            if total_length.is_some_and(|len| self.position >= len)
                || chunk.len() < HTTP_CHUNK_BYTES
            {
                return Ok(0);
            }
            let next_start = chunk_start.saturating_add(HTTP_CHUNK_BYTES as u64);
            let next_chunk = self.buffer.ensure_chunk_foreground(next_start)?;
            let next_offset = (self.position - next_start) as usize;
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
                "источник не поддерживает HTTP Range",
            ));
        }
        self.position = target;
        self.buffer.set_playback_offset(target);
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

pub(super) fn dlina_iz_range(headers: &HeaderMap) -> Option<u64> {
    headers
        .get(CONTENT_RANGE)?
        .to_str()
        .ok()?
        .rsplit_once('/')?
        .1
        .parse()
        .ok()
}

fn io_error(error: impl std::fmt::Display) -> io::Error {
    io::Error::other(error.to_string())
}
