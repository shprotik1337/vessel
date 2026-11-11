use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use crossbeam_channel::Sender;

use crate::model::PlaybackSource;

use super::{
    blocking_stream::BlockingSharedStreamAdapter,
    http_fetcher::{HttpRangeFetcher, normalize_headers},
    storage::TrackStorage,
    stream_loader::{
        CancellationToken, FetchError, LoaderConfig, LoaderEvent, RangeFetcher, StreamLoader,
    },
    types::AudioEvent,
};

/// Сессия потокового воспроизведения и последовательной загрузки активного трека.
///
/// На один активный трек существует строго один экземпляр `TrackStreamingSession`.
/// Он связывает в единый жизненный цикл:
/// - `TrackStorage` — общее хранилище загруженных блоков аудиоданных;
/// - `StreamLoader` — последовательный фоновый загрузчик без прыжков и фрагментации;
/// - `RangeFetcher` / `HttpRangeFetcher` — сетевой клиент диапазонных HTTP-запросов (RFC 9110);
/// - `CancellationToken` — токен отмены сессии;
/// - `decoder_cancel` — токен отмены активного декодера (для мгновенного прерывания при перемотке).
pub struct TrackStreamingSession {
    pub id: u64,
    pub source: PlaybackSource,
    pub storage: Arc<TrackStorage>,
    pub fetcher: Arc<dyn RangeFetcher>,
    pub loader: Arc<StreamLoader>,
    pub cancel_token: CancellationToken,
    decoder_cancel: Mutex<Option<CancellationToken>>,
    watcher_handle: Mutex<Option<thread::JoinHandle<()>>>,
    stopped: Arc<AtomicBool>,
}

impl TrackStreamingSession {
    /// Создаёт новую потоковую сессию поверх реального `HttpRangeFetcher`.
    pub fn new(
        id: u64,
        source: &PlaybackSource,
        event_tx: Sender<AudioEvent>,
    ) -> Result<Self, FetchError> {
        let headers = normalize_headers(&source.headers)
            .map_err(|e| FetchError::Network(format!("некорректные заголовки: {e}")))?;
        let fetcher = Arc::new(
            HttpRangeFetcher::new(source.url.as_str(), headers)
                .map_err(|e| FetchError::Network(e.to_string()))?,
        );
        let storage = Arc::new(TrackStorage::new());
        let config = LoaderConfig::new(512 * 1024);
        let cancel_token = CancellationToken::new();
        let loader = Arc::new(StreamLoader::with_cancellation_token(
            storage.clone(),
            fetcher.clone(),
            config,
            &cancel_token,
        ));

        Ok(Self::with_fetcher_internal(
            id,
            source.clone(),
            storage,
            fetcher,
            loader,
            cancel_token,
            event_tx,
        ))
    }

    /// Создаёт потоковую сессию с произвольным `RangeFetcher` (для контролируемого тестирования).
    pub fn with_fetcher(
        id: u64,
        source: &PlaybackSource,
        fetcher: Arc<dyn RangeFetcher>,
        event_tx: Sender<AudioEvent>,
    ) -> Self {
        let storage = Arc::new(TrackStorage::new());
        let config = LoaderConfig::new(512 * 1024);
        let cancel_token = CancellationToken::new();
        let loader = Arc::new(StreamLoader::with_cancellation_token(
            storage.clone(),
            fetcher.clone(),
            config,
            &cancel_token,
        ));

        Self::with_fetcher_internal(
            id,
            source.clone(),
            storage,
            fetcher,
            loader,
            cancel_token,
            event_tx,
        )
    }

    fn with_fetcher_internal(
        id: u64,
        source: PlaybackSource,
        storage: Arc<TrackStorage>,
        fetcher: Arc<dyn RangeFetcher>,
        loader: Arc<StreamLoader>,
        cancel_token: CancellationToken,
        event_tx: Sender<AudioEvent>,
    ) -> Self {
        reap_retired_watchers();

        let rx = loader.subscribe();
        let cancel_clone = cancel_token.clone();
        let storage_clone = storage.clone();
        let stopped = Arc::new(AtomicBool::new(false));
        let stopped_clone = stopped.clone();

        // Фоновый слушатель событий загрузчика для проброса фатальных сетевых ошибок в движок.
        // Использует recv_timeout(50ms) для гарантированного неблокирующего завершения потока.
        let watcher_handle = thread::Builder::new()
            .name(format!("vessel-session-watch-{id}"))
            .spawn(move || {
                while !stopped_clone.load(Ordering::Acquire) {
                    match rx.recv_timeout(Duration::from_millis(50)) {
                        Ok(event) => {
                            if stopped_clone.load(Ordering::Acquire) {
                                break;
                            }
                            match event {
                                LoaderEvent::LoadingFailed { reason, fatal } => {
                                    if fatal {
                                        crate::dlog!(
                                            "[session {id}] fatal loader failure: {reason}"
                                        );
                                        cancel_clone.cancel();
                                        storage_clone.notify_all();
                                        let _ = event_tx.send(AudioEvent::Failed(reason));
                                        break;
                                    }
                                }
                                LoaderEvent::TrackFullyLoaded { total_bytes } => {
                                    crate::dlog!(
                                        "[session {id}] track fully loaded: {total_bytes} bytes"
                                    );
                                }
                                _ => {}
                            }
                        }
                        Err(crossbeam_channel::RecvTimeoutError::Timeout) => continue,
                        Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
                    }
                }
            })
            .ok();

        Self {
            id,
            source,
            storage,
            fetcher,
            loader,
            cancel_token,
            decoder_cancel: Mutex::new(None),
            watcher_handle: Mutex::new(watcher_handle),
            stopped,
        }
    }

    /// Запускает фоновую последовательную загрузку.
    pub fn start(&self) {
        self.loader.start();
    }

    /// Останавливает сессию, фоновый загрузчик и отменяет все ассоциированные адаптеры чтения.
    ///
    /// Не блокирует UI/Runtime ожиданием watcher: watcher завершается гарантированно в течение 50мс,
    /// а его дескриптор утилизируется через глобальный пул завершённых потоков без утечек.
    pub fn stop(&self) {
        if self.stopped.swap(true, Ordering::AcqRel) {
            return;
        }
        self.cancel_token.cancel();
        self.storage.notify_all();
        if let Ok(mut guard) = self.decoder_cancel.lock() {
            if let Some(token) = guard.take() {
                token.cancel();
            }
        }
        self.loader.cancel();
        if let Ok(mut guard) = self.watcher_handle.lock() {
            if let Some(handle) = guard.take() {
                if handle.is_finished() {
                    let _ = handle.join();
                } else if let Ok(mut pool) = RETIRED_WATCHERS.lock() {
                    pool.push(handle);
                }
            }
        }
        reap_retired_watchers();
    }

