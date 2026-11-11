use std::{
    collections::BTreeMap,
    fmt,
    io::Read,
    sync::{Arc, RwLock},
    thread,
    time::Duration,
};

use reqwest::{
    StatusCode,
    blocking::{Client, Response},
    header::{
        ACCEPT_ENCODING, CONTENT_LENGTH, CONTENT_RANGE, ETAG, HeaderMap, HeaderName, HeaderValue,
        LAST_MODIFIED, RANGE, RETRY_AFTER,
    },
};

use super::stream_loader::{
    CancellationToken, FetchError, FetchRequest, FetchResponse, RangeFetcher,
};

/// Результат разбора заголовка `Content-Range`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedContentRange {
    /// Начальное смещение диапазона.
    pub start: Option<u64>,
    /// Конечное смещение диапазона (включительно).
    pub end: Option<u64>,
    /// Общая длина ресурса (если известна).
    pub total: Option<u64>,
}

/// Разбирает HTTP-заголовок `Content-Range`.
///
/// Поддерживаемые форматы (RFC 7233 / RFC 9110):
/// - `bytes 0-524287/7340032` (стандартный 206)
/// - `bytes 0-524287/*` (206 с неизвестной общей длиной)
/// - `bytes */7340032` (416 Range Not Satisfiable)
pub fn parse_content_range(header_val: &str) -> Option<ParsedContentRange> {
    let val = header_val.trim();
    let rest = val.strip_prefix("bytes ")?.trim();
    let (range_part, total_part) = rest.split_once('/')?;

    let total = if total_part.trim() == "*" {
        None
    } else {
        Some(total_part.trim().parse::<u64>().ok()?)
    };

    if range_part.trim() == "*" {
        return Some(ParsedContentRange {
            start: None,
            end: None,
            total,
        });
    }

    let (start_str, end_str) = range_part.split_once('-')?;
    let start = start_str.trim().parse::<u64>().ok()?;
    let end = end_str.trim().parse::<u64>().ok()?;

    Some(ParsedContentRange {
        start: Some(start),
        end: Some(end),
        total,
    })
}

/// Очищает URL от чувствительных параметров запроса (токены, подписи CDN) для безопасного логирования.
pub fn sanitize_url(url: &str) -> String {
    if let Some((base, _)) = url.split_once('?') {
        format!("{base}?...")
    } else {
        url.to_string()
    }
}

/// Очищает HTTP-заголовки, скрывая приватные данные (Authorization, Cookie).
pub fn sanitize_header_value(name: &str, value: &str) -> String {
    let lower = name.to_ascii_lowercase();
    if lower.contains("auth")
        || lower.contains("cookie")
        || lower.contains("key")
        || lower.contains("token")
        || lower.contains("secret")
    {
        "<redacted>".to_string()
    } else {
        value.to_string()
    }
}

/// Конвертирует словарь строковых заголовков в `HeaderMap`.
pub fn normalize_headers(headers: &BTreeMap<String, String>) -> Result<HeaderMap, FetchError> {
    let mut map = HeaderMap::new();
    for (k, v) in headers {
        let name = HeaderName::from_bytes(k.as_bytes()).map_err(|e| {
            FetchError::Network(format!("недопустимое имя HTTP-заголовка '{k}': {e}"))
        })?;
        let value = HeaderValue::from_str(v).map_err(|e| {
            FetchError::Network(format!("недопустимое значение HTTP-заголовка '{k}': {e}"))
        })?;
        map.insert(name, value);
    }
    Ok(map)
}

/// Проверяет, является ли ETag сильным (RFC 7232: сильный валидатор не начинается с `W/`).
fn is_strong_etag(etag: &str) -> bool {
    let trimmed = etag.trim();
    !trimmed.starts_with("W/") && !trimmed.starts_with("w/")
}

/// Сетевой компонент получения диапазонов аудиоданных по HTTP Range.
///
/// Гарантирует:
/// - Запрос строго заданного диапазона `Range: bytes=start-end` с включительной правой границей.
/// - Принудительное указание `Accept-Encoding: identity` для предотвращения сжатия и искажения оффсетов.
/// - Строгую валидацию HTTP 206 (соответствие смещения, размера тела, `Content-Range`).
/// - Безопасную обработку HTTP 200 (ограниченное потоковое чтение для offset 0, запрет для offset > 0).
/// - Корректную обработку HTTP 416 (определение истинного EOF по `bytes */total`).
/// - Защиту от смешивания разных версий ресурса через проверку ETag и Last-Modified (`SourceChanged`).
/// - Ограниченное число повторных попыток только для временных сбоев (таймаут, 408, 429, 5xx).
/// - Немедленный отказ без повторов для критических ошибок (401, 403, 404, несовпадение ETag).
/// - Поддержку прерывания по `CancellationToken`.
pub struct HttpRangeFetcher {
    client: Client,
    url: String,
    headers: HeaderMap,
    source_validator: Arc<RwLock<Option<String>>>,
    total_length_validator: Arc<RwLock<Option<u64>>>,
    max_retries: usize,
    initial_retry_delay: Duration,
}

