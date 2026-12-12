# Подсистема: Tauri 2 IPC, прокси, апдейтер и границы безопасности

## 1. Зачем нужна
Оборачивает `vessel-core` в десктопное окно Windows WebView2 без рамки (`decorations: false`, `devtools: false`), изолирует привилегированные команды от недоверенного контента, проксирует и проверяет обложки треков (`vessel-img://`) и обеспечивает безопасную доставку обновлений с проверкой подписи Ed25519.

## 2. Границы подсистемы
- **Конфигурация окна и прав:** `apps/vessel-gui/src-tauri/tauri.conf.json`, `capabilities/default.json`.
- **Точка входа и прокси:** `apps/vessel-gui/src-tauri/src/lib.rs`, `main.rs`, `community.rs`, `discord_rpc.rs`, `webview_cookies.rs`.
- **Команды IPC:** `apps/vessel-gui/src-tauri/src/commands/*.rs` (`auth.rs`, `catalog.rs`, `common.rs`, `community.rs`, `downloads.rs`, `library.rs`, `local.rs`, `playback.rs`, `providers.rs`, `system.rs`, `users.rs`, `window.rs`).
- **Обновление и сборка:** `src/updater.rs`, `.github/workflows/package.yml`.

## 3. Внутреннее устройство
- **Окно и CSP (`apps/vessel-gui/src-tauri/tauri.conf.json:13-32`):**
  - Главное окно `main` (1120×720, min 900×520), `devtools: false`.
  - Строгий CSP: `default-src 'self'; script-src 'self'; object-src 'none'; form-action 'none'; frame-ancestors 'none'`; загрузка изображений ограничена `'self'`, `asset:`, `data:`, `blob:` и `vessel-img://`.
  - Права Tauri (`apps/vessel-gui/src-tauri/capabilities/default.json:1-12`) привязаны строго к `"windows": ["main"]` (события `allow-listen`/`unlisten`/`emit` и `allow-start-dragging`).
- **Валидация пути и изображений (`apps/vessel-gui/src-tauri/src/commands/common.rs:22-280`, `apps/vessel-gui/src-tauri/src/lib.rs:647-889,1050-1206`):**
  - Кастомный протокол `vessel-img://` (`apps/vessel-gui/src-tauri/src/lib.rs:1280-1304`) и `fetch_image_bytes` (`781-880`) принимают только растровые форматы, проходящие проверку сигнатур `detect_safe_raster_mime` (`apps/vessel-gui/src-tauri/src/commands/common.rs:22-51`, включая PNG/JPEG/GIF/WebP/BMP/AVIF), исключая SVG и активный контент.
  - Для пользовательских обоев `vessel-img://` поддерживает параметры `?file=` / `file://`, строго изолированные в каталоге `data_dir/wallpapers` (`apps/vessel-gui/src-tauri/src/lib.rs:1050-1206`: отказ UNC/DeviceNS/ADS/относительных путей и симлинков до `canonicalize` + проверка `detect_safe_raster_mime`).
  - Локальные файлы и папки проходят через белый список выбранных пользователем путей (`approve_picked_file`, `approve_picked_folder`, `approve_local_track_path` в `apps/vessel-gui/src-tauri/src/commands/common.rs:147-276`), не допуская произвольного чтения ФС из WebView.
- **Фоновые циклы (`apps/vessel-gui/src-tauri/src/lib.rs:1583-1639`, `apps/vessel-gui/src-tauri/src/community.rs:985-1135`):**
  - Каждые 15 секунд опрашивается здоровье официальных серверов (`apps/vessel-gui/src-tauri/src/lib.rs:1583-1627`); при восстановлении связи генерируется событие `server-reconnected`.
  - WebSocket-клиент сообщества (`run_community_events_ws_loop`) и фоновый цикл присутствия приостанавливаются, пока `server_offline == true`.
  - Периодически сбрасывается батч `telemetry_outbox` (`apps/vessel-gui/src-tauri/src/lib.rs:1629-1639,1894-2020`).
- **Апдейтер (`src/updater.rs:1-100`) и CI (`.github/workflows/package.yml:1-200`):**
  - Релизный workflow проверяет совпадение версии `X.Y.Z` во всех 4 клиентских манифестах (`Cargo.toml`, `apps/vessel-gui/src-tauri/Cargo.toml`, `package.json`, `tauri.conf.json`) плюс `apps/vessel-server/Cargo.toml` (если присутствует), без кэша (`no rust-cache`) собирает установщик, а джоба `sign-and-publish` подписывает `SHA256SUMS.txt` ключом `VESSEL_RELEASE_SIGNING_KEY` (в защищённом GitHub Environment `release`).
  - В клиенте `src/updater.rs` работает строго fail-closed (макс. 5 редиректов, только `github.com`/`*.githubusercontent.com`, проверка `SHA256SUMS.txt.sig`, SHA-256 хеша и PE-заголовка `MZ`).

## 4. Инварианты
- **`INV-IPC-1` (Доступность IPC только из `main`):** ни одно вторичное/эфемерное окно (OAuth WebView для переноса лайков) не получает системные IPC-права (`apps/vessel-gui/src-tauri/capabilities/default.json:5`, проверка `guard_ipc` `window.label() == "main"` в `apps/vessel-gui/src-tauri/src/lib.rs:946-961`, список команд `.invoke_handler(...)` на `1307-1510`).
- **`INV-IPC-2` (Ограничение путей ФС реестром выбора):** чтение локальных файлов/директорий со стороны GUI возможно только для путей, одобренных через нативный диалог (`apps/vessel-gui/src-tauri/src/commands/common.rs:147-276`).
- **`INV-IPC-3` (Растровый белый список изображений):** ни одна SVG-картинка или HTML/JS-ответ не могут быть отданы через `vessel-img://` (`apps/vessel-gui/src-tauri/src/commands/common.rs:22-51`).
- **`INV-IPC-4` (Fail-closed автообновление и герметный CI):** обновление не устанавливается без валидной подписи Ed25519 над `SHA256SUMS.txt` и совпадения версии/PE-заголовка (`src/updater.rs:1-29`, `.github/workflows/package.yml:35,43-65,187-200`).
- **`INV-IPC-5` (Синхронность версий релизных манифестов):** релизная сборка блокируется, если версия в любом манифесте отличается от `PACKAGE_VERSION` (`.github/workflows/package.yml:43-65,150-156`).

## 5. Известные проблемы и долги
- **Гонка событий при входе:** ранний эмит `"state"` с `Authenticated` в `apps/vessel-gui/src-tauri/src/commands/auth.rs:178,260,323-336` провоцирует гонку загрузки «Моей волны» на фронте (детали и критерии исправления — **`BUG-1`** в `TASKS.md`).
- **Отсутствие интеграционного теста `guard_ipc`:** изоляция вторичных WebView-окон (`label != "main"`) пока не проверяется автотестом (заведено как **`TEST-2`** в `TASKS.md`).
- **Cookies WebView2:** извлечение cookies через `apps/vessel-gui/src-tauri/src/webview_cookies.rs` требует проверки edge-кейсов на разных версиях Windows WebView2 (заведено как **`TECH-1`** в `TASKS.md`).

## 6. Открытые вопросы
- Поведение `apps/vessel-gui/src-tauri/src/discord_rpc.rs` (приватность статусов в Discord Rich Presence) не регламентировано как отдельный инвариант.