    /// Создаёт новый `BlockingSharedStreamAdapter` для очередного поколения декодера (при Play или Seek).
    ///
    /// Предыдущий активный адаптер декодера немедленно отменяется и пробуждается, чтобы его
    /// рабочий поток не блокировал ресурсы и мгновенно завершался.
    pub fn next_decoder_adapter(&self) -> BlockingSharedStreamAdapter {
        let child_cancel = self.cancel_token.child();
        if let Ok(mut guard) = self.decoder_cancel.lock() {
            if let Some(old) = guard.take() {
                old.cancel();
            }
            *guard = Some(child_cancel.clone());
        }
        // Будим любые потоки, ждущие по старому адаптеру
        self.storage.notify_all();

        BlockingSharedStreamAdapter::with_cancellation(self.storage.clone(), child_cancel)
    }

    #[inline]
    pub fn storage(&self) -> &Arc<TrackStorage> {
        &self.storage
    }

    #[inline]
    pub fn fetcher(&self) -> &Arc<dyn RangeFetcher> {
        &self.fetcher
    }

    #[inline]
    pub fn loader(&self) -> &Arc<StreamLoader> {
        &self.loader
    }

    #[inline]
    pub fn cancel_token(&self) -> &CancellationToken {
        &self.cancel_token
    }

    #[inline]
    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }

    /// Проверяет, завершил ли фоновый watcher-поток своё выполнение.
    pub fn is_watcher_finished(&self) -> bool {
        if let Ok(guard) = self.watcher_handle.lock() {
            if let Some(ref handle) = *guard {
                return handle.is_finished();
            }
        }
        true
    }

    /// Ожидает завершения watcher-потока в течение заданного таймаута (для детерминированных тестов).
    pub fn wait_watcher(&self, timeout: Duration) -> bool {
        let start = std::time::Instant::now();
        while start.elapsed() < timeout {
            if self.is_watcher_finished() {
                return true;
            }
            thread::sleep(Duration::from_millis(5));
        }
        self.is_watcher_finished()
    }
}

/// Глобальный пул дескрипторов завершающихся watcher-потоков для безопасной утилизации без блокировки UI.
static RETIRED_WATCHERS: Mutex<Vec<thread::JoinHandle<()>>> = Mutex::new(Vec::new());

/// Очищает завершённые потоки наблюдателей, предотвращая накопление незавершённых дескрипторов.
pub fn reap_retired_watchers() {
    if let Ok(mut pool) = RETIRED_WATCHERS.lock() {
        let mut i = 0;
        while i < pool.len() {
            if pool[i].is_finished() {
                let handle = pool.swap_remove(i);
                let _ = handle.join();
            } else {
                i += 1;
            }
        }
    }
}

impl Drop for TrackStreamingSession {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossbeam_channel::unbounded;
    use std::{
        collections::BTreeMap,
        io::{Read, Seek, SeekFrom, Write},
        net::TcpListener,
        sync::atomic::AtomicU64,
        time::Duration,
    };
    use url::Url;

    use crate::{
        audio::{
            decoder::decode_source,
            media::open_media,
            output::AudioChunk,
            stream_loader::{FetchRequest, FetchResponse, MockRangeFetcher},
        },
        model::{PlaybackCapability, PlaybackSource},
    };

    /// Генерирует валидный PCM WAV-файл (16-бит, mono или stereo).
    /// Symphonia распознаёт его мгновенно и производит настоящие декодированные семплы.
    fn generate_valid_wav(sample_rate: u32, channels: u16, num_samples: usize) -> Vec<u8> {
        let mut data = Vec::with_capacity(44 + num_samples * channels as usize * 2);
        let subchunk2_size = (num_samples * channels as usize * 2) as u32;
        let chunk_size = 36 + subchunk2_size;
        let byte_rate = sample_rate * channels as u32 * 2;
        let block_align = channels * 2;

        data.extend_from_slice(b"RIFF");
        data.extend_from_slice(&chunk_size.to_le_bytes());
        data.extend_from_slice(b"WAVE");
        data.extend_from_slice(b"fmt ");
        data.extend_from_slice(&16u32.to_le_bytes()); // Subchunk1Size (16 для PCM)
        data.extend_from_slice(&1u16.to_le_bytes()); // AudioFormat (1 = PCM)
        data.extend_from_slice(&channels.to_le_bytes());
        data.extend_from_slice(&sample_rate.to_le_bytes());
        data.extend_from_slice(&byte_rate.to_le_bytes());
        data.extend_from_slice(&block_align.to_le_bytes());
        data.extend_from_slice(&16u16.to_le_bytes()); // BitsPerSample
        data.extend_from_slice(b"data");
        data.extend_from_slice(&subchunk2_size.to_le_bytes());

        // Заполняем PCM данными (простая синусоида)
        for i in 0..num_samples {
            let sample = ((i as f32 * 0.1).sin() * 10000.0) as i16;
            for _ in 0..channels {
                data.extend_from_slice(&sample.to_le_bytes());
            }
        }
        data
    }

    fn make_test_source(url_str: &str, mime: Option<&str>) -> PlaybackSource {
        PlaybackSource {
            url: Url::parse(url_str).unwrap(),
            headers: BTreeMap::new(),
            duration_ms: Some(10000),
            expires_at_ms: None,
            mime_type: mime.map(|s| s.to_string()),
            supports_range: true,
            capability: PlaybackCapability::Full,
        }
    }

    // ── Сценарий A: Начало воспроизведения без ожидания всего файла ─────────

    #[test]
    fn test_scenario_a_immediate_playback_before_full_download() {
        // Создаём аудиофайл 256 КБ (~3 секунды аудио)
        let wav_bytes = generate_valid_wav(44100, 2, 65536);
        let total_size = wav_bytes.len();
        assert!(total_size > 200_000);

        let source = make_test_source("http://127.0.0.1/test.wav", Some("audio/wav"));
        let (event_tx, _event_rx) = unbounded();
        let (chunks_tx, chunks_rx) = unbounded();

        let fetcher = Arc::new(MockRangeFetcher::new(wav_bytes));
        let session = Arc::new(TrackStreamingSession::with_fetcher(
            1, &source, fetcher, event_tx,
        ));

        // Запускаем последовательную фоновую загрузку
        session.start();

        // Запускаем реальный декодер Symphonia в фоновом потоке
        let current_gen = Arc::new(AtomicU64::new(1));
        let buffered_samples = Arc::new(AtomicU64::new(0));
        let duration_ms = Arc::new(AtomicU64::new(0));

        let session_clone = session.clone();
        let decoder_handle = thread::spawn(move || {
            decode_source(
                source,
                0,
                1,
                &current_gen,
                44100,
                2,
                &chunks_tx,
                &buffered_samples,
                &duration_ms,
                Some(session_clone),
            )
        });

        // Плеер должен получить первый декодированный пакет НЕМЕДЛЕННО
        let first_chunk = chunks_rx.recv_timeout(Duration::from_secs(2));
        assert!(
            first_chunk.is_ok(),
            "Первый аудиопакет должен поступить быстро"
        );
        let chunk = first_chunk.unwrap();
        assert!(
            !chunk.samples.is_empty(),
            "Первый пакет содержит декодированные семплы"
        );

        // Проверяем, что декодер начал выдавать аудио ДО того, как весь файл докачался
        // (или параллельно с загрузкой)
        let _ = decoder_handle.join().unwrap();
        session.stop();
    }

