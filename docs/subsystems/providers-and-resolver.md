# Подсистема: Провайдеры, `PlaybackResolver` и Server-Only граница

## 1. Зачем нужна
Унифицирует поиск, чтение коллекций/артистов/плейлистов, импорт, получение текстов и резолвинг аудиопотоков для 5 музыкальных платформ (`YouTube Music`, `SoundCloud`, `Deezer`, `Yandex Music`, `Spotify`) и локальных файлов (`Local`), жёстко отделяя клиентский бинарник от проприетарной логики обхода/дешифрования.

## 2. Границы подсистемы
- **Публичные контракты и модели:** `src/model.rs` (`ProviderKind`, `SearchProvider`, `TrackRef`, `Playlist`, `PlaybackSource`), `src/protocol.rs` (`API_PREFIX = "/api/v1"`, `UserCredentials`, DTO поиска/чартов/волны).
- **Транспорт к серверу:** `src/provider/remote.rs` (`ServerClient`).
- **Реестр провайдеров:** `src/runtime/providers.rs` (`build_registry`, `register_official_server_providers`).
- **Резолвер метаданных Spotify:** `src/runtime/playback_resolver/` (`PlaybackSourceKind`, `best_candidates`, `MatchCache`).

## 3. Внутреннее устройство
- **Граница компиляции `server-providers` (`Cargo.toml:12-22`, `apps/vessel-gui/src-tauri/Cargo.toml:11`, `src/runtime/providers.rs:135-153,238-289`):**
  - В корневом workspace `server-providers` включена по умолчанию — она компилирует `deno_core` (V8 decipher с `unsafe_use_unprotected_platform`), `rustypipe-botguard`, `yandex-music`, шифры Deezer и нативные клиенты платформ (`register_local_providers` на `src/runtime/providers.rs:155-223`, используется в тестах ядра и серверной сборке).
  - Десктопный `apps/vessel-gui/src-tauri/Cargo.toml:11` подключает `vessel-core` с `default-features = false`. В этой конфигурации локальные реализации (`register_local_providers` и `is_local_provider_enabled` на `src/runtime/providers.rs:238-248`) вырезаны `#[cfg(feature = "server-providers")]`, а `build_registry` (`135-153`) через `register_official_server_providers` (`252-289`) регистрирует 5 стриминг-провайдеров строго как `ServerProvider`.
- **Удалённый клиент (`src/config.rs:68-84,620-810`, `src/provider/remote.rs:282-305,735-951`):**
  - Поддерживает failover между до 3 сконфигурированными узлами (`VESSEL_OFFICIAL_SERVER_URL`, `_PL`, `_EU`, `src/config.rs:68-84`; переключение в `raw_send_with_failover`).
  - Метод `execute_with_failover_auth` при ответе `401` автоматически обновляет `vsl_acc_` токен через refresh-токен и однократно повторяет запрос (`src/provider/remote.rs:780-865`).
  - Заголовок `x-vessel-credentials` прикрепляется строго при `should_attach_provider_credentials(path)` (`282-287`, т.е. `/providers/*` кроме `/probe`, `/tracks/related`, `/wave/*`, `/recommendations/*`), а маршруты из `is_pre_auth_path(path)` (`290-305`) никогда не получают ни credentials, ни пользовательскую сессию (`745,771`).
- **Загрузка треков на диск (`src/provider/download.rs:15-110`):** определяет расширение строго по белому списку MIME-типов/путей и очищает зарезервированные имена Windows (`CON`, `PRN`, `AUX`, `NUL`, `COM1..9`, `LPT1..9`).
- **Spotify + `PlaybackResolver` (`src/runtime/playback_resolver/mod.rs:1-54`):** Spotify отдаёт только метаданные; настройка `wave_source` / `PlaybackSourceKind` передаётся серверу через `/api/v1/providers/spotify/playback/resolve`.
- **Вспомогательный сетевой egress вне `/api/v1`:** биографии из Wikipedia REST API (`apps/vessel-gui/src-tauri/src/commands/catalog.rs:224-246`), прямой фолбэк загрузки обложек `fetch_image_direct` (`apps/vessel-gui/src-tauri/src/lib.rs:726-848`) и эфемерные окна входа.

## 4. Инварианты
- **`INV-PRV-1` (Ноль локальных стриминг-провайдеров в клиенте):** при отключённой фиче `server-providers` ни один провайдер кроме `Local` не обращается напрямую к аудио/каталог-API платформ (`src/runtime/providers.rs:135-153,252-289`).
- **`INV-PRV-2` (Запрет leak V8 и парсеров в клиент):** зависимости `deno_core`, `v8`, `rustypipe-botguard`, `yandex-music` не должны появляться в графе зависимостей `apps/vessel-gui/src-tauri` (проверяется `cargo tree --locked -p vessel` в `tools/check.ps1`).
- **`INV-PRV-3` (Предсказуемый `canonical_key`):** любые два трека с одинаковым нормализованным названием и списком артистов дают идентичный `canonical_key` независимо от провайдера и лишних пробелов/регистра (`src/model.rs:201-209,299-305`).
- **`INV-PRV-4` (Безопасность путей при сохранении файлов):** `track_file_name` и `track_file_extension` не допускают path traversal и зарезервированные имена Windows (`src/provider/download.rs:56-110`).

## 5. Известные проблемы и долги
- **Рассинхрон JS и Rust проверки приватности URL плейлиста (`PRIV-1`):** `isPrivateExternalPlaylistUrl` в `apps/vessel-gui/src/lib/utils.ts:595-665` не распознаёт `youtu.be` и блокирует любые неизвестные хосты и префиксы `FE*`/`MPRE*`, расходясь с Rust `is_private_external_playlist_url_str` (`src/model.rs:417-471`).
- **Утечка серверных путей окружения в исходниках общего ядра (`PRIV-2`):** в `src/lyrics.rs:40-65` и `src/provider/deezer/cache.rs:35-65` захардкожены серверные пути деплоя Linux и комментарий про `ProtectHome=true`.
- **Пропуск `_EU` и проверки CI (`BUILD-1`):** релизный `.github/workflows/package.yml` пробрасывает только RU/PL URL, без `VESSEL_OFFICIAL_SERVER_URL_EU`, а `.github/workflows/ci.yml` не запускает `tools/check.ps1`, `spec/` и `cargo tree`.
- Формальные тесты `spec/vectors/client-contracts.json` пока запускаются только из Node.js без прямой сверки Rust-кодом (**`TEST-3`** в `TASKS.md`).

## 6. Открытые вопросы
- `[?]` Сверка таймаутов `SEARCH_TIMEOUT` и весов `matching.rs` в `src/runtime/playback_resolver/` перенесена на фазу оптимизации качества матчинга.
