# Архитектура клиента Vessel (`v1.8.3`)

## 1. Обзор и границы системы

Vessel (клиент) — настольное музыкальное приложение для Windows на базе **Tauri 2**, объединяющее фронтенд (React 18 / TypeScript в WebView2), слой IPC-команд (`apps/vessel-gui/src-tauri`) и общее Rust-ядро (`vessel-core`).

Ключевая архитектурная граница: **клиент не выполняет локальный стриминг-парсинг платформ и не включает V8 (`deno_core`)**. В десктопном бинарнике feature `server-providers` выключена (`apps/vessel-gui/src-tauri/Cargo.toml:11` задаёт `default-features = false`; определение фич — `Cargo.toml:12-22`), поэтому вся работа с потоками, поиском и аккаунтами внешних сервисов идёт через официальные серверы Vessel по `/api/v1/*`, за исключением:
- локальной библиотеки и файлов с диска (`ProviderKind::Local`);
- уже скачанных треков и локального SQLite-кэша;
- гибридного клиентского оркестратора рекомендаций/волны в `src/wave/` и `src/recommendation/` (формирование сидов и профилей по локальной БД поверх серверного поиска/связей);
- вспомогательных клиентских запросов: эфемерных WebView-окон входа для снятия cookies 2FA/лайков, прямого фолбэка картинок `fetch_image_direct`, биографий `fetch_wikipedia_artist_bio`, шрифтов Google Fonts (`index.html`) и Discord Rich Presence (`discord_rpc.rs`).

```mermaid
flowchart TB
  UI["React 18 UI (apps/vessel-gui/src)\nAppProvider, Home Sections, Customizer"]
  IPC["Tauri 2 IPC & Security Boundary\n(apps/vessel-gui/src-tauri/src/)\nguard_ipc(window=='main'), vessel-img://, WebView Login"]
  DRV["GuiCore + driver_loop (~50ms)\nRuntime::dispatch(AppEffect) | persist worker"]
  CORE["vessel-core (default-features = false)\nAudioEngine (CPAL+HTTP Range) | UserManager (SQLite)\nSecretStore (VSLDPAPI1) | ServerClient | Hybrid Wave"]
  OS["Windows OS\nWebView2 | Credential Manager | DPAPI\nCPAL Audio | Local FS (Music/Vessel, Users/*)"]
  EXT["Official Vessel Server Pool (RU / PL / EU)\nREST /api/v1/* & WebSocket (Community/Rooms)"]
  SEC["Secondary Client Egress\nWikipedia REST | Direct Img Fallback | Google Fonts\nGitHub Releases (Ed25519) | Discord IPC"]

  UI <-->|"invoke() & state/progress events"| IPC
  UI -->|"img-src: vessel-img://"| IPC
  IPC <--> DRV
  DRV <--> CORE
  CORE <--> OS
  CORE <-->|"HTTPS Failover + Bearer + x-vessel-*"| EXT
  CORE -->|"Strict PublicOnlyDnsResolver / Sig check"| SEC
```

## 2. Потоки данных и основные компоненты

1. **Цикл состояния `App` / `Runtime` / `GuiCore` (`app.rs`, `action.rs`, `effect.rs`, `runtime/mod.rs`, `lib.rs`):**
   - Пользовательские действия из UI порождают эффекты `AppEffect` (`src/effect.rs:1-46`) или прямые изменения состояния `App` (`src/app.rs:1-90`).
   - Фоновый цикл `driver_loop` (`apps/vessel-gui/src-tauri/src/lib.rs:371-469`) раз в `50мс` забирает эффекты через `drive_runtime`, исполняет их в `Runtime::dispatch` (`src/runtime/mod.rs:168+`), применяет полученные `Action` к `App`, сбрасывает изменения в фоновый тред `persist` (`apps/vessel-gui/src-tauri/src/lib.rs:471-520`) и рассылает в окно `"main"` diff состояния `FullState` + прогресс плеера (раз в `200мс`) + Discord RPC.
