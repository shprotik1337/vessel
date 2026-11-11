use std::{
    collections::BTreeMap,
    io::{self, Read, Seek, SeekFrom},
    sync::{
        Arc, RwLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use anyhow::{Context, Result};
use reqwest::{
    StatusCode,
    blocking::Client,
    header::{CONTENT_LENGTH, CONTENT_RANGE, HeaderMap, HeaderName, HeaderValue, RANGE},
};
use symphonia::core::io::MediaSource;

pub(crate) const HTTP_CHUNK_BYTES: usize = 512 * 1024; // 512KB — безопасный размер range-чанка (модель Kopuz)
// UA по умолчанию, если источник не задал свой собственный
const BROWSER_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:140.0) Gecko/20100101 Firefox/140.0";

struct ChunkData {
    start: u64,
    bytes: Vec<u8>,
    length: Option<u64>,
    range_supported: bool,
}

pub(crate) struct HttpRangeSource {
    client: Client,
    url: String,
    headers: HeaderMap,
    position: u64,
    length: Arc<AtomicU64>,
    range_supported: Arc<AtomicBool>,
    /// Умный кэш чанков в оперативной памяти (устраняет пролаги при перемотке и повторном прослушивании)
    chunks: Arc<RwLock<BTreeMap<u64, Vec<u8>>>>,
    abort_preload: Arc<AtomicBool>,
    _preload_worker: Option<JoinHandle<()>>,
}

impl HttpRangeSource {
    pub(crate) fn open(
        url: &str,
        headers: &BTreeMap<String, String>,
        prefer_range: bool,
    ) -> Result<Self> {
        let ua = headers
            .get("User-Agent")
            .or_else(|| headers.get("user-agent"))
            .map(|s| s.as_str())
            .unwrap_or(BROWSER_UA);

        let client = Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .user_agent(ua)
            .danger_accept_invalid_certs(true)
            .build()?;
        let headers = normalize_headers(headers)?;

        // Загружаем первый чанк (0..512KB) синхронно для мгновенного старта декодера (<150ms)
        let first_chunk = fetch_chunk_bytes(&client, url, &headers, prefer_range, 0)?;
        let chunk_len = first_chunk.bytes.len();
        let is_eof = chunk_len < HTTP_CHUNK_BYTES;
        let total_len = first_chunk.length.unwrap_or(0);
        let range_supported = first_chunk.range_supported;

        let mut initial_chunks = BTreeMap::new();
        initial_chunks.insert(0, first_chunk.bytes);

        let chunks = Arc::new(RwLock::new(initial_chunks));
        let length = Arc::new(AtomicU64::new(total_len));
        let range_supported_arc = Arc::new(AtomicBool::new(range_supported));
        let abort_preload = Arc::new(AtomicBool::new(false));

        // Запускаем непрерывный фоновый загрузчик: скачивает все чанки подряд до конца трека в ОЗУ
        let preload_worker = if !is_eof {
            let bg_client = client.clone();
            let bg_url = url.to_string();
            let bg_headers = headers.clone();
            let bg_chunks = Arc::clone(&chunks);
            let bg_length = Arc::clone(&length);
            let bg_range = Arc::clone(&range_supported_arc);
            let bg_abort = Arc::clone(&abort_preload);

            thread::Builder::new()
                .name("vessel-http-preload".to_string())
                .spawn(move || {
                    let mut cursor = HTTP_CHUNK_BYTES as u64;
                    while !bg_abort.load(Ordering::Acquire) {
                        let total = bg_length.load(Ordering::Acquire);
                        if total > 0 && cursor >= total {
                            break; // Весь трек успешно в памяти
                        }

                        // Если чанк уже скачан (например, через ensure_chunk при перемотке)
                        if bg_chunks.read().unwrap().contains_key(&cursor) {
                            cursor += HTTP_CHUNK_BYTES as u64;
                            continue;
                        }

                        let range_ok = bg_range.load(Ordering::Acquire);
                        match fetch_chunk_bytes(&bg_client, &bg_url, &bg_headers, range_ok, cursor)
                        {
                            Ok(data) => {
                                let clen = data.bytes.len();
                                let eof = clen < HTTP_CHUNK_BYTES;
                                if let Some(len) = data.length {
                                    bg_length.store(len, Ordering::Release);
                                }
                                if data.range_supported {
                                    bg_range.store(true, Ordering::Release);
                                }
                                bg_chunks.write().unwrap().insert(cursor, data.bytes);

                                let cur_total = bg_length.load(Ordering::Acquire);
                                if eof || (cur_total > 0 && cursor + clen as u64 >= cur_total) {
                                    break; // Достигли конца файла
                                }
                                cursor += HTTP_CHUNK_BYTES as u64;
                            }
                            Err(err) => {
                                crate::dlog!(
                                    "[http-preload] фоновая загрузка остановлена на {cursor}: {err}"
                                );
                                break;
                            }
                        }
                    }
                })
                .ok()
        } else {
            None
        };

        Ok(Self {
            client,
            url: url.to_string(),
            headers,
            position: 0,
            length,
            range_supported: range_supported_arc,
            chunks,
            abort_preload,
            _preload_worker: preload_worker,
        })
    }

    fn apply_chunk(&mut self, chunk_data: ChunkData) {
        if self.length.load(Ordering::Acquire) == 0 && chunk_data.length.is_some() {
            self.length
                .store(chunk_data.length.unwrap(), Ordering::Release);
        }
        if chunk_data.range_supported {
            self.range_supported.store(true, Ordering::Release);
        }
        self.chunks
            .write()
            .unwrap()
            .insert(chunk_data.start, chunk_data.bytes);
    }

    fn ensure_chunk(&mut self, target_start: u64) -> io::Result<()> {
        if self.chunks.read().unwrap().contains_key(&target_start) {
            return Ok(());
        }

        // Если пользователь перемотал быстрее, чем фоновый поток успел дойти:
        // Скачиваем этот конкретный чанк прямо сейчас (занимает ~150 мс)
        let range_ok = self.range_supported.load(Ordering::Acquire);
        let chunk_data = fetch_chunk_bytes(
            &self.client,
            &self.url,
            &self.headers,
            range_ok,
            target_start,
        )?;

        self.apply_chunk(chunk_data);
        Ok(())
    }
}

impl Drop for HttpRangeSource {
    fn drop(&mut self) {
        self.abort_preload.store(true, Ordering::Release);
    }
}

fn fetch_chunk_bytes(
    client: &Client,
    url: &str,
    headers: &HeaderMap,
    range_supported: bool,
    start: u64,
) -> io::Result<ChunkData> {
    let mut last_error = None;
    for attempt in 0..3 {
        match fetch_chunk_once(client, url, headers, range_supported, start) {
            Ok(data) => return Ok(data),
            Err(error) => {
                last_error = Some(error);
                if attempt < 2 {
                    // Сеть прилегла на шконку, даём ей три шанса встать и не позориться 🫩
                    thread::sleep(Duration::from_millis(150 * (attempt + 1)));
                }
            }
        }
    }
    Err(last_error.unwrap_or_else(|| io::Error::other("источник не ответил")))
}

fn fetch_chunk_once(
    client: &Client,
    url: &str,
    headers: &HeaderMap,
    range_supported: bool,
    start: u64,
) -> io::Result<ChunkData> {
    let end = start.saturating_add(HTTP_CHUNK_BYTES as u64 - 1);
    crate::dlog!("[http] fetch range {start}-{end} (chunk={HTTP_CHUNK_BYTES})");
    let mut request = client.get(url).headers(headers.clone());
    if range_supported || start > 0 {
        request = request.header(RANGE, format!("bytes={start}-{end}"));
    }
    let response = request.send().map_err(io_error)?;
    let status = response.status();
    // YouTube CDN блокирует range-запросы на поздние чанки (403).
    // Тогда пробуем без Range — отдаст всё с начала, сдвигаемся на start.
    if status == StatusCode::FORBIDDEN && start > 0 {
        drop(response);
        return fetch_without_range(client, url, headers, start);
    }
    if !status.is_success() {
        return Err(io::Error::other(format!("источник вернул HTTP {status}")));
    }
    let resp_headers = response.headers().clone();
    let partial = status == StatusCode::PARTIAL_CONTENT;
    if start > 0 && !partial {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "сервер игнорирует HTTP Range",
        ));
    }
    let has_content_range = dlina_iz_range(&resp_headers).is_some();
    let length = dlina_iz_range(&resp_headers).or_else(|| {
        if start == 0 {
            resp_headers
                .get(CONTENT_LENGTH)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse().ok())
        } else {
            None
        }
    });
    let has_accept_ranges = resp_headers
        .get(reqwest::header::ACCEPT_RANGES)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|v| v.eq_ignore_ascii_case("bytes"));
    let range_ok = partial || has_accept_ranges || has_content_range || range_supported;

    let mut chunk = Vec::with_capacity(HTTP_CHUNK_BYTES);
    response
        .take(HTTP_CHUNK_BYTES as u64)
        .read_to_end(&mut chunk)
        .map_err(io_error)?;
    Ok(ChunkData {
        start,
        bytes: chunk,
        length,
        range_supported: range_ok,
    })
}

