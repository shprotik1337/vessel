# Подсистема: Провайдеры, `PlaybackResolver` и Server-Only граница

## 1. Зачем нужна
Унифицирует поиск, чтение коллекций/артистов/плейлистов, импорт, получение текстов и резолвинг аудиопотоков для 5 музыкальных платформ (`YouTube Music`, `SoundCloud`, `Deezer`, `Yandex Music`, `Spotify`) и локальных файлов (`Local`), жёстко отделяя клиентский бинарник от проприетарной логики обхода/дешифрования.

## 2. Границы подсистемы
- **Публичные контракты и модели:** `src/model.rs` (`ProviderKind`, `SearchProvider`, `TrackRef`, `Playlist`, `PlaybackSource`), `src/protocol.rs` (`API_PREFIX = "/api/v1"`, `UserCredentials`, DTO поиска/чартов/волны).
- **Транспорт к серверу:** `src/provider/remote.rs` (`ServerClient`).
- **Реестр провайдеров:** `src/runtime/providers.rs` (`build_registry`, `register_official_server_providers`).
- **Резолвер метаданных Spotify:** `src/runtime/playback_resolver/` (`PlaybackSourceKind`, `best_candidates`, `MatchCache`).

## 3. Внутреннее устройство
- **Граница компиляции `server-providers` (`Cargo.toml:55-68`, `src/runtime/providers.rs:185-235`):**
  - В корневом workspace `server-providers` включена по умолчанию — она компилирует `deno_core` (V8 decipher с `unsafe_use_unprotected_platform`), `rustypipe-botguard`, `yandex-music`, шифры Deezer и нативные клиенты платформ (используется сервером и интеграционными тестами ядра).
  - Десктопный `apps/vessel-gui/src-tauri` подключает `vessel-core` с `default-features = false`. В этой конфигурации функция `is_local_provider_enabled` возвращает `false`, а все 5 стриминг-провайдеров регистрируются строго через `register_official_server_providers` как `ServerProvider`.
- **Удалённый клиент (`src/provider/remote.rs:735-951`):**
  - Поддерживает failover между сконфигурированными RU и PL точками (`raw_send_with_failover`).
  - Метод `execute_with_failover_auth` при ответе `401` автоматически обновляет `vsl_acc_` токен через refresh-токен и однократно повторяет запрос.
  - Заголовок `x-vessel-credentials` прикрепляется только если `!is_pre_auth_path(path)` (`src/provider/remote.rs:880-904`).
- **Загрузка треков на диск (`src/provider/download.rs:15-100`):** определяет безопасное расширение строго по белому списку MIME-типов/путей и очищает зарезервированные имена Windows (`CON`, `PRN`, `AUX`, `NUL`, `COM1..9`, `LPT1..9`).
- **Spotify + `PlaybackResolver` (`src/runtime/playback_resolver/mod.rs:1-54`):** Spotify отдаёт только метаданные; в клиенте настройка `wave_source` / `PlaybackSourceKind` передаётся серверу через запрос `/api/v1/providers/spotify/playback/resolve`.

## 4. Инварианты
- **`INV-PRV-1` (Ноль локальных стриминг-провайдеров в клиенте):** при отключённой фиче `server-providers` ни один провайдер кроме `Local` не обращается напрямую к CDN/API платформ (`src/runtime/providers.rs:185-235`).
- **`INV-PRV-2` (Запрет leak V8 и парсеров в клиент):** зависимости `deno_core`, `v8`, `rustypipe-botguard`, `yandex-music` никогда не должны появляться в графе зависимостей `apps/vessel-gui/src-tauri` (проверяется `cargo tree`).
- **`INV-PRV-3` (Предсказуемый `canonical_key`):** любые два трека с одинаковым нормализованным названием и списком артистов дают идентичный `canonical_key` независимо от провайдера и лишних пробелов/регистра (`src/model.rs:201-209`, `299-305`).
- **`INV-PRV-4` (Pre-auth гигиена заголовков):** маршруты `/health`, `/capabilities`, `/device/*` и `/auth/*` (за исключением управляемых аккаунтом эндпоинтов после авторизации `[проверить точный список в is_pre_auth_path]`) никогда не получают `x-vessel-credentials` (`src/provider/remote.rs:880-904`).
- **`INV-PRV-5` (Безопасность путей при сохранении файлов):** `track_file_name` и `track_file_extension` не допускают path traversal и зарезервированные имена Windows (`src/provider/download.rs:56-100`).

## 5. Известные проблемы и долги
- При локальной сборке клиента без переменных окружения официальных серверов стриминговые провайдеры ожидаемо недоступны (работает только `Local` и оффлайн-кэш).
- Автономные unit-тесты с отключённой фичей `server-providers` (`cargo test -p vessel-core --no-default-features --lib`) нуждаются в регулярной проверке в CI/локальном скрипте, чтобы фиче-гейтинг не деградировал.

## 6. Открытые вопросы
- `[?]` Зафиксировать точный список путей в `is_pre_auth_path` и логику кэширования `ServerClient` (прочитать `src/provider/remote.rs` вне 735-951).
- `[?]` Проверить актуальность лимитов длительности `SEARCH_TIMEOUT` и алгоритма `matching.rs` в `src/runtime/playback_resolver/`.