2. **Сеть и выбор официального сервера (`config.rs`, `provider/remote.rs`, `lib.rs`):**
   - Официальный сервер выбирается из до 3 сконфигурированных при сборке кандидатов (`VESSEL_OFFICIAL_SERVER_URL`, `_PL`, `_EU` в `src/config.rs:68-84`) с помощью `select_best_candidate_with_probe` и `resolve_best_official_server_url` (`src/config.rs:620-810`). Сторонние серверы удаляются в `AppConfig::normalized` (`src/config.rs:1170-1235`). *(Примечание: в релизном workflow `.github/workflows/package.yml` пока проброшены только RU и PL переменные, `_EU` не хватает — **`BUILD-1`**).*
   - Если официальный сервер недоступен при старте, клиент включает `server_offline = true` (допускает `Local` и скачанные треки) и раз в `15` секунд опрашивает health для авто-переподключения (`apps/vessel-gui/src-tauri/src/lib.rs:1583-1627`).
3. **Аутентификация и защита секретов (`commands/auth.rs`, `provider/remote.rs`, `secrets.rs`, `vault_sync.rs`):**
   - До входа устройство регистрируется через 18-битный PoW + Ed25519 ключ (`SecretKey::InstallationPrivateKey`) и получает `vsl_dev_` (`src/secrets.rs:166-199`, `src/protocol.rs:346`).
   - После входа пользователя клиент хранит пару `vsl_acc_` / `vsl_ref_` и автоматически обновляет access-токен при `401` (`src/provider/remote.rs:780-865`).
   - Секреты сохраняются в OS keyring с фолбэком в `secrets.json`, зашифрованный Windows DPAPI с заголовком `VSLDPAPI1` (`src/secrets.rs:24,358-428`), и синхронизируются с серверным Vault под защитой `VAULT_SYNC_LOCK` и `ACCOUNT_GENERATION` (`src/vault_sync.rs:27-55`).
4. **Каталог, гибридная Волна, телеметрия и Чарты (`runtime/wave.rs`, `wave/`, `recommendation/`, `commands/catalog.rs`, `storage/telemetry.rs`):**
   - Поиск, коллекции, профили артистов, импорт и Чарты (`/api/v1/platform/charts`) выполняются на сервере (`apps/vessel-gui/src-tauri/src/commands/catalog.rs:919-1099`), а биографии артистов могут дополнительно запрашиваться из Wikipedia REST API (`apps/vessel-gui/src-tauri/src/commands/catalog.rs:224-246`).
   - Рекомендации и Волна работают гибридно: сервер отдаёт `/api/v1/wave/*` и `/api/v1/recommendations/*`, а `src/runtime/wave.rs` / `src/wave/` (16 модулей) + `src/recommendation/` (включая `mixes.rs` и `recommendation_cache`) могут локально строить профиль вкуса и отправлять запросы через `ProviderRegistry`.
   - События прослушивания буферизуются в `telemetry_outbox` (`src/storage/telemetry.rs:13-67`) и батчами сбрасываются на сервер (`apps/vessel-gui/src-tauri/src/lib.rs:1629-1639,1894-2020`).
5. **Аудиопайплайн (`audio/engine.rs`, `audio/http_source.rs`, `audio/hls/`):**
   - `AudioEngine` выводит звук через `CPAL` и читает сетевые потоки через `HttpRangeSource` / `SharedTrackBuffer` (256 КиБ чанки, `shared_audio_http_client`, HLS). Конвертация оффлайн-треков использует встроенный `resources/ffmpeg.exe` с обязательной проверкой `BUNDLED_FFMPEG_SHA256` (`apps/vessel-gui/src-tauri/src/commands/downloads.rs:351-394`, `apps/vessel-gui/src-tauri/tauri.conf.json:37`).
