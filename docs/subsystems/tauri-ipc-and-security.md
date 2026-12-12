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
  - Права Tauri (`capabilities/default.json:1-12`) привязаны строго к `"windows": ["main"]` (события `allow-listen`/`unlisten`/`emit` и `allow-start-dragging`).
- **Валидация пути и изображений (`commands/common.rs:22-280`, `lib.rs:647-880`):**
  - Кастомный протокол `vessel-img://` и `fetch_image_bytes` принимают только растровые форматы, проходящие проверку сигнатур `detect_safe_raster_mime` (исключаются SVG и активный контент).
  - Локальные файлы и папки проходят через белый список выбранных пользователем путей (`approve_picked_file`, `approve_picked_folder`, `approve_local_track_path` в `commands/common.rs:147-276`), не допуская произвольного чтения ФС из WebView.
- **Фоновые циклы (`lib.rs`, `community.rs:985-1135`):**
  - Каждые 15 секунд опрашивается здоровье официальных серверов; при восстановлении связи генерируется событие `server-reconnected`.
  - WebSocket-клиент сообщества (`run_community_events_ws_loop`) и фоновый цикл присутствия приостанавливаются, пока `server_offline == true`.
  - Периодически сбрасывается батч `telemetry_outbox`.
- **Апдейтер (`src/updater.rs:1-100`) и CI (`.github/workflows/package.yml:1-200`):**
  - Релизный workflow проверяет совпадение версии `X.Y.Z` во всех 4 клиентских манифестах (`Cargo.toml`, `apps/vessel-gui/src-tauri/Cargo.toml`, `package.json`, `tauri.conf.json`) плюс `apps/vessel-server/Cargo.toml` (если присутствует), без кэша (`no rust-cache`) собирает установщик, а джоба `sign-and-publish` подписывает `SHA256SUMS.txt` ключом `VESSEL_RELEASE_SIGNING_KEY` (в защищённом GitHub Environment `release`).
  - В клиенте `updater.rs` работает строго fail-closed (макс. 5 редиректов, только `github.com`/`*.githubusercontent.com`, проверка `SHA256SUMS.txt.sig`, SHA-256 хеша и PE-заголовка `MZ`).

## 4. Инварианты
- **`INV-IPC-1` (Доступность IPC только из `main`):** ни одно вторичное/эфемерное окно (OAuth WebView для переноса лайков) не получает системные IPC-права (`capabilities/default.json:5`, проверка `window.label() == "main"` `[уточнить строки guard_ipc]`).
- **`INV-IPC-2` (Ограничение путей ФС реестром выбора):** чтение локальных файлов/директорий со стороны GUI возможно только для путей, одобренных через нативный диалог (`commands/common.rs:147-276`).
- **`INV-IPC-3` (Растровый белый список изображений):** ни одна SVG-картинка или HTML/JS-ответ не могут быть отданы через `vessel-img://` (`commands/common.rs:22-69`).
- **`INV-IPC-4` (Fail-closed автообновление и герметный CI):** обновление не устанавливается без валидной подписи Ed25519 над `SHA256SUMS.txt` и совпадения версии/PE-заголовка (`src/updater.rs:1-29`, `.github/workflows/package.yml:35,43-65,187-200`).
- **`INV-IPC-5` (Синхронность версий релизных манифестов):** релизная сборка блокируется, если версия в любом манифесте отличается от `PACKAGE_VERSION` (`.github/workflows/package.yml:43-65,150-156`).

## 5. Известные проблемы и долги
- При переходе авторизации (`auth_login`/`auth_register` в `commands/auth.rs:119-345`) Rust-драйвер рассылает `"state"` с `Authenticated` до окончания очистки/перезагрузки сессии на фронте — именно эта последовательность событий вызывает гонку загрузки «Моей волны».
- Команды `webview_cookies.rs` для извлечения cookies требуют аккуратного контроля версий WebView2 на разных редакциях Windows `[проверить edge cases]`.

## 6. Открытые вопросы
- `[?]` Зафиксировать точные строки `guard_ipc` и полного перечня команд `.invoke_handler(...)` в `apps/vessel-gui/src-tauri/src/lib.rs`.
- `[?]` Документировать механизм `discord_rpc.rs` (обновление Rich Presence и скрытие чувствительных названий/приватного режима, если предусмотрено).
