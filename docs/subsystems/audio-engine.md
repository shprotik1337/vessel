# Подсистема: Аудиодвижок (`src/audio/`)

## 1. Зачем нужна
Обеспечивает бесшовное сетевое и локальное воспроизведение аудио в реальном времени (MP3, FLAC, AAC/M4A, OGG/Opus, WAV, HLS), перемотку по байтовым диапазонам (`Range`), программный эквалайзер, нормализацию громкости (AGC), изменение скорости и кроссфейд.

## 2. Границы подсистемы
- **Вход:** `PlaybackSource` (URL + HTTP-заголовки или локальный `file://`, флаг `supports_range`, `duration_ms`) из `src/runtime/playback.rs`.
- **Выход:** поток PCM в системное устройство вывода (`cpal`) + штампованные события состояния (`AudioEvent`: прогресс, буфер, завершение трека, ошибки декодера/источника) для `Runtime`.
- **Зависимости:** `cpal`, `symphonia` `[проверить точный декодер в Cargo.toml/decoder.rs]`, общий пул `shared_audio_http_client()` с `PublicOnlyDnsResolver` (`src/audio/http_source.rs`), подсистема HLS (`src/audio/hls/`).

## 3. Внутреннее устройство
- **`AudioEngine` (`src/audio/engine.rs:39-100`):** создаёт системный аудиопоток `build_stream` без блокировок в audio-callback (обмен через bounded `crossbeam_channel` `AUDIO_CHUNKS = 128`, атомики `generation`, `paused`, `volume`, `played_samples`, `buffered_samples`, `crossfade_ms`, `agc_enabled`, `speed_rate`).
- **`PreloadSession` (`src/audio/engine.rs:27-37`):** владеет фоновым потоком прелоада `SharedTrackBuffer` и выставляет `cancel = true` при `Drop` (смена трека или остановка).
- **`HttpRangeSource` (`src/audio/http_source.rs:495-575`):** загружает удалённые потоки чанками через `fetch_chunk_bytes_with_stream`, поддерживает последовательное чтение без `Range` (`spawn_non_range_reader`) и отслеживает недоступные участки/ошибки (`403`/`404`/`410`), предотвращая бесконечный шторм ретраев.
- **HLS (`src/audio/hls/`):** разбор m3u8-манифестов (`manifest.rs`), сегментный источник (`source.rs`) и детектор формата (`sniff.rs`).
- **Эквалайзер и DSP (`src/audio/equalizer.rs`, `src/audio/convert.rs`):** `SharedEqualizer` и предусилитель `preamp_db` без выделений памяти на аудио-потоке.

## 4. Инварианты
- **`INV-AUD-1` (Zero-lock audio callback):** звуковой callback `cpal` никогда не захватывает пользовательские `Mutex` на горячем пути — управление громкостью, паузой, поколениями и DSP идёт через lock-free атомики и bounded-каналы (`src/audio/engine.rs:92`).
- **`INV-AUD-2` (Отмена по поколению `generation`):** при переключении/перемотке трека `generation` инкрементируется, а старая `PreloadSession` отменяется через `AtomicBool` при `Drop`, исключая смешивание чанков разных треков (`src/audio/engine.rs:27-37,46`).
- **`INV-AUD-3` (Единый DNS/SSRF-безопасный HTTP-пул):** сетевой источник использует только `shared_audio_http_client()` с `PublicOnlyDnsResolver` и keep-alive, запрещая произвольные запросы во внутреннюю сеть пользователя (`src/audio/http_source.rs`, `src/config.rs`).
- **`INV-AUD-4` (Отсутствие шторма ретраев):** при фатальных ответах (`403`/`404`/`410`) источник фиксирует блокировку диапазона (`blocked_from` `[проверить точное имя поля в http_source.rs]`) и завершает буферизацию честной ошибкой в UI.

## 5. Известные проблемы и долги
- При истёкших relay-ссылках или сетевых обрывах во время перемотки на длинных потоках `HttpRangeSource` отдаёт баннер «ошибка загрузки при перемотке», что требует обновления источника проигрывания на уровне `Runtime`.
- Покрытие unit-тестами `audio/tests.rs` и `audio/hls/tests.rs` проверяет парсинг/конверсию, но не сквозной декодинг реальных кодеков в CI (нет реального аудиоустройства в headless-раннере `[проверить CI]`).

## 6. Открытые вопросы
- `[?]` Проверить точные константы размера чанка (256 KiB) и имя структуры/поля `blocked_from` в непрочитанных строках `src/audio/http_source.rs` (`1-494`).
- `[?]` Документировать полный список полос `SharedEqualizer` после чтения `src/audio/equalizer.rs`.
