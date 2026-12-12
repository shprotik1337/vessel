# Подсистема: Tauri 2 IPC, прокси, OAuth WebView, апдейтер и CI

## 1. Зачем нужна
Оборачивает `vessel-core` в десктопное окно Windows WebView2 без рамки (`decorations: false`, `devtools: false`), изолирует привилегированные команды от недоверенного контента и вторичных окон входа, проксирует и проверяет обложки треков (`vessel-img://`), проверяет целостность bundled `ffmpeg.exe` и обеспечивает fail-closed автообновление с подписью Ed25519.

## 2. Границы подсистемы
- **Конфигурация окна и прав:** `apps/vessel-gui/src-tauri/tauri.conf.json`, `capabilities/default.json`, `apps/vessel-gui/index.html`.
- **Точка входа, прокси и фоновые циклы:** `apps/vessel-gui/src-tauri/src/lib.rs`, `main.rs`, `community.rs`, `discord_rpc.rs`, `webview_cookies.rs`.
- **Команды IPC:** `apps/vessel-gui/src-tauri/src/commands/*.rs` (`auth.rs`, `catalog.rs`, `common.rs`, `downloads.rs`, `providers.rs`, `system.rs`, и др.).
- **Обновление и CI:** `apps/vessel-gui/src-tauri/src/commands/system.rs`, `src/updater.rs`, `.github/workflows/ci.yml`, `.github/workflows/package.yml`.

## 3. Внутреннее устройство
- **Окно и CSP (`apps/vessel-gui/src-tauri/tauri.conf.json:13-32`, `apps/vessel-gui/index.html:7-8`):**
  - Главное окно `main` (1120×720, min 900×520), `devtools: false`.
  - CSP: `default-src 'self'; script-src 'self'; object-src 'none'; form-action 'none'; frame-ancestors 'none'`; загрузка изображений ограничена `'self'`, `asset:`, `http://asset.localhost`, `https://asset.localhost`, `data:`, `blob:`, `http://vessel-img.localhost`, `vessel-img:`; дополнительно разрешены `https://fonts.googleapis.com` и `https://fonts.gstatic.com` для Google Fonts из `apps/vessel-gui/index.html:7-8`.
  - Права Tauri (`apps/vessel-gui/src-tauri/capabilities/default.json:1-12`) привязаны строго к `"windows": ["main"]`.
- **Валидация пути, `ApprovedPickerRegistry` и изображений (`apps/vessel-gui/src-tauri/src/commands/common.rs:22-60,147-276`, `apps/vessel-gui/src-tauri/src/lib.rs:643-889,1020-1304`, `apps/vessel-gui/src-tauri/src/commands/catalog.rs:221-246`):**
  - Протокол `vessel-img://` (`apps/vessel-gui/src-tauri/src/lib.rs:1020-1304`) и `fetch_image_bytes` (`781-880`) принимают только запросы из окна `"main"` (остальным — `403`, `apps/vessel-gui/src-tauri/src/lib.rs:1022-1031`), ограничивают запись в `IMAGE_CACHE` (`MAX_IMAGE_ENTRY_BYTES = 5 MiB`, `apps/vessel-gui/src-tauri/src/lib.rs:643-648,869-870`) и проверяют сигнатуры `detect_safe_raster_mime` (`apps/vessel-gui/src-tauri/src/commands/common.rs:22-51`, PNG/JPEG/GIF/WebP/BMP/ICO/AVIF).
  - При неудаче или маршрутизации картинки могут идти через `fetch_image_via_official_proxy` (`apps/vessel-gui/src-tauri/src/lib.rs:698-712`) или `fetch_image_direct` (`apps/vessel-gui/src-tauri/src/lib.rs:726-848`, допускает `https://` и `http://`).
  - Локальные обои (`?file=` / `file://`) изолированы в `data_dir/wallpapers` (`apps/vessel-gui/src-tauri/src/lib.rs:1050-1206`: запрет UNC/DeviceNS/ADS/симлинков до `canonicalize`). Локальные треки/папки проходят реестр `ApprovedPickerRegistry` (`apps/vessel-gui/src-tauri/src/commands/common.rs:55-60,147-276`).
  - Краткая биография артиста дополнительно запрашивается через Wikipedia REST API командой `fetch_wikipedia_artist_bio` (`apps/vessel-gui/src-tauri/src/commands/catalog.rs:221-246`, `apps/vessel-gui/src-tauri/src/lib.rs:1492`).
- **Эфемерные OAuth WebView-окна (`apps/vessel-gui/src-tauri/src/commands/providers.rs:67-174`):**
  - Для переноса лайков создаются изолированные профили `login-profiles/` (`permissions 0o700` на Unix) с зачисткой `sweep_orphaned_login_profiles` при старте, `clear_all_browsing_data()` и `cleanup_all_login_webviews` при закрытии. Вторичные окна блокируются от IPC через `guard_ipc` (`apps/vessel-gui/src-tauri/src/lib.rs:946-961`) и от `vessel-img://`.
