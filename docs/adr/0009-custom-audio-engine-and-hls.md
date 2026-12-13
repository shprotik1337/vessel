# ADR-0009: Собственный аудиодвижок (`CPAL` + `Symphonia` + `HttpRangeSource`) и верифицированный `ffmpeg.exe`

**Статус:** восстановлено  
**Дата:** 2026-12-12

## Контекст и проблема
Встроенный HTML5 `<audio>` в WebView2 зависит от кодеков системы, не даёт точного программного эквалайзера/AGC/кроссфейда без просадок, не поддерживает единый SSRF-безопасный HTTP-пул (`PublicOnlyDnsResolver`) и не позволяет гибко управлять 512-КиБ байтовой буферизацией и сегментами HLS поверх relay-потоков. Одновременно оффлайн-конвертация скачанных треков требует внешней утилиты `ffmpeg.exe` без риска binary planting (`apps/vessel-gui/src-tauri/src/commands/downloads.rs:351-394`).

## Рассмотренные варианты
| Вариант | Плюсы | Минусы |
|---|---|---|
| HTML5 `<audio>` / WebAudio внутри WebView | Минимум Rust-кода | Проблемы с FLAC/ALAC/Opus/HLS через прокси-заголовки, утечка сетевых запросов мимо `PublicOnlyDnsResolver` |
| Внешний плеер (libmpv / VLC) | Готовые декодеры | Лишние нативные DLL/лицензии, сложнее интегрировать кастомный эквалайзер и поколенную отмену буфера |
| Свой конвейер `AudioEngine` (`cpal` 0.18 + `symphonia` 0.6 + `HttpRangeSource` + `src/audio/hls/`) + bundled `ffmpeg.exe` со сверкой SHA-256 | Zero-lock DSP/эквалайзер/кроссфейд, единый SSRF-безопасный пул чанков `512 KiB`, мгновенная отмена по `generation`, защита от подмены `ffmpeg.exe` | Сложный код перемотки/таймаутов; протухшая ссылка relay требует переполучения на уровне `Runtime` (`BUG-3` закрыт в `src/runtime/playback.rs`) |

## Решение
1. Вывод звука реализован в `AudioEngine` (`src/audio/engine.rs:39-100`) через `cpal` и bounded `crossbeam_channel` (`AUDIO_CHUNKS = 128`) без блокировок `Mutex` в audio callback, с отменой прелоада `SharedTrackBuffer` через поколение `generation` и `PreloadSession::cancel` при `Drop` (`src/audio/engine.rs:27-37`).
2. Сетевой источник `HttpRangeSource` (`src/audio/http_source.rs:20,56,68,495-616`) читает `512 KiB` чанки через `shared_audio_http_client()` с `PublicOnlyDnsResolver`, поддерживает HLS (`src/audio/hls/`) и выставляет `blocked_from` при ответах `403`/`404`/`410`.
3. Для обработки скачиваемых файлов поставляется `resources/ffmpeg.exe` (`apps/vessel-gui/src-tauri/tauri.conf.json:37`), который запускается строго из каталога приложения после проверки SHA-256 по `BUNDLED_FFMPEG_SHA256` (`apps/vessel-gui/src-tauri/src/commands/downloads.rs:351-394`).

## Критерии проверки
1. Unit-тесты `audio/tests.rs` и `audio/hls/tests.rs` проходят без физического аудиовыхода.
2. `resolve_ffmpeg_path()` отклоняет бинарники вне каталога установки и при несовпадении SHA-256 (`apps/vessel-gui/src-tauri/src/commands/downloads.rs:355-382`).

## Последствия
- (+) Полный контроль над буферизацией, эквалайзером, кроссфейдом и безопасностью сетевых потоков.
- (-) При истечении TTL временной relay-ссылки при перемотке длинного трека требуется переполучение `PlaybackSource` на уровне `Runtime` — реализовано в `Runtime::try_recover_expired_stream` (`src/runtime/playback.rs`; **`BUG-3`** закрыт в `TASKS.md`).

## Для владельца простыми словами
Музыка играет не через движок браузера, а через собственный высокопроизводительный аудиодвижок на Rust — поэтому работают FLAC/HLS, плавный кроссфейд, точный эквалайзер и защита сети. Приложенный `ffmpeg.exe` перед запуском проверяется по контрольной сумме, чтобы его нельзя было подменить.