/// Range-запрос отклонён: качаем файл без Range и сдвигаемся на start.
fn fetch_without_range(
    client: &Client,
    url: &str,
    headers: &HeaderMap,
    start: u64,
) -> io::Result<ChunkData> {
    let request = client.get(url).headers(headers.clone());
    let response = request.send().map_err(io_error)?;
    let status = response.status();
    if !status.is_success() {
        return Err(io::Error::other(format!("источник вернул HTTP {status}")));
    }
    // Сколько байт отдать запросившему: если сервер вернул 200 (весь файл) —
    // пропускаем уже прочитанные start байт.
    let resp_headers = response.headers().clone();
    let length = dlina_iz_range(&resp_headers).or_else(|| {
        resp_headers
            .get(CONTENT_LENGTH)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse().ok())
    });
    let partial = status == StatusCode::PARTIAL_CONTENT;
    let skip = if partial { 0 } else { start };
    // Content-Length (200) или total из Content-Range (206) = полный размер файла.
    let mut chunk = Vec::with_capacity(HTTP_CHUNK_BYTES + skip as usize);
    response
        .take(HTTP_CHUNK_BYTES as u64 + skip)
        .read_to_end(&mut chunk)
        .map_err(io_error)?;
    let chunk = if (skip as usize) < chunk.len() {
        chunk.split_off(skip as usize)
    } else {
        Vec::new()
    };
    if chunk.is_empty() && length.is_none_or(|len| start < len) {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            format!("стрим обрезан сервером на позиции {start}"),
        ));
    }
    Ok(ChunkData {
        start,
        bytes: chunk,
        length,
        range_supported: false,
    })
}

