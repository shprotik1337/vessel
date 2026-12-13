# Архитектура клиента Vessel (`v1.8.4`)

## 1. Обзор и границы системы

Vessel (клиент) — настольное музыкальное приложение для Windows на базе **Tauri 2**, объединяющее фронтенд (React 18 / TypeScript в WebView2), слой IPC-команд (`apps/vessel-gui/src-tauri`) и общее Rust-ядро (`vessel-core`).

Ключевая архитектурная граница: **клиент не выполняет локальный стриминг-парсинг платформ и не включает V8 (`deno_core`)**. В десктопном бинарнике feature `server-providers` выключена (`apps/vessel-gui/src-tauri/Cargo.toml` задаёт `default-features = false, features = ["desktop-client"]`; определение фич — в корневом `Cargo.toml`), поэтому вся работа с потоками, поиском и аккаунтами внешних сервисов идёт через официальные серверы Vessel по `/api/v1/*`, за исключением:
- локальной библиотеки и файлов с диска (`ProviderKind::Local`);
- уже скачанных треков и локального SQLite-кэша;
- гибридного клиентского оркестратора рекомендаций/волны в `src/wave/` и `src/recommendation/` (формирование сидов и профилей по локальной БД поверх серверного поиска/связей);
- вспомогательных клиентских запросов: эфемерных WebView-окон входа для снятия cookies 2FA/лайков, прямого фолбэка картинок через HTTPS (`image_proxy.rs`), биографий `fetch_wikipedia_artist_bio` и Discord Rich Presence (`discord_rpc.rs`).

```mermaid
flowchart TB
  UI["React 18 UI (apps/vessel-gui/src)\nAppProvider, AccountContext, pages/artist/, store/queue/, customization/"]
  IPC["Tauri 2 IPC & Security Boundary\n(apps/vessel-gui/src-tauri/src/)\nguard_ipc(window=='main'), vessel-img://, WebView Login"]
  DRV["GuiCore + driver.rs (~50ms)\nRuntime::dispatch(AppEffect) | session_sync | persist"]
  CORE["vessel-core (default-features = false, features = [desktop-client])\nAudioEngine (CPAL+HTTP Range) | UserManager (SQLite)\nSecretStore (VSLDPAPI1) | ServerClient | Hybrid Wave"]
  OS["Windows OS\nWebView2 | Credential Manager | DPAPI\nCPAL Audio | Local FS (Music/Vessel, Users/*)"]
  EXT["Official Vessel Server Pool (RU / PL / EU)\nREST /api/v1/* & WebSocket (Community/Rooms)"]
  SEC["Secondary Client Egress\nWikipedia REST | Direct HTTPS Img Fallback\nGitHub Releases (Ed25519) | Discord IPC"]

  UI <-->|"invoke() & state/progress events"| IPC
  UI -->|"img-src: vessel-img://"| IPC
  IPC <--> DRV
  DRV <--> CORE
  CORE <--> OS
  CORE <-->|"HTTPS Failover + Bearer + x-vessel-*"| EXT
  CORE -->|"Strict PublicOnlyDnsResolver / Sig check"| SEC
```

## 2. Потоки данных и основные компоненты

1. **Цикл состояния `App` / `Runtime` / `GuiCore` (`src/app/`, `src/runtime/`, `src-tauri/src/`):**
   - Пользовательские действия из UI порождают эффекты `AppEffect` (`src/effect.rs`) или прямые изменения состояния `App` (`src/app/mod.rs`, `actions.rs`, `controls.rs`, `gui.rs`).
   - Драйвер (`apps/vessel-gui/src-tauri/src/driver.rs`, `session_sync.rs`, `tray.rs`, точка сборки в `lib.rs`) раз в `50мс` забирает эффекты, исполняет их в `Runtime::dispatch` (`src/runtime/dispatch.rs`), забирает события в `Runtime::poll_actions` (`src/runtime/poll.rs`), применяет `Action` к `App`, сбрасывает изменения в фоновый тред и рассылает в окно `"main"` состояние `FullState` + прогресс плеера + Discord RPC.
2. **Сеть и выбор официального сервера (`src/config/`, `src/provider/remote/`):**
   - Официальный сервер выбирается из до 3 сконфигурированных при сборке кандидатов (`VESSEL_OFFICIAL_SERVER_URL`, `_PL`, `_EU` в `src/config/endpoints.rs`) с помощью `select_best_candidate_with_probe` и `resolve_best_official_server_url`. Сторонние серверы отсеиваются в `AppConfig::normalized` (`src/config/settings.rs`).
   - Если официальный сервер недоступен при старте, клиент включает `server_offline = true` (допускает `Local` и скачанные треки) и периодически опрашивает health для авто-переподключения.
