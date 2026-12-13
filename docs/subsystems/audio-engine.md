# Подсистема: Аудиодвижок (`src/audio/`)

## 1. Зачем нужна
Обеспечивает бесшовное сетевое и локальное воспроизведение аудио в реальном времени (MP3, FLAC, AAC/M4A, OGG/Opus, WAV, HLS), перемотку по байтовым диапазонам (`Range`), программный эквалайзер, нормализацию громкости (AGC), изменение скорости и кроссфейд.

## 2. Границы подсистемы
- **Вход:** `PlaybackSource` (URL + HTTP-заголовки или локальный `file://`, флаг `supports_range`, `duration_ms`) из `src/runtime/playback.rs`.
- **Выход:** поток PCM в системное устройство вывода (`cpal`) + штампованные события состояния (`AudioEvent`: прогресс, буфер, завершение трека, ошибки декодера/источника) для `Runtime`.
- **Зависимости (feature `desktop-client`):** опциональные `cpal` (`"0.18"`), `symphonia` (`"0.6"`) в `Cargo.toml`, общий пул `shared_audio_http_client()` с `PublicOnlyDnsResolver` (`src/audio/http_source.rs`), подсистема HLS (`src/audio/hls/`).

## 3. Внутреннее устройство
- **`AudioEngine` (`src/audio/engine.rs:39-100`):** создаёт системный аудиопоток `build_stream` без блокировок в audio-callback (обмен через bounded `crossbeam_channel` `AUDIO_CHUNKS = 128`, атомики `generation`, `paused`, `volume`, `played_samples`, `buffered_samples`, `crossfade_ms`, `agc_enabled`, `speed_rate`).
- **`PreloadSession` (`src/audio/engine.rs:27-37`):** владеет фоновым потоком прелоада `SharedTrackBuffer` и выставляет `cancel = true` при `Drop` (смена трека или остановка).
- **`HttpRangeSource` (`src/audio/http_source.rs:20,68,495-575`):** загружает удалённые потоки чанками (`HTTP_CHUNK_BYTES = 512 * 1024`) через `fetch_chunk_bytes_with_stream` с клэмпингом конца `end <= total_length - 1`, проверкой полноты чанка против `Content-Length` (ретрай `UnexpectedEof` вместо ложного EOF), per-chunk таймаутом `25s` без обрыва длинных `200 OK` потоков и отслеживанием `blocked_from: AtomicU64`.
- **HLS (`src/audio/hls/`):** разбор m3u8-манифестов (`manifest.rs`), сегментный источник (`source.rs`) и детектор формата (`sniff.rs`).
- **Эквалайзер и DSP (`src/audio/equalizer.rs`, `src/audio/convert.rs`):** `SharedEqualizer` и предусилитель `preamp_db` без выделений памяти на аудио-потоке.

## 4. Инварианты
- **`INV-AUD-1` (Zero-lock audio callback):** звуковой callback `cpal` никогда не захватывает пользовательские `Mutex` на горячем пути — управление громкостью, паузой, поколениями и DSP идёт через lock-free атомики и bounded-каналы (`src/audio/engine.rs:92`).
- **`INV-AUD-2` (Отмена по поколению `generation`):** при переключении/перемотке трека `generation` инкрементируется, а старая `PreloadSession` отменяется через `AtomicBool` при `Drop`, исключая смешивание чанков разных треков (`src/audio/engine.rs:27-37,46`).
- **`INV-AUD-3` (Единый DNS/SSRF-безопасный HTTP-пул):** сетевой источник использует только `shared_audio_http_client()` с `PublicOnlyDnsResolver` и keep-alive, запрещая произвольные запросы во внутреннюю сеть пользователя (`src/audio/http_source.rs`, `src/config.rs:226-319`).
- **`INV-AUD-4` (Отсутствие шторма ретраев):** при фатальных ответах (`403`/`404`/`410`) источник фиксирует блокировку диапазона (`blocked_from`, `src/audio/http_source.rs:68,551-553`) и завершает буферизацию честной ошибкой в UI.

## 5. Известные проблемы и долги
- Прозрачное переполучение истёкшего relay/YouTube источника при `401`/`403`/`410`/обрыве реализовано в `Runtime::try_recover_expired_stream` (`src/runtime/playback.rs`, `BUG-3` закрыт); `auto_cache` отменяется при смене трека и запускается с задержкой `3s` после старта буферизации.
- Unit-тесты `audio/tests.rs` и `audio/hls/tests.rs` проверяют буферизацию, ресемплинг, клэмпинг и ретрай усечённого последнего чанка, и парсинг HLS без физического аудиовыхода в headless-раннере.

## 6. Открытые вопросы
- `[?]` Документировать полный список полос и пресетов `SharedEqualizer` в `src/audio/equalizer.rs` при следующей плановой ревизии DSP-модуля.