- **Bundled `ffmpeg.exe` (`apps/vessel-gui/src-tauri/src/commands/downloads.rs:351-394`, `apps/vessel-gui/src-tauri/tauri.conf.json:37`):**
  - Ищется только внутри каталога установленного приложения (без `cwd` и системного `PATH`) с обязательной сверкой SHA-256 константы `BUNDLED_FFMPEG_SHA256` против binary planting.
- **Фоновые циклы (`apps/vessel-gui/src-tauri/src/lib.rs:1583-1639`, `apps/vessel-gui/src-tauri/src/community.rs:985-1135`):** опрос здоровья серверов каждые 15с (`server-reconnected`), WS сообщества при онлайн-статусе и сброс `telemetry_outbox`.
- **Апдейтер и CI (`apps/vessel-gui/src-tauri/src/commands/system.rs:537-585`, `src/updater.rs:1-100`, `.github/workflows/package.yml`):**
  - `install_verified_update` (`apps/vessel-gui/src-tauri/src/commands/system.rs:537-585`) проверяет кэшированный Ed25519-верифицированный релиз и скачивает инсталлятор через `download_verified_installer_to_private_dir(&updates_root, ...)` в приватный каталог `update_staging_root(&core.paths.cache_dir)`.
  - Релизный `package.yml` проверяет синхронность версий манифестов и подписывает `SHA256SUMS.txt` ключом `VESSEL_RELEASE_SIGNING_KEY`.

## 4. Инварианты
- **`INV-IPC-1` (Доступность IPC и `vessel-img://` только из `main`):** вторичные WebView-окна отсекаются `apps/vessel-gui/src-tauri/capabilities/default.json:5`, `guard_ipc` (`apps/vessel-gui/src-tauri/src/lib.rs:946-961`) и проверкой `ctx.webview_label() != "main"` (`apps/vessel-gui/src-tauri/src/lib.rs:1022-1031`).
- **`INV-IPC-2` (Ограничение путей ФС реестром выбора):** чтение локальных файлов/папок со стороны GUI разрешено только для путей из `ApprovedPickerRegistry` (`apps/vessel-gui/src-tauri/src/commands/common.rs:147-276`).
- **`INV-IPC-3` (Fail-closed автообновление и проверенный `ffmpeg.exe`):** `install_verified_update` сверяет параметры IPC с Ed25519-кэшем и SHA-256 (`apps/vessel-gui/src-tauri/src/commands/system.rs:545-585`), а `ffmpeg.exe` запускается только при совпадении `BUNDLED_FFMPEG_SHA256` (`apps/vessel-gui/src-tauri/src/commands/downloads.rs:351-394`).

## 5. Известные проблемы и долги
- **Гонка событий при входе:** ранний эмит `"state"` в `apps/vessel-gui/src-tauri/src/commands/auth.rs` вызывает зависание волны (**`BUG-1`** в `TASKS.md`).
- **Поверхность OAuth WebView, `IMAGE_CACHE`, CSP шрифтов и `http://` (`SEC-3`):**
  1) в `build_isolated_login_window` нет `.on_new_window` (блокировки popup-окон на уровне Tauri WebviewWindowBuilder) и все 4 провайдера разделяют общий `COMMON_SSO_DOMAINS` (`apps/vessel-gui/src-tauri/src/commands/providers.rs:67-92,165-174`);
  2) `IMAGE_CACHE` (`apps/vessel-gui/src-tauri/src/lib.rs:643-648,869-870`) ограничен только по размеру одного элемента (`5 MiB`), без общего лимита записей/RAM;
  3) `apps/vessel-gui/index.html:7-8` и `apps/vessel-gui/src-tauri/tauri.conf.json:30` тянут `fonts.googleapis.com`/`fonts.gstatic.com`, а `fetch_image_direct` и `vessel-img://` (`apps/vessel-gui/src-tauri/src/lib.rs:1210,1218`) допускают открытый `http://` для обложек.
- **Устаревшие функции путей (`SEC-4`):** `get_database_path` (`apps/vessel-gui/src-tauri/src/commands/system.rs:268-271`) отдаёт legacy `core.paths.database_file` вместо профиля `UserManager`, а неиспользуемая `src/updater.rs:525-580` (`download_verified_installer`) ссылается на `std::env::temp_dir()`.
- **Пробелы CI и packaging (`BUILD-1`):** `.github/workflows/ci.yml` не запускает `tools/check.ps1`, `spec/` и `cargo tree`, а `.github/workflows/package.yml` не передаёт `VESSEL_OFFICIAL_SERVER_URL_EU` и содержит устаревший комментарий про ветку `main` вместо `release`.
- **Отсутствие интеграционного теста `guard_ipc` (`TEST-2`)** и проверка edge-кейсов `webview_cookies.rs` (**`TECH-1`**) в `TASKS.md`.

## 6. Открытые вопросы
- `[?]` Поведение `apps/vessel-gui/src-tauri/src/discord_rpc.rs` (приватность статусов/комнат в Discord Rich Presence) не регламентировано как отдельный инвариант.