3. **Аутентификация и защита секретов (`commands/auth.rs`, `src/provider/remote/auth_flow.rs`, `src/secrets.rs`, `src/vault_sync/`):**
   - До входа устройство регистрируется через 18-битный PoW + Ed25519 ключ (`SecretKey::InstallationPrivateKey`) и получает `vsl_dev_` (`src/secrets.rs`, `src/protocol/auth.rs`).
   - После входа клиент хранит пару `vsl_acc_` / `vsl_ref_` и автоматически обновляет access-токен при `401` (`src/provider/remote/auth_flow.rs`).
   - Секреты сохраняются в OS keyring с фолбэком в `secrets.json`, зашифрованный Windows DPAPI с заголовком `VSLDPAPI1` (`src/secrets.rs`), и синхронизируются с серверным Vault под защитой `VAULT_SYNC_LOCK` и `ACCOUNT_GENERATION` (`src/vault_sync/{mod,local,sync}.rs`).
4. **Каталог, гибридная Волна, телеметрия, Чарты и Entitlements (`src/runtime/wave.rs`, `src/wave/`, `src/recommendation/`, `src/protocol/billing.rs`):**
   - Поиск, коллекции, профили артистов, импорт, Чарты (`/api/v1/platform/charts`) и права подписки (`/api/v1/account/entitlements`) выполняются на сервере; биографии артистов могут дополнительно запрашиваться из Wikipedia REST API.
   - На стороне React UI подписка и профиль вынесены в `AccountContext` (`store/AccountContext.tsx`), очередью/волной управляет `store/queue/*`, кастомизацией — `customization/{CustomizationContext,layoutTransforms,useCustomizationSync,useChromeControls,useThemePresets}.ts`, страницей артиста — `pages/artist/*`.
   - События прослушивания буферизуются в `telemetry_outbox` (`src/storage/telemetry.rs`) и батчами сбрасываются на сервер.
5. **Аудиопайплайн (`src/audio/engine.rs`, `src/audio/http_source.rs`, `src/audio/hls/`):**
   - `AudioEngine` выводит звук через `CPAL` и читает сетевые потоки через `HttpRangeSource` / `SharedTrackBuffer` (512 КиБ чанки, `shared_audio_http_client`, HLS). Конвертация оффлайн-треков использует встроенный `resources/ffmpeg.exe` с проверкой `BUNDLED_FFMPEG_SHA256` (`commands/downloads.rs`).
6. **Обновления (`commands/system.rs`, `src/updater.rs`, `src/config/release_sig.rs`):**
   - IPC-команда `install_verified_update` проверяет кэш Ed25519-верифицированного релиза (`SHA256SUMS.txt.sig`) и скачивает инсталлятор строго в приватный каталог `update_staging_root(&core.paths.cache_dir)` через `download_verified_installer_to_private_dir`.

## 3. Хранение и владение данными (Client Side)

| Хранилище | Формат и защита | Владелец / Жизненный цикл |
|---|---|---|
| Профильная БД (`Users/{profile}/library.sqlite3`) | SQLite (`rusqlite`): `schema_meta`, `playlists`, `playlist_tracks`, `library_tracks`, `history`, `queue_state`, `queue_tracks`, `recommendation_cache`, `followed_artists`, `pending_artist_deletions`, `local_tracks`, `telemetry_outbox`, `telemetry_meta`. | `src/user.rs`, `src/storage/{schema,mod}.rs`. Управляется через `UserManager`; при сбросе сессии `clear_user_session_data` очищает 10 пользовательских таблиц, сохраняя `local_tracks` и `pending_artist_deletions`. |
| Секреты устройства и провайдеров | Windows Credential Manager (`vessel`) -> фолбэк `secrets.json` под DPAPI `VSLDPAPI1` с проверкой `symlink_metadata().is_symlink()`, `create_new(true)` и `0o600` на Unix. | `src/secrets.rs`. Изолированы пространством имён `vessel:account:{user_id}:*`. |
| Настройки кастомизации и кэш Home | `localStorage` WebView (`vessel_customization_v2`, `vessel_wave_cache_v1`, кэш Home с защитой от оффлайн-заглушек). | `apps/vessel-gui/src/` (`customization/*`, `store/queue/*`, `lib/homeCacheGuard.ts`). |
| Изображения в памяти и оффлайн-аудио | RAM-кэш `IMAGE_CACHE` в `image_proxy.rs` (кап 5 MiB на запись, общий LRU-лимит **64 MiB**, только `https://`); загрузки в `{AudioDir}/Vessel` с санитизацией имён Windows. | `apps/vessel-gui/src-tauri/src/image_proxy.rs`, `src/provider/download.rs`. |