6. **Обновления (`commands/system.rs`, `src/updater.rs`):**
   - Рабочая IPC-команда `install_verified_update` (`apps/vessel-gui/src-tauri/src/commands/system.rs:537-585`) проверяет кэш Ed25519-верифицированного релиза (`SHA256SUMS.txt.sig`) и скачивает инсталлятор строго в приватный каталог `update_staging_root(&core.paths.cache_dir)` через `download_verified_installer_to_private_dir`. *(Устаревшая функция `src/updater.rs:525-580`, пишущая в `std::env::temp_dir()`, подлежит удалению в **`SEC-4`**).*

## 3. Хранение и владение данными (Client Side)

| Хранилище | Формат и защита | Владелец / Жизненный цикл |
|---|---|---|
| Профильная БД (`Users/{profile}/library.sqlite3`) | SQLite (`rusqlite`): `schema_meta`, `playlists`, `playlist_tracks`, `library_tracks`, `history`, `queue_state`, `queue_tracks`, `recommendation_cache`, `followed_artists`, `pending_artist_deletions`, `local_tracks`, `telemetry_outbox`, `telemetry_meta`. | `src/user.rs:75-180`, `src/storage/schema.rs:1-130`, `src/storage/mod.rs:1-60`. Управляется через `UserManager`; при сбросе сессии `clear_user_session_data` очищает 10 пользовательских таблиц, сохраняя `local_tracks` и `pending_artist_deletions` (`src/storage/mod.rs:305-322`). |
| Секреты устройства и провайдеров | Windows Credential Manager (`vessel`) -> фолбэк `secrets.json` под DPAPI `VSLDPAPI1` с проверкой `symlink_metadata().is_symlink()`, `create_new(true)` и `0o600` на Unix. | `src/secrets.rs:101-428,596-652`. Изолированы пространством имён `vessel:account:{user_id}:*`. |
| Настройки кастомизации и кэш Home | `localStorage` WebView (`vessel_customization_v2`, 4-часовой кэш Home). | `apps/vessel-gui/src/` (`configSanitizer.ts`, `AppProvider.tsx`, `useAutoplayAndQueue.ts`). |
| Изображения в памяти и оффлайн-аудио | RAM-кэш `IMAGE_CACHE` (кап 5 MiB на запись без общего лимита записей — `SEC-3`); загрузки в `{AudioDir}/Vessel` с санитизацией имён Windows. | `apps/vessel-gui/src-tauri/src/lib.rs:643-648,869-870`, `src/provider/download.rs:7-110`. |

## 4. Модель угроз, отказов и сквозные инварианты