impl HttpRangeFetcher {
    /// Создаёт новый `HttpRangeFetcher` со стандартным HTTP-клиентом.
    pub fn new(url: &str, headers: HeaderMap) -> Result<Self, reqwest::Error> {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::limited(10))
            .build()?;
        Ok(Self::with_client(client, url, headers))
    }

    /// Создаёт `HttpRangeFetcher` с предоставленным клиентом (удобно для тестов и кастомных настроек).
    pub fn with_client(client: Client, url: &str, headers: HeaderMap) -> Self {
        Self {
            client,
            url: url.to_string(),
            headers,
            source_validator: Arc::new(RwLock::new(None)),
            total_length_validator: Arc::new(RwLock::new(None)),
            max_retries: 3,
            initial_retry_delay: Duration::from_millis(100),
        }
    }

    /// Задаёт максимальное число повторных попыток для временных ошибок (по умолчанию 3).
    pub fn with_retries(mut self, retries: usize) -> Self {
        self.max_retries = retries;
        self
    }

    /// Задаёт начальную задержку перед повторной попыткой.
    pub fn with_retry_delay(mut self, delay: Duration) -> Self {
        self.initial_retry_delay = delay;
        self
    }

    /// URL ресурса.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Текущий зафиксированный валидатор идентичности ресурса (ETag или Last-Modified).
    pub fn source_validator(&self) -> Option<String> {
        self.source_validator.read().unwrap().clone()
    }

    /// Текущая подтверждённая общая длина ресурса.
    pub fn total_length(&self) -> Option<u64> {
        *self.total_length_validator.read().unwrap()
    }

    /// Выполняет одиночную попытку HTTP-запроса диапазона.
    fn execute_single_request(
        &self,
        start: u64,
        end: u64,
        generation: u64,
        cancel: &CancellationToken,
    ) -> Result<FetchResponse, FetchError> {
        if cancel.is_cancelled() {
            return Err(FetchError::Cancelled);
        }

        let req_builder = self
            .client
            .get(&self.url)
            .headers(self.headers.clone())
            .header(RANGE, format!("bytes={start}-{end}"))
            .header(ACCEPT_ENCODING, "identity");

        // Защита от отправки credentials на сторонние хосты при редиректе
        // контролируется политикой Client, дополнительно гарантируем отсутствие
        // случайного внедрения чужих заголовков.

        let response = match req_builder.send() {
            Ok(resp) => resp,
            Err(e) => {
                if cancel.is_cancelled() {
                    return Err(FetchError::Cancelled);
                }
                if e.is_timeout() {
                    return Err(FetchError::Timeout);
                }
                return Err(FetchError::Network(format!(
                    "ошибка отправки HTTP-запроса к {}: {e}",
                    sanitize_url(&self.url)
                )));
            }
        };

        let status = response.status();

        match status {
            StatusCode::PARTIAL_CONTENT => {
                // ── 206 Partial Content (основной рабочий сценарий) ─────────
                self.handle_206_response(response, start, end, generation, cancel)
            }
            StatusCode::OK => {
                // ── 200 OK (сервер проигнорировал заголовок Range) ─────────
                self.handle_200_response(
                    response,
                    start,
                    (end - start + 1) as usize,
                    generation,
                    cancel,
                )
            }
            StatusCode::RANGE_NOT_SATISFIABLE => {
                // ── 416 Range Not Satisfiable ──────────────────────────────
                self.handle_416_response(response, start, generation)
            }
            StatusCode::UNAUTHORIZED => Err(FetchError::HttpStatus {
                status: 401,
                message: "401 Unauthorized: доступ к источнику отклонён".to_string(),
            }),
            StatusCode::FORBIDDEN => Err(FetchError::HttpStatus {
                status: 403,
                message:
                    "403 Forbidden: доступ запрещён (возможно, истекла подписанная ссылка CDN)"
                        .to_string(),
            }),
            StatusCode::NOT_FOUND => Err(FetchError::HttpStatus {
                status: 404,
                message: "404 Not Found: аудиофайл не найден на сервере".to_string(),
            }),
            StatusCode::REQUEST_TIMEOUT => Err(FetchError::HttpStatus {
                status: 408,
                message: "408 Request Timeout".to_string(),
            }),
            StatusCode::TOO_MANY_REQUESTS => {
                let retry_after = response
                    .headers()
                    .get(RETRY_AFTER)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("не указано");
                Err(FetchError::HttpStatus {
                    status: 429,
                    message: format!("429 Too Many Requests (Retry-After: {retry_after})"),
                })
            }
            s if s.is_server_error() => Err(FetchError::HttpStatus {
                status: s.as_u16(),
                message: format!("серверная ошибка HTTP {s}"),
            }),
            other => Err(FetchError::HttpStatus {
                status: other.as_u16(),
                message: format!("неожиданный HTTP-статус {other}"),
            }),
        }
    }

    /// Обработка успешного диапазонного ответа HTTP 206.
    fn handle_206_response(
        &self,
        mut response: Response,
        requested_start: u64,
        requested_end: u64,
        generation: u64,
        cancel: &CancellationToken,
    ) -> Result<FetchResponse, FetchError> {
        let headers = response.headers().clone();

        // 1. Проверка заголовка Content-Range
        let content_range_str = headers
            .get(CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| {
                FetchError::InvalidContentRange(
                    "отсутствует заголовок Content-Range в ответе HTTP 206".to_string(),
                )
            })?;

        let parsed_range = parse_content_range(content_range_str).ok_or_else(|| {
            FetchError::InvalidContentRange(format!(
                "не удалось разобрать Content-Range: '{content_range_str}'"
            ))
        })?;

        let actual_start = parsed_range.start.ok_or_else(|| {
            FetchError::InvalidContentRange(
                "Content-Range не содержит начального смещения".to_string(),
            )
        })?;

        let actual_end = parsed_range.end.ok_or_else(|| {
            FetchError::InvalidContentRange(
                "Content-Range не содержит конечного смещения".to_string(),
            )
        })?;

        if actual_end < actual_start {
            return Err(FetchError::InvalidContentRange(format!(
                "конечное смещение {actual_end} меньше начального {actual_start}"
            )));
        }

        if actual_start != requested_start {
            return Err(FetchError::OffsetMismatch {
                expected: requested_start,
                actual: actual_start,
            });
        }

        if actual_end > requested_end {
            return Err(FetchError::ExceedsRequestedRange {
                requested: (requested_end - requested_start + 1) as usize,
                received: (actual_end - actual_start + 1) as usize,
            });
        }

        // 2. Проверка идентичности источника (ETag / Last-Modified)
        self.verify_or_set_validator(&headers)?;

        // 3. Проверка непротиворечивости total_length
        if let Some(resp_total) = parsed_range.total {
            self.verify_or_set_total_length(resp_total)?;
        }

        // 4. Потоковое чтение тела с контролем отмены
        let expected_bytes = (actual_end - actual_start + 1) as usize;
        let data = read_streaming_body(&mut response, expected_bytes, cancel)?;

        if data.len() != expected_bytes {
            return Err(FetchError::LengthMismatch {
                expected: expected_bytes,
                received: data.len(),
            });
        }

        let is_eof = match parsed_range.total {
            Some(total) => actual_end + 1 >= total,
            None => false,
        };

        Ok(FetchResponse {
            actual_offset: actual_start,
            data,
            is_eof,
            total_length: parsed_range.total,
            source_generation: generation,
        })
    }

    /// Обработка ситуации, когда сервер проигнорировал Range и вернул HTTP 200 OK.
    fn handle_200_response(
        &self,
        mut response: Response,
        requested_start: u64,
        requested_length: usize,
        generation: u64,
        cancel: &CancellationToken,
    ) -> Result<FetchResponse, FetchError> {
        let headers = response.headers().clone();

        // Если смещение не 0, HTTP 200 категорически нельзя записывать по адресу requested_start!
        if requested_start > 0 {
            return Err(FetchError::RangeUnsupported(format!(
                "сервер вернул HTTP 200 OK вместо HTTP 206 для смещения {requested_start} > 0"
            )));
        }

        // При requested_start == 0 читаем ТОЛЬКО запрошенный начальный объём данных
        self.verify_or_set_validator(&headers)?;

        let content_length = headers
            .get(CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse::<u64>().ok());

        if let Some(total) = content_length {
            self.verify_or_set_total_length(total)?;
        }

        let data = read_streaming_body(&mut response, requested_length, cancel)?;

        let is_eof = match content_length {
            Some(total) => data.len() as u64 >= total,
            None => false,
        };

        Ok(FetchResponse {
            actual_offset: 0,
            data,
            is_eof,
            total_length: content_length,
            source_generation: generation,
        })
    }

    /// Обработка диапазонного отказа HTTP 416 Range Not Satisfiable.
    fn handle_416_response(
        &self,
        response: Response,
        requested_start: u64,
        generation: u64,
    ) -> Result<FetchResponse, FetchError> {
        let headers = response.headers();
        let content_range_str = headers
            .get(CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| FetchError::HttpStatus {
                status: 416,
                message: "HTTP 416 Range Not Satisfiable без заголовка Content-Range".to_string(),
            })?;

        let parsed = parse_content_range(content_range_str).ok_or_else(|| {
            FetchError::InvalidContentRange(format!(
                "не удалось разобрать Content-Range при 416: '{content_range_str}'"
            ))
        })?;

        if let Some(total) = parsed.total {
            if requested_start >= total {
                // Корректный EOF: загрузчик дошёл до конца файла
                self.verify_or_set_total_length(total)?;
                return Ok(FetchResponse {
                    actual_offset: requested_start,
                    data: Vec::new(),
                    is_eof: true,
                    total_length: Some(total),
                    source_generation: generation,
                });
            } else {
                return Err(FetchError::InvalidContentRange(format!(
                    "HTTP 416 получен для смещения {requested_start}, хотя total_length={total}"
                )));
            }
        }

        Err(FetchError::HttpStatus {
            status: 416,
            message: format!("HTTP 416 с некорректным Content-Range: '{content_range_str}'"),
        })
    }

    /// Проверяет совпадение ETag или Last-Modified с ранее зафиксированным значением.
    fn verify_or_set_validator(&self, headers: &HeaderMap) -> Result<(), FetchError> {
        let current_validator = if let Some(etag) = headers.get(ETAG).and_then(|v| v.to_str().ok())
        {
            if is_strong_etag(etag) {
                Some(format!("etag:{}", etag.trim()))
            } else {
                None
            }
        } else {
            headers
                .get(LAST_MODIFIED)
                .and_then(|v| v.to_str().ok())
                .map(|lm| format!("lm:{}", lm.trim()))
        };

        if let Some(val) = current_validator {
            let mut guard = self.source_validator.write().unwrap();
            if let Some(existing) = guard.as_ref() {
                if existing != &val {
                    return Err(FetchError::SourceChanged {
                        expected: existing.clone(),
                        received: val,
                    });
                }
            } else {
                *guard = Some(val);
            }
        }

        Ok(())
    }

    /// Проверяет непротиворечивость общей длины ресурса.
    fn verify_or_set_total_length(&self, new_total: u64) -> Result<(), FetchError> {
        let mut guard = self.total_length_validator.write().unwrap();
        if let Some(existing) = *guard {
            if existing != new_total {
                return Err(FetchError::ContradictoryTotalLength {
                    previous: existing,
                    received: new_total,
                });
            }
        } else {
            *guard = Some(new_total);
        }
        Ok(())
    }
}