## 4. Модель угроз, отказов и сквозные инварианты

- **`INV-C1` (Изоляция стриминг-парсеров от бинарника):** десктопный `vessel` обязан собираться с `default-features = false`; `deno_core`, `v8`, `rustypipe-botguard`, `yandex-music` никогда не попадают в `vessel.exe` (`Cargo.toml`, `apps/vessel-gui/src-tauri/Cargo.toml`, проверяется `tools/check.ps1`).
- **`INV-C2` (Только официальные серверы):** сторонние URL серверов сбрасываются `AppConfig::normalized` (`src/config/settings.rs`); failover работает исключительно между сконфигурированными `RU`/`PL`/`EU` точками (`src/config/endpoints.rs`).
- **`INV-C3` (Anti-SSRF при сетевых запросах):** клиентские HTTP-клиенты обязаны использовать `PublicOnlyDnsResolver` (`src/config/ssrf.rs`); исключение FakeIP `198.18.0.0/15` разрешено только вне `STRICT_SERVER_SSRF_MODE`.
- **`INV-C4` (Жёсткая изоляция IPC и WebView):** CSP ограничивает скрипты (`tauri.conf.json`, шрифт Inter встроен локально), `capabilities/default.json` привязывает права к окну `"main"`, `build_isolated_login_window` блокирует новые окна (`.on_new_window`) и разделяет SSO-домены по провайдерам, `guard_ipc` (`lib.rs`) отклоняет вызовы не из `"main"`, `vessel-img://` отдаёт данные только `"main"`.
- **`INV-C5` (Fail-closed растровый фильтр изображений):** `vessel-img://` и `fetch_image_bytes` принимают только безопасные растровые сигнатуры (`detect_safe_raster_mime`: PNG/JPEG/GIF/WebP/BMP/ICO/AVIF), отклоняя SVG и активный контент (`commands/common.rs`, `image_proxy.rs`).
- **`INV-C6` (Fail-closed автообновление и хэшированный FFmpeg):** инсталлятор запускается только после проверки Ed25519-подписи `SHA256SUMS.txt.sig` и SHA-256 (`commands/system.rs`, `src/config/release_sig.rs`, `src/updater.rs`), а встроенный `ffmpeg.exe` проверяется по `BUNDLED_FFMPEG_SHA256` (`commands/downloads.rs`).
- **`INV-C7` (Защита локальных секретов и `ACCOUNT_GENERATION`):** ключи и токены зануляются (`Zeroizing`/`zeroize`), маскируются в логах, шифруются `VSLDPAPI1`, а ответы Vault проверяют `ACCOUNT_GENERATION` под `VAULT_SYNC_LOCK` (`src/secrets.rs`, `src/vault_sync/`).
- **`INV-C8` (Строгая передача `x-vessel-credentials` и сессии):** `x-vessel-credentials` уходит лишь при `should_attach_provider_credentials(path)`, а маршруты `is_pre_auth_path` не получают ни credentials, ни пользовательской сессии (`src/provider/remote/transport.rs`, `auth_flow.rs`).
- **`INV-C9` (Устойчивость телеметрии и очереди):** потеря сети переключает UI на `Local`/скачанные треки, а события сохраняются в `telemetry_outbox` до 5 000 записей (`src/storage/telemetry.rs`).

## 5. Актуальные открытые риски и следующий фокус

- **Покрытие фронтенд-логики и WebView2 (`TEST-1`, `TECH-1` в `TASKS.md`):** дописать JS-тесты на `configSanitizer.ts` / `isPrivateExternalPlaylistUrl` и проверить edge-кейсы WebView2.
- **Продуктово-юридические решения владельца (`LIC-1`, `PAY-1`, `SEC-1`, `DOC-8`):** лицензия до коммерческого запуска, выбор платёжного шлюза для `M4b`, ранняя история Git и утверждение ADR.