- **`INV-C1` (Изоляция стриминг-парсеров от бинарника):** десктопный `vessel` обязан собираться с `default-features = false`; `deno_core`, `v8`, `rustypipe-botguard`, `yandex-music` никогда не попадают в `vessel.exe` (`Cargo.toml:12-22`, `apps/vessel-gui/src-tauri/Cargo.toml:11`, проверяется `tools/check.ps1`).
- **`INV-C2` (Только официальные серверы):** сторонние URL серверов сбрасываются `AppConfig::normalized` (`src/config.rs:1170-1235`); failover работает исключительно между сконфигурированными `RU`/`PL`/`EU` точками (`src/config.rs:68-84,620-810`).
- **`INV-C3` (Anti-SSRF при сетевых запросах):** клиентские HTTP-клиенты обязаны использовать `PublicOnlyDnsResolver` (`src/config.rs:226-319`); исключение FakeIP `198.18.0.0/15` разрешено только вне `STRICT_SERVER_SSRF_MODE` (`src/config.rs:187-220`).
- **`INV-C4` (Жёсткая изоляция IPC и WebView):** CSP ограничивает скрипты и ресурсы (`apps/vessel-gui/src-tauri/tauri.conf.json:30`), `apps/vessel-gui/src-tauri/capabilities/default.json:5` привязывает права к окну `"main"`, `guard_ipc` (`apps/vessel-gui/src-tauri/src/lib.rs:946-961`) отклоняет вызовы от других WebView, а `vessel-img://` отдаёт данные только окну `"main"` (`apps/vessel-gui/src-tauri/src/lib.rs:1020-1031`).
- **`INV-C5` (Fail-closed растровый фильтр изображений):** `vessel-img://` и `fetch_image_bytes` принимают только безопасные растровые сигнатуры (`detect_safe_raster_mime`: PNG/JPEG/GIF/WebP/BMP/ICO/AVIF), отклоняя SVG и активный контент (`apps/vessel-gui/src-tauri/src/commands/common.rs:22-51`, `apps/vessel-gui/src-tauri/src/lib.rs:781-880`).
- **`INV-C6` (Fail-closed автообновление и хэшированный FFmpeg):** инсталлятор запускается только после проверки Ed25519-подписи `SHA256SUMS.txt.sig` и SHA-256 (`apps/vessel-gui/src-tauri/src/commands/system.rs:537-585`, `src/updater.rs:1-29`), а встроенный `ffmpeg.exe` проверяется по `BUNDLED_FFMPEG_SHA256` (`apps/vessel-gui/src-tauri/src/commands/downloads.rs:351-394`).
- **`INV-C7` (Защита локальных секретов и `ACCOUNT_GENERATION`):** ключи и токены зануляются (`Zeroizing`/`zeroize`), маскируются в логах, шифруются `VSLDPAPI1`, а ответы Vault проверяют `ACCOUNT_GENERATION` под `VAULT_SYNC_LOCK` (`src/secrets.rs:13,358-428`, `src/vault_sync.rs:27-55`).
- **`INV-C8` (Строгая передача `x-vessel-credentials` и сессии):** `x-vessel-credentials` уходит лишь при `should_attach_provider_credentials(path)`, а маршруты `is_pre_auth_path` не получают ни credentials, ни пользовательской сессии (`src/provider/remote.rs:282-305,745,771`).
- **`INV-C9` (Устойчивость телеметрии и очереди):** потеря сети переключает UI на `Local`/скачанные треки, а события сохраняются в `telemetry_outbox` до 5 000 записей (`src/storage/telemetry.rs:6-34`).

## 5. Известные архитектурные риски и долги

1. **Гонка `AuthPage`→`Wave` и отравление кэша Home при оффлайне:** `BUG-1`, `BUG-2` в `TASKS.md`.
2. **Восстановление протухших relay-ссылок при перемотке:** `BUG-3` в `TASKS.md`.
3. **Поверхность защиты OAuth WebView, `IMAGE_CACHE`, CSP шрифтов и HTTP-обложек:** отсутствие `.on_new_window`, общий `COMMON_SSO_DOMAINS`, неограниченный `IMAGE_CACHE`, `fonts.googleapis.com` в `index.html`, допуск `http://` в `vessel-img://` — заведено как **`SEC-3`** в `TASKS.md`.
4. **Наследие путей и мёртвого кода:** `get_database_path` (`apps/vessel-gui/src-tauri/src/commands/system.rs:268-271`) отдаёт legacy путь вместо активного профиля `UserManager`, а неиспользуемая `src/updater.rs:525-580` всё ещё ссылается на `%TEMP%` (**`SEC-4`**).
5. **Операционные и гигиенические долги:** рассинхрон JS/Rust `isPrivateExternalPlaylistUrl` (**`PRIV-1`**), утечка серверных путей окружения и комментария про `ProtectHome=true` в публичных исходниках ядра (**`PRIV-2`**), пропуски в CI/сборке `.github/workflows/*.yml` (**`BUILD-1`**), покрытие тестами (**`TEST-1..3`**, **`TECH-1`**) и дизайн-система `z-index`/`AuthPage` (**`DOC-8`**, **`DOC-9`**).