/// Потоковое чтение тела ответа блоками с периодической проверкой отмены.
fn read_streaming_body(
    response: &mut Response,
    max_bytes: usize,
    cancel: &CancellationToken,
) -> Result<Vec<u8>, FetchError> {
    let mut buffer = Vec::with_capacity(max_bytes.min(512 * 1024));
    let mut chunk = [0u8; 16 * 1024]; // 16 КБ шаг чтения

    while buffer.len() < max_bytes {
        if cancel.is_cancelled() {
            return Err(FetchError::Cancelled);
        }

        let remaining = max_bytes - buffer.len();
        let to_read = remaining.min(chunk.len());

        match response.read(&mut chunk[..to_read]) {
            Ok(0) => break, // Достигнут конец тела ответа
            Ok(n) => buffer.extend_from_slice(&chunk[..n]),
            Err(e) => {
                if cancel.is_cancelled() {
                    return Err(FetchError::Cancelled);
                }
                return Err(FetchError::Network(format!(
                    "ошибка чтения тела HTTP-ответа: {e}"
                )));
            }
        }
    }

    Ok(buffer)
}

impl RangeFetcher for HttpRangeFetcher {
    /// Получает диапазон данных с повторными попытками при временных ошибках.
    fn fetch(
        &self,
        request: &FetchRequest,
        cancel: &CancellationToken,
    ) -> Result<FetchResponse, FetchError> {
        if cancel.is_cancelled() {
            return Err(FetchError::Cancelled);
        }

        let start = request.offset;
        let end = start
            .saturating_add(request.length as u64)
            .saturating_sub(1);

        if request.length == 0 {
            return Ok(FetchResponse {
                actual_offset: start,
                data: Vec::new(),
                is_eof: false,
                total_length: self.total_length(),
                source_generation: request.generation,
            });
        }

        let mut last_error = None;
        let mut current_delay = self.initial_retry_delay;

        for attempt in 0..=self.max_retries {
            if cancel.is_cancelled() {
                return Err(FetchError::Cancelled);
            }

            match self.execute_single_request(start, end, request.generation, cancel) {
                Ok(response) => return Ok(response),
                Err(err) => {
                    let retryable = err.is_retryable();
                    last_error = Some(err);

                    if !retryable || attempt == self.max_retries {
                        break;
                    }

                    // Если получен HTTP 429 с заголовком Retry-After (в секундах), учитываем его в задержке
                    if let Some(FetchError::HttpStatus {
                        status: 429,
                        message,
                    }) = &last_error
                    {
                        if let Some(pos) = message.find("Retry-After: ") {
                            let sec_part = &message[pos + 13..];
                            let num_str = sec_part.trim_end_matches(')').trim();
                            if let Ok(secs) = num_str.parse::<u64>() {
                                current_delay = Duration::from_secs(secs.clamp(1, 10));
                            }
                        }
                    }

                    // Ожидание перед повторной попыткой с проверкой отмены каждые 10мс
                    let step = Duration::from_millis(10);
                    let steps = (current_delay.as_millis() / 10).max(1);
                    for _ in 0..steps {
                        if cancel.is_cancelled() {
                            return Err(FetchError::Cancelled);
                        }
                        thread::sleep(step);
                    }

                    current_delay = (current_delay * 2).min(Duration::from_secs(2));
                }
            }
        }

        Err(last_error.unwrap_or(FetchError::Network("источник не ответил".to_string())))
    }
}

