# Отчёт независимого ревью документации (Vessel Client)

**Дата:** 2026-12-12  
**Ревьюеры:** независимые read-only субагенты (`925b2647`, `dafcc17f`, `4f6bef47`), затем раунд 3 сеньор-ревьюеров без контекста (`94f39598` — Principal Architect, `9ab0265e` — Spec & Tooling, `11f243f9` — Security & Ops) + автоматический валидатор ссылок и `file:line`.  
**Охват:** все файлы `docs/`, `docs/adr/`, `docs/subsystems/`, `spec/`, `tools/`, `.githooks/`, `CONTRIBUTING.md`, `ROADMAP.md`, `TASKS.md` (публичный репозиторий `G:\vessel`).

## 1. Выявленные и исправленные замечания (Раунд 1)

### Critical (исправлено)
1. **Имя клиентской БД SQLite (`docs/ARCHITECTURE.md`):** исправлено `vessel.db` → `library.sqlite3` (`src/config.rs:32`, `src/user.rs:75-180`, `src/storage/mod.rs:1-60`; устаревшая тестовая ссылка `:473` убрана в Раунде 3).
2. **Условие отправки `x-vessel-credentials` и строки `is_pre_auth_path`:** уточнены `src/provider/remote.rs:282-305,745,771` с разграничением `should_attach_provider_credentials` и `is_pre_auth_path`.
3. **Строки `[features]` в `Cargo.toml` и условная компиляция `server-providers`:** исправлено `Cargo.toml:12-22`, `apps/vessel-gui/src-tauri/Cargo.toml:11` (`default-features = false`, пакет `vessel`), `src/runtime/providers.rs:135-153,238-289`.
4. **Поддержка AVIF в `detect_safe_raster_mime` (`docs/adr/0005`):** уточнён диапазон `apps/vessel-gui/src-tauri/src/commands/common.rs:22-51` (AVIF поддерживается на строках `44-49`).

### Minor (исправлены)
- Исправлены пути конфигурации `apps/vessel-gui/src-tauri/tauri.conf.json:30`, а устаревшие заглушки сверки заменены на подтверждённые строки (`lib.rs`, `storage/schema.rs`, `config.rs`, `protocol.rs`, `audio/http_source.rs`, `styles.css`, `useAutoplayAndQueue.ts`, `AppProvider.tsx`, `Home.tsx`, `home_sections/*`).

## 2. Раунд 2 (структура и точность баг-трекинга)

По результатам повторного аудита (`dafcc17f` + `4f6bef47`):
- Детальный построчный разбор `BUG-1` сведён в `TASKS.md`, без дублирования в ADR и `spec/contracts.md`.
- Добавлены `BUG-3` (перемотка `HttpRangeSource`), `TEST-3` (Rust-проверка `spec/vectors/client-contracts.json`), `TECH-1` (`webview_cookies.rs`), `DOC-9` (docstring в `src/model.rs:251-254`), а `DOC-8` дополнен полной картой `z-index`.

## 3. Раунд 3 (строгий аудит 3 сеньор-ревьюеров без контекста)

Три независимых ревьюера (`94f39598`, `9ab0265e`, `11f243f9`) провели жёсткую проверку без допусков относительно реального кода. Выявленные пробелы исправлены полностью:
1. **`spec/` контракты и генератор векторов (`9ab0265e`):**
   - `C-CANON-01`, `C-PRIV-01`, `C-SEMVER-01`, `C-FS-01`, `C-TOKEN-01`, `C-UI-01` приведены к 100% точному соответствию Rust-реализации: сохранение ведущих/хвостовых пробелов и BOM в `normalizeText`, `provider_key`, только ASCII-верхний регистр ID плейлистов YouTube, сырые сегменты URL (`//`), `compareSemver`/`normalizeVersion`, `trackFileName`, строгий `URL_SAFE_NO_PAD` + проверка `['\r','\n','\0']` + актуальный список 8 полей `UserCredentials` (`spotify_sp_dc`), реальный JSON-пэйлоад prototype pollution на `home.blockWidths`.
   - `spec/verify-contracts.mjs` дополнен настоящими per-case ассертами (включая проверку `"Artist - Track  Name 1.flac"`).
2. **`tools/check.ps1` и `.githooks/pre-commit` (`9ab0265e` + `11f243f9`):**
   - Закрыты обходы в проверках дерева: регистронезависимая сверка NTFS на `apps/vessel-server($|/)`, `.sqlite3`/`.wal`/`.shm`/`.env*`/`deploy*.py`, `git -c core.quotepath=false`, проверка добавленных строк diff в `pre-commit` (`grep '^+' | grep -v '^+++ '`), расширенные паттерны секретов (`vsl_dev_`, `y0_`, `VSLDPAPI1`, PEM), проверка всех зависимостей `cargo tree --locked -p vessel` по `default`/`normal`/`build`/`dev` + `cargo check --locked -p vessel` + `--lib --tests`, блок частичного стейджинга `spec/` и `try/finally` откат тестового кэша; хук переведён в `+x` (`git update-index --chmod=+x`) и активирован (`core.hooksPath`).
3. **Архитектура, подсистемы и новые ADR (`94f39598` + `11f243f9`):**
   - Описаны `App`/`Action`/`AppEffect`/`Runtime`/`GuiCore`/`driver_loop`/`persist`, профильный `UserManager` (`{data_dir}/Users/{profile}/library.sqlite3`), таблица `telemetry_meta` (где реально хранится `migrated_playlists_public_v3`), очистка в `clear_user_session_data`, `3` официальных слота серверов (`RU`/`PL`/`EU`), гибридная Волна (`src/wave/`, `src/recommendation/`) и реальный путь `install_verified_update` (`apps/vessel-gui/src-tauri/src/commands/system.rs:580`).
   - Добавлены [runtime-state-and-wave.md](../subsystems/runtime-state-and-wave.md) и ADR `0009` (`AudioEngine`/HLS/`ffmpeg.exe`), `0010` (OAuth WebView), `0011` (`UserManager` + гибридная Волна).
   - Исправлены фактические расхождения в `frontend-ui.md` (порядок/условия `Home.tsx`, JS-переопределение `--safe-area-bottom`, полная шкала `z-index` в `styles.css`).
4. **Гигиена публичного репо и новые задачи в бэклог (`94f39598` + `11f243f9`):**
   - Из `ROADMAP.md` и `docs/plans/2026-12-12-docs-bootstrap.md` вычищены утечки приватных тикетов/структуры бэкенда, из `TASKS.md` (`SEC-1`) удалены конкретные хеши старых коммитов, а `vessel-rpc.gif` и `vesselserver.zip` добавлены в `.gitignore`.
   - Заведены задачи **`PRIV-1`**, **`PRIV-2`**, **`BUILD-1`**, **`SEC-3`**, **`SEC-4`** по найденным багам, пробелам CI/OAuth WebView/кэша и устаревшим путям.

## 4. Вердикт
Все замечания раундов 1–3 отработаны без правки продового кода; итоговые прогоны валидации и `tools/check.ps1` фиксируются перед коммитом.
