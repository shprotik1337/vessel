# Архитектура клиента Vessel (`v1.8.3`)

## 1. Обзор и границы системы

Vessel (клиент) — настольное музыкальное приложение для Windows на базе **Tauri 2**, объединяющее фронтенд (React 18 / TypeScript в WebView2), слой IPC-команд (`apps/vessel-gui/src-tauri`) и общее Rust-ядро (`vessel-core`).

Ключевая архитектурная граница: **клиент не выполняет локальный стриминг-парсинг и не включает V8 (`deno_core`)**. В десктопном бинарнике feature `server-providers` выключена (`default-features = false` согласно `apps/vessel-gui/src-tauri/Cargo.toml` `[проверить строку]` и `Cargo.toml:55-68`), поэтому вся работа с внешними музыкальными сервисами идёт через официальные серверы Vessel по `/api/v1/*`, за исключением:
- локальной библиотеки и файлов с диска (`ProviderKind::Local`);
- уже скачанных треков и локального SQLite-кэша;
- эфемерных WebView-окон входа для снятия 2FA/cookies при переносе лайков пользователя.

```mermaid
flowchart TB
  UI["React 18 UI (apps/vessel-gui/src)\nStore, Customizer, Audio Progress"]
  IPC["Tauri 2 IPC & Security Boundary\n(apps/vessel-gui/src-tauri/src/)\nguard_ipc(window=='main'), vessel-img://"]
  CORE["vessel-core (default-features = false)\nAudioEngine (CPAL+HTTP Range) | Storage (SQLite)\nSecretStore (Keyring/VSLDPAPI1) | ServerClient"]
  OS["Windows OS\nWebView2 | Credential Manager | DPAPI\nCPAL Audio | Local FS (Music/Vessel)"]
  EXT["Official Vessel Server Pool (RU/PL)\nREST /api/v1/* & WebSocket (Community/Rooms)"]
  GH["GitHub Releases\nEd25519 SHA256SUMS.txt.sig"]

  UI <-->|"invoke() & events (only window 'main')"| IPC
  UI -->|"img-src: vessel-img://"| IPC
  IPC <--> CORE
  CORE <--> OS
  CORE <-->|"HTTPS Failover + Bearer + x-vessel-*"| EXT
  CORE -->|"Strict release manifest/sig check"| GH
```

## 2. Потоки данных и основные компоненты

1. **Инициализация и сеть (`config.rs`, `provider/remote.rs`, `lib.rs`):**
   - Официальный сервер выбирается из встроенных/сконфигурированных RU/PL кандидатов с помощью `select_best_candidate_with_probe` и `resolve_best_official_server_url` (`src/config.rs:620-810`). Сторонние серверы в клиентском конфиге сбрасываются при нормализации `AppConfig::normalized` (`src/config.rs:1170-1235`).
   - Если официальный сервер недоступен при старте, клиент переключается в режим `server_offline = true` (допускает локальные треки и скачанную библиотеку) и каждые 15 секунд опрашивает health для автоматического переподключения (`apps/vessel-gui/src-tauri/src/lib.rs:1750-1920`).
2. **Аутентификация и защита секретов (`commands/auth.rs`, `provider/remote.rs`, `secrets.rs`, `vault_sync.rs`):**
   - До входа пользователя устройство регистрируется через 18-битный PoW + Ed25519 ключ (`SecretKey::InstallationPrivateKey`) и получает `vsl_dev_` (`src/secrets.rs:166-199`, `src/protocol.rs:346`).
   - После входа пользователя клиент держит пару `vsl_acc_` / `vsl_ref_` и автоматически обновляет access-токен при `401` (`src/provider/remote.rs:780-865`).
   - Все локальные секреты хранятся в OS keyring с фолбэком в файл `secrets.json`, зашифрованный Windows DPAPI с заголовком `VSLDPAPI1` (`src/secrets.rs:24`, `src/secrets.rs:358-428`).
   - Учётные данные провайдеров синхронизируются с серверным Vault под защитой процессного мьютекса `VAULT_SYNC_LOCK` и атомарного счётчика поколений `ACCOUNT_GENERATION` (`src/vault_sync.rs:27-55`).
3. **Каталог, Моя волна, телеметрия и чарты (`runtime/`, `commands/catalog.rs`, `storage/telemetry.rs`):**
   - Поиск, коллекции, профили артистов, импорт, `Моя волна` (`/api/v1/wave/*`) и `Чарты` (`/api/v1/platform/charts`) проксируются на официальный сервер (`apps/vessel-gui/src-tauri/src/commands/catalog.rs:919-1099`).
   - События прослушивания сначала буферизуются в SQLite `telemetry_outbox` (`src/storage/telemetry.rs:13-67`), затем батчами сбрасываются на сервер (`apps/vessel-gui/src-tauri/src/lib.rs:1925-1975`).
4. **Аудиопайплайн (`audio/engine.rs`, `audio/http_source.rs`, `audio/hls/`):**
   - `AudioEngine` использует `CPAL` для вывода звука и выделенный прелоадер HTTP Range (`HttpRangeSource`) с единым keep-alive клиентом (`shared_audio_http_client`) и поддержкой HLS (`src/audio/engine.rs:64-100`, `src/audio/http_source.rs:495-575`).
5. **Обновления (`src/updater.rs`, `.github/workflows/package.yml`):**
   - Fail-closed проверка GitHub Releases `shprotik1337/vessel`: допускаются только HTTPS URL репозитория/CDN и обязательна валидная Ed25519-подпись `SHA256SUMS.txt.sig` перед запуском скачанного инсталлятора (`src/updater.rs:1-29`).