impl fmt::Debug for HttpRangeFetcher {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HttpRangeFetcher")
            .field("url", &sanitize_url(&self.url))
            .field("source_validator", &self.source_validator())
            .field("total_length", &self.total_length())
            .field("max_retries", &self.max_retries)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
        sync::atomic::{AtomicUsize, Ordering},
    };

    /// Вспомогательный mock HTTP-сервер для тестирования сетевого слоя.
    struct MockHttpServer {
        listener: TcpListener,
        port: u16,
    }

    impl MockHttpServer {
        fn new() -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            Self { listener, port }
        }

        fn url(&self, path: &str) -> String {
            format!("http://127.0.0.1:{}{path}", self.port)
        }

        /// Обрабатывает один входящий запрос с переданным обработчиком.
        fn handle_one<F>(self, handler: F) -> thread::JoinHandle<()>
        where
            F: FnOnce(&str, &mut dyn Write) + Send + 'static,
        {
            thread::spawn(move || {
                let (mut socket, _) = self.listener.accept().unwrap();
                let mut req_buf = [0u8; 4096];
                let n = socket.read(&mut req_buf).unwrap();
                let req_str = String::from_utf8_lossy(&req_buf[..n]);
                handler(&req_str, &mut socket);
                let _ = socket.flush();
            })
        }

        /// Обрабатывает серию последовательных запросов.
        fn handle_sequence<F>(self, count: usize, mut handler: F) -> thread::JoinHandle<()>
        where
            F: FnMut(usize, &str, &mut dyn Write) + Send + 'static,
        {
            thread::spawn(move || {
                for i in 0..count {
                    if let Ok((mut socket, _)) = self.listener.accept() {
                        let mut req_buf = [0u8; 4096];
                        if let Ok(n) = socket.read(&mut req_buf) {
                            let req_str = String::from_utf8_lossy(&req_buf[..n]);
                            handler(i, &req_str, &mut socket);
                            let _ = socket.flush();
                        }
                    }
                }
            })
        }
    }

    // ── Сценарий A: Успешные ответы ──────────────────────────────────────────

    // 1. Корректный HTTP 206 для первого чанка
    #[test]
    fn test_scenario_01_valid_206_first_chunk() {
        let server = MockHttpServer::new();
        let url = server.url("/track.mp3");

        let handle = server.handle_one(|req, socket| {
            assert!(req.to_ascii_lowercase().contains("range: bytes=0-524287"));
            assert!(req.contains("accept-encoding: identity"));
            let body = vec![1u8; 524288];
            write!(
                socket,
                "HTTP/1.1 206 Partial Content\r\n\
                 Content-Range: bytes 0-524287/1048576\r\n\
                 Content-Length: 524288\r\n\
                 ETag: \"audio-v1\"\r\n\
                 Connection: close\r\n\r\n"
            )
            .unwrap();
            socket.write_all(&body).unwrap();
        });

        let fetcher = HttpRangeFetcher::new(&url, HeaderMap::new()).unwrap();
        let cancel = CancellationToken::new();
        let req = FetchRequest {
            offset: 0,
            length: 524288,
            generation: 1,
        };

        let resp = fetcher.fetch(&req, &cancel).unwrap();
        handle.join().unwrap();

        assert_eq!(resp.actual_offset, 0);
        assert_eq!(resp.data.len(), 524288);
        assert_eq!(resp.total_length, Some(1048576));
        assert!(!resp.is_eof);
        assert_eq!(
            fetcher.source_validator(),
            Some("etag:\"audio-v1\"".to_string())
        );
    }

    // 2. Корректный HTTP 206 для следующего чанка
    #[test]
    fn test_scenario_02_valid_206_second_chunk() {
        let server = MockHttpServer::new();
        let url = server.url("/track.mp3");

        let handle = server.handle_one(|req, socket| {
            assert!(
                req.to_ascii_lowercase()
                    .contains("range: bytes=524288-1048575")
            );
            let body = vec![2u8; 524288];
            write!(
                socket,
                "HTTP/1.1 206 Partial Content\r\n\
                 Content-Range: bytes 524288-1048575/1048576\r\n\
                 Content-Length: 524288\r\n\
                 Connection: close\r\n\r\n"
            )
            .unwrap();
            socket.write_all(&body).unwrap();
        });

        let fetcher = HttpRangeFetcher::new(&url, HeaderMap::new()).unwrap();
        let cancel = CancellationToken::new();
        let req = FetchRequest {
            offset: 524288,
            length: 524288,
            generation: 1,
        };

        let resp = fetcher.fetch(&req, &cancel).unwrap();
        handle.join().unwrap();

        assert_eq!(resp.actual_offset, 524288);
        assert_eq!(resp.data.len(), 524288);
        assert_eq!(resp.total_length, Some(1048576));
        assert!(resp.is_eof); // Последний байт совпадает с total
    }

    // 3. Корректный Content-Range с неизвестной общей длиной (bytes 0-99/*)
    #[test]
    fn test_scenario_03_content_range_unknown_total() {
        let server = MockHttpServer::new();
        let url = server.url("/stream");

        let handle = server.handle_one(|_, socket| {
            let body = vec![3u8; 100];
            write!(
                socket,
                "HTTP/1.1 206 Partial Content\r\n\
                 Content-Range: bytes 0-99/*\r\n\
                 Connection: close\r\n\r\n"
            )
            .unwrap();
            socket.write_all(&body).unwrap();
        });

        let fetcher = HttpRangeFetcher::new(&url, HeaderMap::new()).unwrap();
        let cancel = CancellationToken::new();
        let req = FetchRequest {
            offset: 0,
            length: 100,
            generation: 1,
        };

        let resp = fetcher.fetch(&req, &cancel).unwrap();
        handle.join().unwrap();

        assert_eq!(resp.actual_offset, 0);
        assert_eq!(resp.data.len(), 100);
        assert_eq!(resp.total_length, None);
        assert!(!resp.is_eof);
    }

    // 4. Проверка совпадения ETag между несколькими запросами
    #[test]
    fn test_scenario_04_etag_consistency() {
        let server = MockHttpServer::new();
        let url = server.url("/audio");

        let handle = server.handle_sequence(2, |idx, _, socket| {
            let start = idx * 100;
            let end = start + 99;
            write!(
                socket,
                "HTTP/1.1 206 Partial Content\r\n\
                 Content-Range: bytes {start}-{end}/1000\r\n\
                 ETag: \"consistent-v1\"\r\n\
                 Connection: close\r\n\r\n"
            )
            .unwrap();
            socket.write_all(&vec![5u8; 100]).unwrap();
        });

        let fetcher = HttpRangeFetcher::new(&url, HeaderMap::new()).unwrap();
        let cancel = CancellationToken::new();

        let req1 = FetchRequest {
            offset: 0,
            length: 100,
            generation: 1,
        };
        let req2 = FetchRequest {
            offset: 100,
            length: 100,
            generation: 1,
        };

        assert!(fetcher.fetch(&req1, &cancel).is_ok());
        assert!(fetcher.fetch(&req2, &cancel).is_ok());

        handle.join().unwrap();
        assert_eq!(
            fetcher.source_validator(),
            Some("etag:\"consistent-v1\"".to_string())
        );
    }

    // ── Сценарий B: Некорректные ответы ──────────────────────────────────────

    // 5. Несовпадение начального смещения в Content-Range
    #[test]
    fn test_scenario_05_content_range_offset_mismatch() {
        let server = MockHttpServer::new();
        let url = server.url("/audio");

        let handle = server.handle_one(|_, socket| {
            write!(
                socket,
                "HTTP/1.1 206 Partial Content\r\n\
                 Content-Range: bytes 50-149/1000\r\n\
                 Connection: close\r\n\r\n"
            )
            .unwrap();
            socket.write_all(&vec![1u8; 100]).unwrap();
        });

        let fetcher = HttpRangeFetcher::new(&url, HeaderMap::new())
            .unwrap()
            .with_retries(0);
        let cancel = CancellationToken::new();
        let req = FetchRequest {
            offset: 0,
            length: 100,
            generation: 1,
        };

        let err = fetcher.fetch(&req, &cancel).unwrap_err();
        handle.join().unwrap();

        assert_eq!(
            err,
            FetchError::OffsetMismatch {
                expected: 0,
                actual: 50
            }
        );
    }

    // 6. Content-Range превышает запрошенную длину
    #[test]
    fn test_scenario_06_content_range_exceeds_requested() {
        let server = MockHttpServer::new();
        let url = server.url("/audio");

        let handle = server.handle_one(|_, socket| {
            write!(
                socket,
                "HTTP/1.1 206 Partial Content\r\n\
                 Content-Range: bytes 0-299/1000\r\n\
                 Connection: close\r\n\r\n"
            )
            .unwrap();
            socket.write_all(&vec![1u8; 300]).unwrap();
        });

        let fetcher = HttpRangeFetcher::new(&url, HeaderMap::new())
            .unwrap()
            .with_retries(0);
        let cancel = CancellationToken::new();
        let req = FetchRequest {
            offset: 0,
            length: 100,
            generation: 1,
        };

        let err = fetcher.fetch(&req, &cancel).unwrap_err();
        handle.join().unwrap();

        assert_eq!(
            err,
            FetchError::ExceedsRequestedRange {
                requested: 100,
                received: 300
            }
        );
    }

    // 7. Фактическое тело меньше заявленного диапазона (truncated body)
    #[test]
    fn test_scenario_07_body_shorter_than_range() {
        let server = MockHttpServer::new();
        let url = server.url("/audio");

        let handle = server.handle_one(|_, socket| {
            write!(
                socket,
                "HTTP/1.1 206 Partial Content\r\n\
                 Content-Range: bytes 0-99/1000\r\n\
                 Connection: close\r\n\r\n"
            )
            .unwrap();
            socket.write_all(&vec![1u8; 50]).unwrap(); // Вместо 100 байт отдано 50
        });

        let fetcher = HttpRangeFetcher::new(&url, HeaderMap::new())
            .unwrap()
            .with_retries(0);
        let cancel = CancellationToken::new();
        let req = FetchRequest {
            offset: 0,
            length: 100,
            generation: 1,
        };

        let err = fetcher.fetch(&req, &cancel).unwrap_err();
        handle.join().unwrap();

        assert_eq!(
            err,
            FetchError::LengthMismatch {
                expected: 100,
                received: 50
            }
        );
    }

    // 8. Смена ETag между запросами (SourceChanged)
    #[test]
    fn test_scenario_08_etag_mismatch_source_changed() {
        let server = MockHttpServer::new();
        let url = server.url("/audio");

        let handle = server.handle_sequence(2, |idx, _, socket| {
            let tag = if idx == 0 {
                "\"version-A\""
            } else {
                "\"version-B\""
            };
            let start = idx * 100;
            let end = start + 99;
            write!(
                socket,
                "HTTP/1.1 206 Partial Content\r\n\
                 Content-Range: bytes {start}-{end}/1000\r\n\
                 ETag: {tag}\r\n\
                 Connection: close\r\n\r\n"
            )
            .unwrap();
            socket.write_all(&vec![1u8; 100]).unwrap();
        });

        let fetcher = HttpRangeFetcher::new(&url, HeaderMap::new())
            .unwrap()
            .with_retries(0);
        let cancel = CancellationToken::new();

        let req1 = FetchRequest {
            offset: 0,
            length: 100,
            generation: 1,
        };
        assert!(fetcher.fetch(&req1, &cancel).is_ok());

        // Второй запрос получает версию B
        let req2 = FetchRequest {
            offset: 100,
            length: 100,
            generation: 1,
        };
        let err = fetcher.fetch(&req2, &cancel).unwrap_err();
        handle.join().unwrap();

        assert_eq!(
            err,
            FetchError::SourceChanged {
                expected: "etag:\"version-A\"".to_string(),
                received: "etag:\"version-B\"".to_string(),
            }
        );
    }

    // 9. Противоречивая общая длина файла
    #[test]
    fn test_scenario_09_contradictory_total_length() {
        let server = MockHttpServer::new();
        let url = server.url("/audio");

        let handle = server.handle_sequence(2, |idx, _, socket| {
            let total = if idx == 0 { 1000 } else { 2000 };
            let start = idx * 100;
            let end = start + 99;
            write!(
                socket,
                "HTTP/1.1 206 Partial Content\r\n\
                 Content-Range: bytes {start}-{end}/{total}\r\n\
                 Connection: close\r\n\r\n"
            )
            .unwrap();
            socket.write_all(&vec![1u8; 100]).unwrap();
        });

        let fetcher = HttpRangeFetcher::new(&url, HeaderMap::new())
            .unwrap()
            .with_retries(0);
        let cancel = CancellationToken::new();

        let req1 = FetchRequest {
            offset: 0,
            length: 100,
            generation: 1,
        };
        assert!(fetcher.fetch(&req1, &cancel).is_ok());

        let req2 = FetchRequest {
            offset: 100,
            length: 100,
            generation: 1,
        };
        let err = fetcher.fetch(&req2, &cancel).unwrap_err();
        handle.join().unwrap();

        assert_eq!(
            err,
            FetchError::ContradictoryTotalLength {
                previous: 1000,
                received: 2000,
            }
        );
    }

    // ── Сценарий C: Ответы HTTP 200 OK ──────────────────────────────────────

    // 10. HTTP 200 для offset == 0: ограниченное потоковое чтение начального объёма
    #[test]
    fn test_scenario_10_http_200_offset_zero_streaming() {
        let server = MockHttpServer::new();
        let url = server.url("/audio.mp3");

        let handle = server.handle_one(|req, socket| {
            assert!(req.to_ascii_lowercase().contains("range: bytes=0-99"));
            // Сервер игнорирует Range и возвращает 200 OK с телом 1000 байт
            let full_body = vec![7u8; 1000];
            write!(
                socket,
                "HTTP/1.1 200 OK\r\n\
                 Content-Length: 1000\r\n\
                 Connection: close\r\n\r\n"
            )
            .unwrap();
            socket.write_all(&full_body).unwrap();
        });

        let fetcher = HttpRangeFetcher::new(&url, HeaderMap::new()).unwrap();
        let cancel = CancellationToken::new();
        let req = FetchRequest {
            offset: 0,
            length: 100,
            generation: 1,
        };

        let resp = fetcher.fetch(&req, &cancel).unwrap();
        handle.join().unwrap();

        assert_eq!(resp.actual_offset, 0);
        assert_eq!(resp.data.len(), 100); // Прочитано строго 100 байт, не весь файл!
        assert_eq!(resp.total_length, Some(1000));
        assert!(!resp.is_eof);
    }

    // 11. HTTP 200 для offset > 0: RangeUnsupported (запрет записи не с того смещения)
    #[test]
    fn test_scenario_11_http_200_offset_nonzero_rejected() {
        let server = MockHttpServer::new();
        let url = server.url("/audio.mp3");

        let handle = server.handle_one(|_, socket| {
            write!(
                socket,
                "HTTP/1.1 200 OK\r\n\
                 Content-Length: 1000\r\n\
                 Connection: close\r\n\r\n"
            )
            .unwrap();
            socket.write_all(&vec![7u8; 1000]).unwrap();
        });

        let fetcher = HttpRangeFetcher::new(&url, HeaderMap::new())
            .unwrap()
            .with_retries(0);
        let cancel = CancellationToken::new();
        let req = FetchRequest {
            offset: 200,
            length: 100,
            generation: 1,
        };

        let err = fetcher.fetch(&req, &cancel).unwrap_err();
        handle.join().unwrap();

        assert!(matches!(err, FetchError::RangeUnsupported(_)));
    }

    // ── Сценарий D: Ответы HTTP 416 ──────────────────────────────────────────

    // 12. HTTP 416 с bytes */N при start == N: корректный EOF
    #[test]
    fn test_scenario_12_http_416_normal_eof() {
        let server = MockHttpServer::new();
        let url = server.url("/audio.mp3");

        let handle = server.handle_one(|_, socket| {
            write!(
                socket,
                "HTTP/1.1 416 Range Not Satisfiable\r\n\
                 Content-Range: bytes */5000\r\n\
                 Connection: close\r\n\r\n"
            )
            .unwrap();
        });

        let fetcher = HttpRangeFetcher::new(&url, HeaderMap::new()).unwrap();
        let cancel = CancellationToken::new();
        let req = FetchRequest {
            offset: 5000,
            length: 1000,
            generation: 1,
        };

        let resp = fetcher.fetch(&req, &cancel).unwrap();
        handle.join().unwrap();

        assert_eq!(resp.actual_offset, 5000);
        assert!(resp.data.is_empty());
        assert!(resp.is_eof);
        assert_eq!(resp.total_length, Some(5000));
    }

    // 13. HTTP 416 при start < N: подозрительный ответ, ошибка протокола
    #[test]
    fn test_scenario_13_http_416_suspicious_rejected() {
        let server = MockHttpServer::new();
        let url = server.url("/audio.mp3");

        let handle = server.handle_one(|_, socket| {
            write!(
                socket,
                "HTTP/1.1 416 Range Not Satisfiable\r\n\
                 Content-Range: bytes */5000\r\n\
                 Connection: close\r\n\r\n"
            )
            .unwrap();
        });

        let fetcher = HttpRangeFetcher::new(&url, HeaderMap::new())
            .unwrap()
            .with_retries(0);
        let cancel = CancellationToken::new();
        let req = FetchRequest {
            offset: 1000, // Меньше 5000!
            length: 500,
            generation: 1,
        };

        let err = fetcher.fetch(&req, &cancel).unwrap_err();
        handle.join().unwrap();

        assert!(matches!(err, FetchError::InvalidContentRange(_)));
    }

    // ── Сценарий E: Ошибки и повторные попытки ────────────────────────────────

    // 14. Временная ошибка 500 с последующим успехом
    #[test]
    fn test_scenario_14_transient_500_retry_succeeds() {
        let server = MockHttpServer::new();
        let url = server.url("/audio");

        let handle = server.handle_sequence(2, |idx, _, socket| {
            if idx == 0 {
                write!(
                    socket,
                    "HTTP/1.1 500 Internal Server Error\r\n\
                     Connection: close\r\n\r\n"
                )
                .unwrap();
            } else {
                write!(
                    socket,
                    "HTTP/1.1 206 Partial Content\r\n\
                     Content-Range: bytes 0-99/1000\r\n\
                     Connection: close\r\n\r\n"
                )
                .unwrap();
                socket.write_all(&vec![9u8; 100]).unwrap();
            }
        });

        let fetcher = HttpRangeFetcher::new(&url, HeaderMap::new())
            .unwrap()
            .with_retries(2)
            .with_retry_delay(Duration::from_millis(10));
        let cancel = CancellationToken::new();
        let req = FetchRequest {
            offset: 0,
            length: 100,
            generation: 1,
        };

        let resp = fetcher.fetch(&req, &cancel).unwrap();
        handle.join().unwrap();

        assert_eq!(resp.data.len(), 100);
    }

    // 15. HTTP 403 Forbidden НЕ повторяется
    #[test]
    fn test_scenario_15_http_403_no_retries() {
        let server = MockHttpServer::new();
        let url = server.url("/expired");
        let attempts = Arc::new(AtomicUsize::new(0));
        let attempts_clone = attempts.clone();

        let handle = server.handle_one(move |_, socket| {
            attempts_clone.fetch_add(1, Ordering::SeqCst);
            write!(
                socket,
                "HTTP/1.1 403 Forbidden\r\n\
                 Connection: close\r\n\r\n"
            )
            .unwrap();
        });

        let fetcher = HttpRangeFetcher::new(&url, HeaderMap::new())
            .unwrap()
            .with_retries(3);
        let cancel = CancellationToken::new();
        let req = FetchRequest {
            offset: 0,
            length: 100,
            generation: 1,
        };

        let err = fetcher.fetch(&req, &cancel).unwrap_err();
        handle.join().unwrap();

        assert_eq!(attempts.load(Ordering::SeqCst), 1); // Строго 1 попытка!
        assert!(matches!(err, FetchError::HttpStatus { status: 403, .. }));
    }

    // ── Сценарий F: Cancellation и безопасность ──────────────────────────────

    // 16. Отмена запроса через CancellationToken
    #[test]
    fn test_scenario_16_cancellation() {
        let cancel = CancellationToken::new();
        cancel.cancel();

        let fetcher =
            HttpRangeFetcher::new("http://127.0.0.1:9999/dummy", HeaderMap::new()).unwrap();
        let req = FetchRequest {
            offset: 0,
            length: 100,
            generation: 1,
        };

        let err = fetcher.fetch(&req, &cancel).unwrap_err();
        assert_eq!(err, FetchError::Cancelled);
    }

    // 17. Санитизация URL и заголовков (секреты не утекают в логи)
    #[test]
    fn test_scenario_17_sanitization() {
        let sensitive_url = "https://cdn.example.com/audio.mp3?token=secret123&signature=abc";
        let safe = sanitize_url(sensitive_url);
        assert_eq!(safe, "https://cdn.example.com/audio.mp3?...");

        assert_eq!(
            sanitize_header_value("Authorization", "Bearer eyJhbGci..."),
            "<redacted>"
        );
        assert_eq!(sanitize_header_value("Cookie", "session=xyz"), "<redacted>");
        assert_eq!(
            sanitize_header_value("Accept-Encoding", "identity"),
            "identity"
        );
    }

    // ── Сценарий G: Интеграция HttpRangeFetcher со StreamLoader ──────────────

    // 18. Полный цикл последовательной загрузки StreamLoader + HttpRangeFetcher
    #[test]
    fn test_scenario_18_stream_loader_with_http_fetcher_integration() {
        use crate::audio::{
            storage::TrackStorage,
            stream_loader::{LoaderConfig, LoaderEvent, StreamLoader},
        };

        let server = MockHttpServer::new();
        let url = server.url("/stream_integration.mp3");
        let total_size = 512 * 1024; // 512 КБ
        let full_data: Vec<u8> = (0..total_size).map(|i| (i % 251) as u8).collect();
        let full_data_clone = full_data.clone();

        // Сервер отдает 2 чанка по 256 КБ
        let handle = server.handle_sequence(2, move |idx, req, socket| {
            let start = idx * 256 * 1024;
            let end = start + 256 * 1024 - 1;
            assert!(
                req.to_ascii_lowercase()
                    .contains(&format!("range: bytes={start}-{end}"))
            );

            write!(
                socket,
                "HTTP/1.1 206 Partial Content\r\n\
                 Content-Range: bytes {start}-{end}/{total_size}\r\n\
                 Content-Length: {}\r\n\
                 ETag: \"track-integration-v1\"\r\n\
                 Connection: close\r\n\r\n",
                256 * 1024
            )
            .unwrap();
            socket.write_all(&full_data_clone[start..=end]).unwrap();
        });

        let storage = Arc::new(TrackStorage::new());
        let fetcher = Arc::new(HttpRangeFetcher::new(&url, HeaderMap::new()).unwrap());
        let config = LoaderConfig::new(256 * 1024);
        let loader = StreamLoader::new(storage.clone(), fetcher, config);
        let rx = loader.subscribe();

        loader.start();

        let start_time = std::time::Instant::now();
        let mut fully_loaded = false;
        while start_time.elapsed() < Duration::from_secs(3) {
            if let Ok(LoaderEvent::TrackFullyLoaded { .. }) =
                rx.recv_timeout(Duration::from_millis(50))
            {
                fully_loaded = true;
                break;
            }
        }

        handle.join().unwrap();
        assert!(fully_loaded);
        assert_eq!(storage.loaded_bytes(), total_size as u64);

        // Проверяем совпадение записанных байтов
        let mut read_buf = vec![0u8; 1024];
        storage.read(0, &mut read_buf).unwrap();
        assert_eq!(read_buf, full_data[0..1024]);
    }
}