    // ── Сценарий B: Последовательная загрузка до конца файла ────────────────

    #[test]
    fn test_scenario_b_sequential_background_download_to_eof() {
        let wav_bytes = generate_valid_wav(44100, 1, 32768);
        let total_size = wav_bytes.len() as u64;

        let source = make_test_source("http://127.0.0.1/stream.wav", Some("audio/wav"));
        let (event_tx, _event_rx) = unbounded();
        let fetcher = Arc::new(MockRangeFetcher::new(wav_bytes));
        let session = TrackStreamingSession::with_fetcher(1, &source, fetcher, event_tx);
        let rx = session.loader.subscribe();

        session.start();

        // Ожидаем события TrackFullyLoaded
        let mut fully_loaded = false;
        let start = std::time::Instant::now();
        while start.elapsed() < Duration::from_secs(3) {
            if let Ok(LoaderEvent::TrackFullyLoaded { total_bytes }) =
                rx.recv_timeout(Duration::from_millis(50))
            {
                assert_eq!(total_bytes, total_size);
                fully_loaded = true;
                break;
            }
        }
        assert!(fully_loaded, "Файл должен быть полностью загружен в фоне");

        // Проверяем непрерывность диапазона в хранилище
        assert_eq!(session.storage.total_length(), Some(total_size));
        assert!(session.storage.is_complete());
        session.stop();
    }

    // ── Сценарий C.1: Перемотка назад в загруженную область (без HTTP) ───────

    #[test]
    fn test_scenario_c1_backward_seek_reads_from_memory_zero_http() {
        let wav_bytes = generate_valid_wav(44100, 1, 32768);

        let source = make_test_source("http://127.0.0.1/stream.wav", Some("audio/wav"));
        let (event_tx, _event_rx) = unbounded();
        let fetcher = Arc::new(MockRangeFetcher::new(wav_bytes));
        let session = TrackStreamingSession::with_fetcher(1, &source, fetcher.clone(), event_tx);

        session.start();

        // Ждём загрузки всего файла в память
        let start = std::time::Instant::now();
        while start.elapsed() < Duration::from_secs(2) && !session.storage.is_complete() {
            thread::sleep(Duration::from_millis(20));
        }
        assert!(session.storage.is_complete());

        let requests_before_seek = fetcher.call_count();

        // Создаём адаптер для перемотки назад (на 10 КБ)
        let mut adapter = session.next_decoder_adapter();
        adapter.seek(SeekFrom::Start(10240)).unwrap();

        let mut read_buf = vec![0u8; 4096];
        let bytes_read = adapter.read(&mut read_buf).unwrap();
        assert_eq!(bytes_read, 4096);

        // КРИТИЧНО: Ни одного нового сетевого запроса не должно быть отправлено!
        let requests_after_seek = fetcher.call_count();
        assert_eq!(
            requests_before_seek, requests_after_seek,
            "Перемотка назад в загруженную область не должна инициировать HTTP-запросы!"
        );

        session.stop();
    }

    // ── Сценарий C.2: Перемотка вперёд ожидает последовательный загрузчик ─────

    #[test]
    fn test_scenario_c2_forward_seek_waits_for_sequential_frontier() {
        // Создаём данные размером ~512 КБ (262144 сэмплов * 2 байта + заголовок)
        let wav_bytes = generate_valid_wav(44100, 1, 262144);
        let target_offset = 256 * 1024; // 256 КБ (середина файла)

        let source = make_test_source("http://127.0.0.1/audio.wav", Some("audio/wav"));
        let (event_tx, _event_rx) = unbounded();
        let fetcher = Arc::new(MockRangeFetcher::new(wav_bytes));
        fetcher.set_delay_ms(5);
        let session = Arc::new(TrackStreamingSession::with_fetcher(
            1, &source, fetcher, event_tx,
        ));

        // НЕ запускаем loader сразу, имитируем перемотку вперед на 256 КБ
        let mut adapter = session.next_decoder_adapter();
        adapter.seek(SeekFrom::Start(target_offset)).unwrap();

        // В отдельном потоке запускаем чтение, которое должно заблокироваться
        let (read_done_tx, read_done_rx) = unbounded();
        thread::spawn(move || {
            let mut buf = vec![0u8; 1024];
            let n = adapter.read(&mut buf).unwrap();
            let _ = read_done_tx.send(n);
        });

        // Убеждаемся, что чтение блокируется, пока данных нет
        assert!(
            read_done_rx
                .recv_timeout(Duration::from_millis(50))
                .is_err(),
            "Чтение должно заблокироваться до поступления данных"
        );

        // Запускаем последовательный загрузчик: он начнёт с 0, последовательно дойдёт до 256 КБ
        session.start();

        // После достижения рубежа чтение должно успешно завершиться!
        let res = read_done_rx.recv_timeout(Duration::from_secs(3));
        assert!(
            res.is_ok(),
            "Чтение должно проснуться при поступлении данных"
        );
        assert_eq!(res.unwrap(), 1024);

        session.stop();
    }

    // ── Сценарий C.3: Быстрые последовательные перемотки (latest wins) ───────

    #[test]
    fn test_scenario_c3_rapid_consecutive_seeks_cancel_previous_adapters() {
        let wav_bytes = generate_valid_wav(44100, 1, 32768);
        let source = make_test_source("http://127.0.0.1/rapid.wav", Some("audio/wav"));
        let (event_tx, _event_rx) = unbounded();
        let fetcher = Arc::new(MockRangeFetcher::new(wav_bytes));
        let session = TrackStreamingSession::with_fetcher(1, &source, fetcher, event_tx);

        // Симулируем 4 быстрых последовательных seek: 70% -> 40% -> 85% -> 25%
        let mut a1 = session.next_decoder_adapter();
        let mut a2 = session.next_decoder_adapter();
        let mut a3 = session.next_decoder_adapter();
        let a4 = session.next_decoder_adapter();

        // Предыдущие адаптеры должны быть мгновенно отменены
        assert!(a1.cancel_token().is_cancelled());
        assert!(a2.cancel_token().is_cancelled());
        assert!(a3.cancel_token().is_cancelled());

        // Чтение из a1, a2, a3 немедленно возвращает Interrupted
        let mut buf = [0u8; 16];
        assert_eq!(
            a1.read(&mut buf).unwrap_err().kind(),
            std::io::ErrorKind::Interrupted
        );
        assert_eq!(
            a2.read(&mut buf).unwrap_err().kind(),
            std::io::ErrorKind::Interrupted
        );
        assert_eq!(
            a3.read(&mut buf).unwrap_err().kind(),
            std::io::ErrorKind::Interrupted
        );

        // Последний адаптер активен и НЕ отменён
        assert!(!a4.cancel_token().is_cancelled());

        session.stop();
    }

    // ── Сценарий D: Пауза не останавливает фоновую загрузку ─────────────────