## 3. Хранение и владение данными (Client Side)

| Хранилище | Формат и защита | Владелец / Жизненный цикл |
|---|---|---|
| Локальная БД (`vessel.db`) | SQLite (`rusqlite`): `playlists`, `playlist_tracks`, `library_tracks`, `history`, `queue_state`, `recommendation_cache`, `telemetry_outbox`, `local_tracks`, `followed_artists`. | `vessel-core/src/storage/` (`schema.rs`). Персистентна; при входе/синхронизации мержится с облаком, при неавторизованном 401/выходе чувствительные токены очищаются. |
| Секреты устройства и провайдеров | Windows Credential Manager (`vessel`) -> фолбэк `secrets.json` под DPAPI `VSLDPAPI1` с O_NOFOLLOW/приватными правами. | `src/secrets.rs:101-428`. Разделены на пространство имён аккаунта `vessel:account:{user_id}:*`. |
| Настройки кастомизации и кэш Home UI | `localStorage` в WebView (`vessel_customization_v2`, 4-часовой кэш Home). | `apps/vessel-gui/src/` (`configSanitizer.ts`, `AppProvider.tsx`, `useAutoplayAndQueue.ts`). |
| Оффлайн-аудио и загрузки | Аудиофайлы в `{AudioDir}/Vessel` (или `temp/vessel-downloads`) с белым списком расширений и санитизацией зарезервированных имён Windows (`CON`, `NUL`, ...). | `src/provider/download.rs:7-100`. |

## 4. Модель угроз, отказов и сквозные инварианты

- **`INV-C1` (Изоляция стриминг-парсеров от бинарника):** клиентская сборка обязана компилироваться с `--no-default-features` для `vessel-core`; V8 (`deno_core`), `rustypipe-botguard` и нативные реализации провайдеров не попадают в `vessel.exe` (`Cargo.toml:55-68`, `src/runtime/providers.rs:185-235`).
- **`INV-C2` (Только официальные серверы на клиенте):** сторонние URL серверов очищаются `AppConfig::normalized` (`src/config.rs:1170-1235`); переключение RU↔PL выполняется только по подписанным/сконфигурированным кандидатам (`src/config.rs:620-810`).
- **`INV-C3` (Anti-SSRF при всех исходящих HTTP-запросах):** клиентские HTTP-клиенты обязаны использовать `PublicOnlyDnsResolver`; исключение `198.18.0.0/15` (FakeIP для VPN) допустимо только на клиенте вне `STRICT_SERVER_SSRF_MODE` (`src/config.rs`).
- **`INV-C4` (Жёсткая изоляция IPC и WebView):** CSP запрещает внешние скрипты и неконтролируемые `connect-src`/`img-src` (`tauri.conf.json:30`), `capabilities/default.json:5` ограничивает права только окном `"main"`, эфемерные окна входа не имеют доступа к прикладному IPC.
- **`INV-C5` (Fail-closed прокси изображений):** `vessel-img://` и `fetch_image_bytes` принимают только безопасные растровые magic-байты (`detect_safe_raster_mime`), блокируя SVG и XSS (`apps/vessel-gui/src-tauri/src/commands/common.rs:22-69`, `lib.rs:781-880`).
- **`INV-C6` (Fail-closed автообновление):** `updater.rs` отклоняет любые не-HTTPS редиректы, чужие домены и бинарники без валидной Ed25519-подписи (`src/updater.rs:1-29`).
- **`INV-C7` (Защита локальных секретов и zeroize):** приватные ключи, пароли и токены зануляются в памяти (`Zeroizing` / `zeroize`), редактируются в логах (`Debug` redaction), а на диске шифруются `VSLDPAPI1` (`src/secrets.rs:13,170-198,414-428`, `src/protocol.rs:51-68`).
- **`INV-C8` (Отсутствие гонок сессии через `ACCOUNT_GENERATION`):** любая фоновая загрузка Vault/профиля проверяет актуальность `ACCOUNT_GENERATION` под `VAULT_SYNC_LOCK`, чтобы ответы старого аккаунта не применились после смены пользователя (`src/vault_sync.rs:27-55`).
- **`INV-C9` (Непередача личных токенов на pre-auth маршруты):** `x-vessel-credentials` и пользовательская сессия никогда не крепятся к `/api/v1/health`, `/api/v1/capabilities`, `/api/v1/device/*`, `/api/v1/auth/*` (`src/provider/remote.rs:880-904`).
- **`INV-C10` (Устойчивость телеметрии и очереди):** потеря сети не ломает интерфейс — воспроизведение переключается на локальные/скачанные файлы, а события ждут в `telemetry_outbox` до 5 000 записей (`src/storage/telemetry.rs:6-34`).

## 5. Известные архитектурные риски и долги

1. **Гонка состояния загрузки «Моей волны» после логина:** `auth_login`/`auth_register` генерируют событие `"state"` с `Authenticated` до вызова `resetSessionCaches("login")` в `App.tsx`, что инкрементирует `waveRequestIdRef` без сброса `waveBuildingRef`, оставляя спиннер `"Настраиваем под вас…"` бесконечным (см. [subsystems/frontend-ui.md](subsystems/frontend-ui.md) и `TASKS.md`).
2. **Офлайн-отравление 4-часового UI-кэша Home:** в состоянии `server_offline` пустые рекомендации/артисты без аватарок кэшируются на стороне UI `[проверить актуальность в Home.tsx]`.