impl Read for HttpRangeSource {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        let total_len = self.length.load(Ordering::Acquire);
        if output.is_empty() || (total_len > 0 && self.position >= total_len) {
            return Ok(0);
        }

        let chunk_start = (self.position / HTTP_CHUNK_BYTES as u64) * HTTP_CHUNK_BYTES as u64;

        if !self.chunks.read().unwrap().contains_key(&chunk_start) {
            self.ensure_chunk(chunk_start)?;
        }

        let chunks_lock = self.chunks.read().unwrap();
        let Some(chunk) = chunks_lock.get(&chunk_start) else {
            return Ok(0);
        };

        let offset = (self.position - chunk_start) as usize;
        if offset >= chunk.len() {
            // Текущий чанк прочитан до конца
            if (total_len > 0 && self.position >= total_len) || chunk.len() < HTTP_CHUNK_BYTES {
                return Ok(0);
            }
            drop(chunks_lock);

            // Переходим к следующему чанку
            let next_start = chunk_start + HTTP_CHUNK_BYTES as u64;
            if !self.chunks.read().unwrap().contains_key(&next_start) {
                self.ensure_chunk(next_start)?;
            }
            let chunks_lock = self.chunks.read().unwrap();
            let Some(next_chunk) = chunks_lock.get(&next_start) else {
                return Ok(0);
            };
            let offset = (self.position - next_start) as usize;
            if offset >= next_chunk.len() {
                return Ok(0);
            }
            let count = output.len().min(next_chunk.len() - offset);
            output[..count].copy_from_slice(&next_chunk[offset..offset + count]);
            self.position += count as u64;
            return Ok(count);
        }

        let count = output.len().min(chunk.len() - offset);
        output[..count].copy_from_slice(&chunk[offset..offset + count]);
        self.position += count as u64;

        Ok(count)
    }
}

impl Seek for HttpRangeSource {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let total_len = self.length.load(Ordering::Acquire);
        let target = match from {
            SeekFrom::Start(position) => position as i128,
            SeekFrom::Current(offset) => self.position as i128 + offset as i128,
            SeekFrom::End(offset) => {
                if total_len == 0 {
                    return Err(io::Error::new(
                        io::ErrorKind::Unsupported,
                        "длина неизвестна",
                    ));
                }
                total_len as i128 + offset as i128
            }
        };
        if target < 0 || target > u64::MAX as i128 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "позиция вне источника",
            ));
        }
        let target = target as u64;
        let range_supported = self.range_supported.load(Ordering::Acquire);
        if !range_supported && target != self.position {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "источник не поддерживает HTTP Range",
            ));
        }
        self.position = target;
        Ok(target)
    }
}

impl MediaSource for HttpRangeSource {
    fn is_seekable(&self) -> bool {
        self.range_supported.load(Ordering::Acquire)
    }

    fn byte_len(&self) -> Option<u64> {
        let l = self.length.load(Ordering::Acquire);
        if l > 0 { Some(l) } else { None }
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