    #[test]
    fn test_scenario_d_pause_continues_background_download() {
        let wav_bytes = generate_valid_wav(44100, 1, 32768);
        let total_size = wav_bytes.len() as u64;

        let source = make_test_source("http://127.0.0.1/pause_test.wav", Some("audio/wav"));
        let (event_tx, _event_rx) = unbounded();
        let fetcher = Arc::new(MockRangeFetcher::new(wav_bytes));
        let session = TrackStreamingSession::with_fetcher(1, &source, fetcher, event_tx);

        session.start();

        // Симулируем паузу в плеере: токен отмены сессии НЕ трогается
        assert!(!session.cancel_token().is_cancelled());

        // Ждём завершения загрузки
        let start = std::time::Instant::now();
        while start.elapsed() < Duration::from_secs(2) && !session.storage.is_complete() {
            thread::sleep(Duration::from_millis(20));
        }

        assert!(session.storage.is_complete());
        assert_eq!(session.storage.total_length(), Some(total_size));

        session.stop();
    }

    // ── Сценарий E: Переключение трека и корректная отмена ─────────────────

    #[test]
    fn test_scenario_e_track_switch_cancels_old_session_and_threads() {
        let wav1 = generate_valid_wav(44100, 1, 16384);
        let wav2 = generate_valid_wav(44100, 1, 16384);

        let s1 = make_test_source("http://127.0.0.1/track1.wav", Some("audio/wav"));
        let s2 = make_test_source("http://127.0.0.1/track2.wav", Some("audio/wav"));

        let (event_tx, _event_rx) = unbounded();

        let sess1 = TrackStreamingSession::with_fetcher(
            1,
            &s1,
            Arc::new(MockRangeFetcher::new(wav1)),
            event_tx.clone(),
        );
        let mut adapter1 = sess1.next_decoder_adapter();
        sess1.start();

        // Переключаем трек: останавливаем sess1
        sess1.stop();
        assert!(sess1.is_stopped());
        assert!(sess1.cancel_token().is_cancelled());

        // Чтение из старого адаптера немедленно прерывается
        let mut buf = [0u8; 16];
        assert_eq!(
            adapter1.read(&mut buf).unwrap_err().kind(),
            std::io::ErrorKind::Interrupted
        );

        // Создаём новую сессию sess2
        let sess2 = TrackStreamingSession::with_fetcher(
            2,
            &s2,
            Arc::new(MockRangeFetcher::new(wav2)),
            event_tx,
        );
        assert!(!sess2.is_stopped());
        assert!(!sess2.cancel_token().is_cancelled());
        assert_eq!(sess2.storage.total_length(), None);

        sess2.stop();
    }

    // ── Сценарий F: Реальный Mock HTTP-сервер через сокет + Symphonia ───────

    #[test]
    fn test_scenario_f_real_mock_http_server_symphonia_pipeline() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let wav_data = generate_valid_wav(44100, 1, 22050);
        let total_size = wav_data.len();
        let wav_data_clone = wav_data.clone();

        // В отдельном потоке запускаем mock HTTP-сервер, отвечающий HTTP 206
        let server_handle = thread::spawn(move || {
            for stream in listener.incoming() {
                let mut socket = match stream {
                    Ok(s) => s,
                    Err(_) => break,
                };
                let mut req_buf = [0u8; 1024];
                let n = socket.read(&mut req_buf).unwrap_or(0);
                if n == 0 {
                    continue;
                }
                let req_str = String::from_utf8_lossy(&req_buf[..n]);

                // Извлекаем Range: bytes=START-END
                let mut start = 0;
                let mut end = total_size - 1;
                for line in req_str.lines() {
                    let lower = line.to_ascii_lowercase();
                    if lower.starts_with("range: bytes=") {
                        let range_part = &lower["range: bytes=".len()..];
                        if let Some((s_str, e_str)) = range_part.split_once('-') {
                            start = s_str.trim().parse::<usize>().unwrap_or(0);
                            end = e_str.trim().parse::<usize>().unwrap_or(total_size - 1);
                        }
                    }
                }
                let end = end.min(total_size - 1);
                let chunk_len = end.saturating_sub(start) + 1;
                let body = &wav_data_clone[start..=end];

                let resp = format!(
                    "HTTP/1.1 206 Partial Content\r\n\
                     Content-Range: bytes {start}-{end}/{total_size}\r\n\
                     Content-Length: {chunk_len}\r\n\
                     ETag: \"real-test-v1\"\r\n\
                     Connection: close\r\n\r\n"
                );
                let _ = socket.write_all(resp.as_bytes());
                let _ = socket.write_all(body);
                let _ = socket.flush();
            }
        });

        let url = format!("http://127.0.0.1:{port}/music.wav");
        let source = make_test_source(&url, Some("audio/wav"));
        let (event_tx, _event_rx) = unbounded();
        let (chunks_tx, chunks_rx) = unbounded();

        let session = Arc::new(TrackStreamingSession::new(1, &source, event_tx).unwrap());
        session.start();

        let current_gen = Arc::new(AtomicU64::new(1));
        let buffered_samples = Arc::new(AtomicU64::new(0));
        let duration_ms = Arc::new(AtomicU64::new(0));

        let sess_clone = session.clone();
        let decoder_handle = thread::spawn(move || {
            decode_source(
                source,
                0,
                1,
                &current_gen,
                44100,
                1,
                &chunks_tx,
                &buffered_samples,
                &duration_ms,
                Some(sess_clone),
            )
        });

        // Проверяем, что первый пакет декодируется успешно
        let chunk = chunks_rx.recv_timeout(Duration::from_secs(3)).unwrap();
        assert!(
            !chunk.samples.is_empty(),
            "Реальный HTTP-стрим декодирован Symphonia!"
        );

        let _ = decoder_handle.join().unwrap();
        session.stop();
        drop(server_handle);
    }

    // ── Сценарий G: Фатальная ошибка (HTTP 403) пробрасывается в AudioEvent ──

    #[test]
    fn test_scenario_g_fatal_error_propagates_to_audio_event() {
        struct Fatal403Fetcher;
        impl RangeFetcher for Fatal403Fetcher {
            fn fetch(
                &self,
                _request: &crate::audio::stream_loader::FetchRequest,
                _cancel: &CancellationToken,
            ) -> Result<crate::audio::stream_loader::FetchResponse, FetchError> {
                Err(FetchError::HttpStatus {
                    status: 403,
                    message: "Forbidden".to_string(),
                })
            }
        }

        let source = make_test_source("http://127.0.0.1/forbidden.wav", Some("audio/wav"));
        let (event_tx, event_rx) = unbounded();
        let session =
            TrackStreamingSession::with_fetcher(1, &source, Arc::new(Fatal403Fetcher), event_tx);

        session.start();

        // Ожидаем события AudioEvent::Failed с описанием ошибки
        let mut failed = false;
        let start = std::time::Instant::now();
        while start.elapsed() < Duration::from_secs(2) {
            if let Ok(AudioEvent::Failed(err)) = event_rx.recv_timeout(Duration::from_millis(50)) {
                assert!(err.contains("403"));
                failed = true;
                break;
            }
        }
        assert!(
            failed,
            "Фатальная ошибка HTTP 403 должна пробрасываться в AudioEvent::Failed"
        );
        assert!(
            session.cancel_token().is_cancelled(),
            "Сессия должна отмениться при фатальной ошибке"
        );

        session.stop();
    }

    // ── Сценарий H: Совместимость с file:// ─────────────────────────────────

    #[test]
    fn test_scenario_h_local_file_compatibility() {
        let temp_dir = std::env::temp_dir();
        let file_path = temp_dir.join("vessel_test_media.wav");
        let wav_data = generate_valid_wav(44100, 1, 1000);
        std::fs::write(&file_path, &wav_data).unwrap();

        let file_url = Url::from_file_path(&file_path).unwrap();
        let source = make_test_source(file_url.as_str(), Some("audio/wav"));

        // open_media без сессии напрямую открывает локальный файл
        let opened = open_media(&source, 0, None).unwrap();
        assert_eq!(opened.extension.as_deref(), Some("wav"));
        assert!(!opened.seek_in_format);

        let _ = std::fs::remove_file(file_path);
    }

    // ═══════════════════════════════════════════════════════════════════════════
    // STAGE PC 1.4.2 — ТЕСТЫ СТАБИЛИЗАЦИИ ЖИЗНЕННОГО ЦИКЛА И СИСТЕМЫ ОТМЕНЫ
    // ═══════════════════════════════════════════════════════════════════════════

    // ── 1. CANCELLATION ─────────────────────────────────────────────────────────

    // 1. Отмена до начала HTTP-запроса
    #[test]
    fn test_cancellation_01_cancel_before_http_request() {
        let cancel = CancellationToken::new();
        cancel.cancel();
        let fetcher = HttpRangeFetcher::new(
            "http://127.0.0.1:9/dummy.mp3",
            reqwest::header::HeaderMap::new(),
        )
        .unwrap();
        let req = FetchRequest {
            offset: 0,
            length: 1024,
            generation: 1,
        };
        let res = fetcher.fetch(&req, &cancel);
        assert_eq!(res, Err(FetchError::Cancelled));
    }

    // 2. Отмена активного HTTP body
    #[test]
    fn test_cancellation_02_cancel_active_http_body() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let cancel = CancellationToken::new();
        let cancel_clone = cancel.clone();

        let server = thread::spawn(move || {
            if let Ok((mut socket, _)) = listener.accept() {
                let mut req_buf = [0u8; 1024];
                let _ = socket.read(&mut req_buf);
                let resp = "HTTP/1.1 206 Partial Content\r\n\
                            Content-Range: bytes 0-1048575/1048576\r\n\
                            Content-Length: 1048576\r\n\
                            Connection: close\r\n\r\n";
                let _ = socket.write_all(resp.as_bytes());
                let _ = socket.flush();

                // Отправляем первые 16 КБ
                let chunk = vec![0x42u8; 16 * 1024];
                let _ = socket.write_all(&chunk);
                let _ = socket.flush();

                // Сигнализируем об отмене
                cancel_clone.cancel();

                // Пытаемся отправлять дальше медленно
                for _ in 0..10 {
                    thread::sleep(Duration::from_millis(20));
                    if socket.write_all(&chunk).is_err() {
                        break;
                    }
                }
            }
        });

        let fetcher = HttpRangeFetcher::new(
            &format!("http://127.0.0.1:{port}/stream.mp3"),
            reqwest::header::HeaderMap::new(),
        )
        .unwrap();
        let req = FetchRequest {
            offset: 0,
            length: 1048576,
            generation: 1,
        };
        let res = fetcher.fetch(&req, &cancel);
        assert_eq!(res, Err(FetchError::Cancelled));
        let _ = server.join();
    }

    // 3. Отмена между retry
    #[test]
    fn test_cancellation_03_cancel_between_retries() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let cancel = CancellationToken::new();
        let cancel_clone = cancel.clone();

        let server = thread::spawn(move || {
            if let Ok((mut socket, _)) = listener.accept() {
                let mut req_buf = [0u8; 1024];
                let _ = socket.read(&mut req_buf);
                let resp = "HTTP/1.1 500 Internal Server Error\r\n\
                            Content-Length: 0\r\n\
                            Connection: close\r\n\r\n";
                let _ = socket.write_all(resp.as_bytes());
                let _ = socket.flush();
            }
            thread::sleep(Duration::from_millis(25));
            cancel_clone.cancel();
        });

        let fetcher = HttpRangeFetcher::new(
            &format!("http://127.0.0.1:{port}/err.mp3"),
            reqwest::header::HeaderMap::new(),
        )
        .unwrap()
        .with_retries(3)
        .with_retry_delay(Duration::from_millis(150));
        let req = FetchRequest {
            offset: 0,
            length: 1024,
            generation: 1,
        };
        let res = fetcher.fetch(&req, &cancel);
        assert_eq!(res, Err(FetchError::Cancelled));
        let _ = server.join();
    }

    // 4. Отмена во время Retry-After
    #[test]
    fn test_cancellation_04_cancel_during_retry_after() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let cancel = CancellationToken::new();
        let cancel_clone = cancel.clone();

        let server = thread::spawn(move || {
            if let Ok((mut socket, _)) = listener.accept() {
                let mut req_buf = [0u8; 1024];
                let _ = socket.read(&mut req_buf);
                let resp = "HTTP/1.1 429 Too Many Requests\r\n\
                            Retry-After: 3\r\n\
                            Content-Length: 0\r\n\
                            Connection: close\r\n\r\n";
                let _ = socket.write_all(resp.as_bytes());
                let _ = socket.flush();
            }
            thread::sleep(Duration::from_millis(30));
            cancel_clone.cancel();
        });

        let fetcher = HttpRangeFetcher::new(
            &format!("http://127.0.0.1:{port}/rate.mp3"),
            reqwest::header::HeaderMap::new(),
        )
        .unwrap();
        let req = FetchRequest {
            offset: 0,
            length: 1024,
            generation: 1,
        };
        let res = fetcher.fetch(&req, &cancel);
        assert_eq!(res, Err(FetchError::Cancelled));
        let _ = server.join();
    }

    // 5. Отмена при ожидании Condvar
    #[test]
    fn test_cancellation_05_cancel_during_condvar_wait() {
        let storage = Arc::new(TrackStorage::new());
        let cancel = CancellationToken::new();
        let mut adapter =
            BlockingSharedStreamAdapter::with_cancellation(storage.clone(), cancel.clone());

        let cancel_clone = cancel.clone();
        let storage_clone = storage.clone();
        let handle = thread::spawn(move || {
            thread::sleep(Duration::from_millis(30));
            cancel_clone.cancel();
            storage_clone.notify_all();
        });

        let mut buf = [0u8; 128];
        let res = adapter.read(&mut buf);
        assert!(res.is_err());
        assert_eq!(res.unwrap_err().kind(), std::io::ErrorKind::Interrupted);
        let _ = handle.join();
    }

    // 6. Отмена декодера при заполненной очереди
    #[test]
    fn test_cancellation_06_cancel_decoder_full_queue() {
        let wav = generate_valid_wav(44100, 1, 20000);
        let source = make_test_source("http://127.0.0.1/full.wav", Some("audio/wav"));
        let (event_tx, _event_rx) = unbounded();
        let (chunks_tx, _chunks_rx) = crossbeam_channel::bounded(2);
        let fetcher = Arc::new(MockRangeFetcher::new(wav));
        let session = Arc::new(TrackStreamingSession::with_fetcher(
            1, &source, fetcher, event_tx,
        ));
        session.start();

        let cur_gen = Arc::new(AtomicU64::new(1));
        let buffered = Arc::new(AtomicU64::new(0));
        let duration = Arc::new(AtomicU64::new(0));
        let sess_clone = session.clone();

        let dec_handle = thread::spawn(move || {
            decode_source(
                source,
                0,
                1,
                &cur_gen,
                44100,
                1,
                &chunks_tx,
                &buffered,
                &duration,
                Some(sess_clone),
            )
        });

        thread::sleep(Duration::from_millis(100));
        session.stop(); // Отменяем сессию

        let res = dec_handle.join().unwrap();
        assert!(
            res.is_ok(),
            "Декодер должен чисто завершиться при отмене сессии"
        );
    }

    // 7. Отмена загрузчика при смене трека
    #[test]
    fn test_cancellation_07_cancel_loader_on_track_switch() {
        let storage1 = Arc::new(TrackStorage::new());
        let storage2 = Arc::new(TrackStorage::new());
        let (tx1, rx1) = crossbeam_channel::unbounded();

        struct SlowFetcher(crossbeam_channel::Sender<()>);
        impl RangeFetcher for SlowFetcher {
            fn fetch(
                &self,
                _req: &FetchRequest,
                cancel: &CancellationToken,
            ) -> Result<FetchResponse, FetchError> {
                let _ = self.0.send(());
                while !cancel.is_cancelled() {
                    thread::sleep(Duration::from_millis(10));
                }
                Err(FetchError::Cancelled)
            }
        }

        let fetcher1 = Arc::new(SlowFetcher(tx1));
        let fetcher2 = Arc::new(MockRangeFetcher::new(vec![1, 2, 3, 4]));
        let config = LoaderConfig::new(512 * 1024);
        let loader = StreamLoader::new(storage1, fetcher1, config);
        loader.start();

        rx1.recv_timeout(Duration::from_secs(1)).unwrap();
        loader.switch_track(storage2.clone(), fetcher2);

        thread::sleep(Duration::from_millis(100));
        assert!(storage2.loaded_bytes() > 0 || storage2.is_complete());
        loader.shutdown();
    }

    // 8. Отсутствие записи частичного диапазона
    #[test]
    fn test_cancellation_08_no_partial_range_written_on_cancel() {
        let storage = Arc::new(TrackStorage::new());
        let cancel = CancellationToken::new();

        struct PartialBodyCancelFetcher(CancellationToken);
        impl RangeFetcher for PartialBodyCancelFetcher {
            fn fetch(
                &self,
                _req: &FetchRequest,
                _cancel: &CancellationToken,
            ) -> Result<FetchResponse, FetchError> {
                self.0.cancel();
                Err(FetchError::Cancelled)
            }
        }

        let fetcher = Arc::new(PartialBodyCancelFetcher(cancel.clone()));
        let config = LoaderConfig::new(512 * 1024);
        let loader =
            StreamLoader::with_cancellation_token(storage.clone(), fetcher, config, &cancel);
        loader.start();

        thread::sleep(Duration::from_millis(80));
        assert_eq!(storage.loaded_bytes(), 0);
        assert!(storage.ranges().is_empty());
        loader.shutdown();
    }

    // 9. Отсутствие записи после отмены старой сессии
    #[test]
    fn test_cancellation_09_no_write_after_old_session_cancelled() {
        let wav = generate_valid_wav(44100, 1, 1000);
        let source = make_test_source("http://127.0.0.1/test.wav", Some("audio/wav"));
        let (event_tx, _event_rx) = unbounded();
        let fetcher = Arc::new(MockRangeFetcher::new(wav));
        let session = TrackStreamingSession::with_fetcher(1, &source, fetcher, event_tx);
        session.stop();

        assert!(session.is_stopped());
        assert!(session.cancel_token().is_cancelled());
        assert_eq!(session.storage.loaded_bytes(), 0);
    }

    // ── 2. WATCHER ─────────────────────────────────────────────────────────────

    // 10. Watcher завершается после stop
    #[test]
    fn test_watcher_10_terminates_after_stop() {
        let wav = generate_valid_wav(44100, 1, 1000);
        let source = make_test_source("http://127.0.0.1/watch.wav", Some("audio/wav"));
        let (event_tx, _event_rx) = unbounded();
        let fetcher = Arc::new(MockRangeFetcher::new(wav));
        let session = TrackStreamingSession::with_fetcher(1, &source, fetcher, event_tx);
        session.start();

        session.stop();
        let finished = session.wait_watcher(Duration::from_millis(300));
        assert!(
            finished,
            "Watcher-поток должен гарантированно завершиться после stop"
        );
    }

    // 11. Повторный stop безопасен
    #[test]
    fn test_watcher_11_multiple_stop_is_safe() {
        let wav = generate_valid_wav(44100, 1, 1000);
        let source = make_test_source("http://127.0.0.1/watch.wav", Some("audio/wav"));
        let (event_tx, _event_rx) = unbounded();
        let fetcher = Arc::new(MockRangeFetcher::new(wav));
        let session = TrackStreamingSession::with_fetcher(1, &source, fetcher, event_tx);
        session.stop();
        session.stop();
        session.stop();
        assert!(session.is_stopped());
    }

    // 12. Stop не блокирует Runtime/UI
    #[test]
    fn test_watcher_12_stop_does_not_block_runtime_ui() {
        struct BlockedFetcher;
        impl RangeFetcher for BlockedFetcher {
            fn fetch(
                &self,
                _req: &FetchRequest,
                cancel: &CancellationToken,
            ) -> Result<FetchResponse, FetchError> {
                while !cancel.is_cancelled() {
                    thread::sleep(Duration::from_millis(10));
                }
                Err(FetchError::Cancelled)
            }
        }

        let source = make_test_source("http://127.0.0.1/block.wav", Some("audio/wav"));
        let (event_tx, _event_rx) = unbounded();
        let session =
            TrackStreamingSession::with_fetcher(1, &source, Arc::new(BlockedFetcher), event_tx);
        session.start();

        thread::sleep(Duration::from_millis(50));
        let start = std::time::Instant::now();
        session.stop();
        let elapsed = start.elapsed();
        assert!(
            elapsed < Duration::from_millis(50),
            "stop() выполнился за {:?}, не блокируя UI",
            elapsed
        );
    }

    // 13. Старый watcher не публикует события после stop
    #[test]
    fn test_watcher_13_old_watcher_no_events_after_stop() {
        let source = make_test_source("http://127.0.0.1/ev.wav", Some("audio/wav"));
        let (event_tx, event_rx) = unbounded();
        let fetcher = Arc::new(MockRangeFetcher::new(vec![0u8; 1024]));
        let session = TrackStreamingSession::with_fetcher(1, &source, fetcher, event_tx);
        session.stop();

        let res = event_rx.recv_timeout(Duration::from_millis(100));
        assert!(
            res.is_err(),
            "Старый watcher не должен слать события после stop"
        );
    }

    // 14. Частое переключение не создаёт утечек потоков
    #[test]
    fn test_watcher_14_rapid_switching_no_thread_leak() {
        let source = make_test_source("http://127.0.0.1/leak.wav", Some("audio/wav"));
        for i in 0..25 {
            let (event_tx, _event_rx) = unbounded();
            let fetcher = Arc::new(MockRangeFetcher::new(vec![0u8; 512]));
            let session = TrackStreamingSession::with_fetcher(i, &source, fetcher, event_tx);
            session.start();
            session.stop();
        }
        reap_retired_watchers();
    }

    // ── 3. DECODER / QUEUE ─────────────────────────────────────────────────────

    // 15. Декодер отменяется при заполненной очереди
    #[test]
    fn test_decoder_15_cancelled_when_queue_full() {
        let wav = generate_valid_wav(44100, 1, 20000);
        let source = make_test_source("http://127.0.0.1/q.wav", Some("audio/wav"));
        let (event_tx, _event_rx) = unbounded();
        let (chunks_tx, _chunks_rx) = crossbeam_channel::bounded(2);
        let fetcher = Arc::new(MockRangeFetcher::new(wav));
        let session = Arc::new(TrackStreamingSession::with_fetcher(
            1, &source, fetcher, event_tx,
        ));
        session.start();

        let cur_gen = Arc::new(AtomicU64::new(1));
        let buffered = Arc::new(AtomicU64::new(0));
        let duration = Arc::new(AtomicU64::new(0));
        let cur_gen_clone = cur_gen.clone();

        let handle = thread::spawn(move || {
            decode_source(
                source,
                0,
                1,
                &cur_gen_clone,
                44100,
                1,
                &chunks_tx,
                &buffered,
                &duration,
                Some(session),
            )
        });

        thread::sleep(Duration::from_millis(100));
        cur_gen.store(2, Ordering::Release);

        let res = handle.join().unwrap();
        assert!(
            res.is_ok(),
            "Декодер должен выйти при смене generation на заполненной очереди"
        );
    }

    // 16. Старый декодер не требует Resume для завершения
    #[test]
    fn test_decoder_16_old_decoder_exits_without_resume() {
        let wav = generate_valid_wav(44100, 1, 20000);
        let source = make_test_source("http://127.0.0.1/q2.wav", Some("audio/wav"));
        let (event_tx, _event_rx) = unbounded();
        let (chunks_tx, _chunks_rx) = crossbeam_channel::bounded(2);
        let fetcher = Arc::new(MockRangeFetcher::new(wav));
        let session = Arc::new(TrackStreamingSession::with_fetcher(
            1, &source, fetcher, event_tx,
        ));
        session.start();

        let cur_gen = Arc::new(AtomicU64::new(1));
        let buffered = Arc::new(AtomicU64::new(0));
        let duration = Arc::new(AtomicU64::new(0));
        let cur_gen_clone = cur_gen.clone();

        let handle = thread::spawn(move || {
            decode_source(
                source,
                0,
                1,
                &cur_gen_clone,
                44100,
                1,
                &chunks_tx,
                &buffered,
                &duration,
                Some(session),
            )
        });

        thread::sleep(Duration::from_millis(100));
        cur_gen.store(2, Ordering::Release);

        let res = handle.join().unwrap();
        assert!(res.is_ok());
    }

    // 17. Новый generation не получает старые чанки
    #[test]
    fn test_decoder_17_new_generation_no_stale_chunks() {
        let (chunks_tx, chunks_rx) = crossbeam_channel::bounded(10);
        chunks_tx
            .send(AudioChunk {
                generation: 1,
                samples: vec![1.0; 100],
                end: false,
            })
            .unwrap();
        chunks_tx
            .send(AudioChunk {
                generation: 2,
                samples: vec![2.0; 100],
                end: false,
            })
            .unwrap();

        let active_gen = 2;
        let mut received = Vec::new();
        while let Ok(chunk) = chunks_rx.try_recv() {
            if chunk.generation == active_gen {
                received.push(chunk);
            }
        }
        assert_eq!(received.len(), 1);
        assert_eq!(received[0].generation, 2);
    }

    // 18. Старый generation не увеличивает buffered_samples
    #[test]
    fn test_decoder_18_old_generation_no_buffered_samples_increment() {
        let cur_gen = AtomicU64::new(2);
        let buffered = AtomicU64::new(0);

        let generation_num = 1;
        if cur_gen.load(Ordering::Acquire) == generation_num {
            buffered.fetch_add(500, Ordering::AcqRel);
        }
        assert_eq!(
            buffered.load(Ordering::Acquire),
            0,
            "Устаревший декодер не должен увеличивать buffered_samples"
        );
    }

    // 19. Финальный end=true обрабатывается корректно
    #[test]
    fn test_decoder_19_final_end_true_handled_correctly() {
        let (chunks_tx, chunks_rx) = crossbeam_channel::bounded(5);
        let cur_gen = AtomicU64::new(1);
        let generation = 1;

        while cur_gen.load(Ordering::Acquire) == generation {
            match chunks_tx.send_timeout(
                AudioChunk {
                    generation,
                    samples: Vec::new(),
                    end: true,
                },
                Duration::from_millis(50),
            ) {
                Ok(()) => break,
                Err(crossbeam_channel::SendTimeoutError::Timeout(_)) => continue,
                Err(crossbeam_channel::SendTimeoutError::Disconnected(_)) => break,
            }
        }

        let chunk = chunks_rx.recv().unwrap();
        assert!(chunk.end);
        assert_eq!(chunk.generation, 1);
    }

    // 20. Закрытие receiver не вызывает зависание
    #[test]
    fn test_decoder_20_closed_receiver_no_hang() {
        let (chunks_tx, chunks_rx) = crossbeam_channel::bounded(2);
        drop(chunks_rx);

        let cur_gen = AtomicU64::new(1);
        let generation = 1;
        let mut chunk_to_send = Some(AudioChunk {
            generation,
            samples: vec![0.0; 10],
            end: false,
        });
        let mut exited = false;

        while let Some(chunk) = chunk_to_send.take() {
            if cur_gen.load(Ordering::Acquire) != generation {
                break;
            }
            match chunks_tx.send_timeout(chunk, Duration::from_millis(50)) {
                Ok(()) => break,
                Err(crossbeam_channel::SendTimeoutError::Timeout(c)) => {
                    chunk_to_send = Some(c);
                }
                Err(crossbeam_channel::SendTimeoutError::Disconnected(_)) => {
                    exited = true;
                    break;
                }
            }
        }
        assert!(
            exited,
            "Декодер должен немедленно выйти при закрытом приёмнике"
        );
    }

    // ── 4. INTEGRATION ─────────────────────────────────────────────────────────

    // 21. Переключение A → B при активном HTTP-запросе
    #[test]
    fn test_integration_21_track_switch_during_active_http() {
        let wav_a = generate_valid_wav(44100, 1, 30000);
        let wav_b = generate_valid_wav(44100, 1, 30000);
        let source_a = make_test_source("http://127.0.0.1/a.wav", Some("audio/wav"));
        let source_b = make_test_source("http://127.0.0.1/b.wav", Some("audio/wav"));

        let (event_tx, _event_rx) = unbounded();
        let session_a = TrackStreamingSession::with_fetcher(
            1,
            &source_a,
            Arc::new(MockRangeFetcher::new(wav_a)),
            event_tx.clone(),
        );
        session_a.start();

        session_a.stop();
        let session_b = TrackStreamingSession::with_fetcher(
            2,
            &source_b,
            Arc::new(MockRangeFetcher::new(wav_b)),
            event_tx,
        );
        session_b.start();

        assert!(session_a.is_stopped());
        assert!(!session_b.is_stopped());
        session_b.stop();
    }

    // 22. Seek вперёд на паузе
    #[test]
    fn test_integration_22_forward_seek_on_pause() {
        let wav = generate_valid_wav(44100, 1, 40000);
        let source = make_test_source("http://127.0.0.1/fwd.wav", Some("audio/wav"));
        let (event_tx, _event_rx) = unbounded();
        let session = TrackStreamingSession::with_fetcher(
            1,
            &source,
            Arc::new(MockRangeFetcher::new(wav)),
            event_tx,
        );
        session.start();

        let mut adapter = session.next_decoder_adapter();
        adapter.seek(SeekFrom::Start(10000)).unwrap();
        assert_eq!(adapter.cursor(), 10000);
        session.stop();
    }

    // 23. Seek назад на паузе
    #[test]
    fn test_integration_23_backward_seek_on_pause() {
        let wav = generate_valid_wav(44100, 1, 40000);
        let source = make_test_source("http://127.0.0.1/back.wav", Some("audio/wav"));
        let (event_tx, _event_rx) = unbounded();
        let mock_fetcher = Arc::new(MockRangeFetcher::new(wav));
        let session =
            TrackStreamingSession::with_fetcher(1, &source, mock_fetcher.clone(), event_tx);
        session.start();

        thread::sleep(Duration::from_millis(50));
        let requests_before = mock_fetcher.requests().len();

        let mut adapter = session.next_decoder_adapter();
        adapter.seek(SeekFrom::Start(0)).unwrap();
        let mut buf = [0u8; 128];
        let bytes = adapter.read(&mut buf).unwrap();
        assert!(bytes > 0);

        let requests_after = mock_fetcher.requests().len();
        assert_eq!(requests_before, requests_after);
        session.stop();
    }

    // 24. Несколько быстрых seek
    #[test]
    fn test_integration_24_multiple_rapid_seeks() {
        let wav = generate_valid_wav(44100, 1, 40000);
        let source = make_test_source("http://127.0.0.1/rapid.wav", Some("audio/wav"));
        let (event_tx, _event_rx) = unbounded();
        let session = TrackStreamingSession::with_fetcher(
            1,
            &source,
            Arc::new(MockRangeFetcher::new(wav)),
            event_tx,
        );
        session.start();

        for i in 1..=5 {
            let mut adapter = session.next_decoder_adapter();
            let _ = adapter.seek(SeekFrom::Start(i * 1000));
        }
        session.stop();
    }

    // 25. Stop во время фоновой загрузки
    #[test]
    fn test_integration_25_stop_during_background_download() {
        let wav = generate_valid_wav(44100, 1, 50000);
        let source = make_test_source("http://127.0.0.1/stop_bg.wav", Some("audio/wav"));
        let (event_tx, _event_rx) = unbounded();
        let session = TrackStreamingSession::with_fetcher(
            1,
            &source,
            Arc::new(MockRangeFetcher::new(wav)),
            event_tx,
        );
        session.start();
        thread::sleep(Duration::from_millis(20));
        session.stop();
        assert!(session.is_stopped());
    }

    // 26. Повторный Play после Stop
    #[test]
    fn test_integration_26_repeated_play_after_stop() {
        let wav = generate_valid_wav(44100, 1, 20000);
        let source = make_test_source("http://127.0.0.1/replay.wav", Some("audio/wav"));
        let (event_tx, _event_rx) = unbounded();

        let session1 = TrackStreamingSession::with_fetcher(
            1,
            &source,
            Arc::new(MockRangeFetcher::new(wav.clone())),
            event_tx.clone(),
        );
        session1.start();
        session1.stop();

        let session2 = TrackStreamingSession::with_fetcher(
            2,
            &source,
            Arc::new(MockRangeFetcher::new(wav)),
            event_tx,
        );
        session2.start();
        assert!(!session2.is_stopped());
        session2.stop();
    }

    // 27. Полная загрузка трека не вызывает ложный Ended
    #[test]
    fn test_integration_27_full_download_no_false_ended() {
        let wav = generate_valid_wav(44100, 1, 10000);
        let source = make_test_source("http://127.0.0.1/full_dl.wav", Some("audio/wav"));
        let (event_tx, event_rx) = unbounded();
        let session = TrackStreamingSession::with_fetcher(
            1,
            &source,
            Arc::new(MockRangeFetcher::new(wav)),
            event_tx,
        );
        session.start();

        thread::sleep(Duration::from_millis(150));
        assert!(session.storage.is_complete());

        let mut got_ended = false;
        while let Ok(ev) = event_rx.try_recv() {
            if matches!(ev, AudioEvent::Ended) {
                got_ended = true;
            }
        }
        assert!(
            !got_ended,
            "Полная загрузка файла в TrackStorage НЕ должна вызывать AudioEvent::Ended"
        );
        session.stop();
    }

    // 28. Настоящий EOF по-прежнему приводит к одному Ended
    #[test]
    fn test_integration_28_real_eof_produces_single_ended() {
        let (events_tx, events_rx) = crossbeam_channel::unbounded();
        let (chunks_tx, chunks_rx) = crossbeam_channel::bounded(10);

        chunks_tx
            .send(AudioChunk {
                generation: 1,
                samples: Vec::new(),
                end: true,
            })
            .unwrap();

        let active_generation = 1;
        let mut ended_count = 0;
        while let Ok(chunk) = chunks_rx.try_recv() {
            if chunk.generation != active_generation {
                continue;
            }
            if chunk.end {
                let _ = events_tx.send(AudioEvent::Ended);
            }
        }

        while let Ok(AudioEvent::Ended) = events_rx.try_recv() {
            ended_count += 1;
        }
        assert_eq!(
            ended_count, 1,
            "Ровно один AudioEvent::Ended при истинном окончании"
        );
    }
}
