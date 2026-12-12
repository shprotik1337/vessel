# Отчёт независимого ревью документации (Vessel Client)

**Дата:** 2026-12-12  
**Ревьюер:** независимый read-only субагент (`research`, модель `flash`, ID `925b2647`) + автоматический валидатор ссылок и `file:line`.  
**Охват:** все файлы `docs/`, `docs/adr/`, `docs/subsystems/`, `spec/`, `CONTRIBUTING.md`, `ROADMAP.md`, `TASKS.md` (публичный репозиторий `G:\vessel`).

## 1. Выявленные и исправленные замечания

### Critical (все исправлены)
1. **Имя клиентской БД SQLite (`docs/ARCHITECTURE.md`):** исправлено `vessel.db` → `library.sqlite3` (`src/config.rs:32`, `src/user.rs:86`, `src/storage/mod.rs:473`).
2. **Условие отправки `x-vessel-credentials` и строки `is_pre_auth_path` (`docs/ARCHITECTURE.md`, `docs/GLOSSARY.md`, `docs/subsystems/providers-and-resolver.md`, `docs/adr/0004`):** исправлено `880-904` → `src/provider/remote.rs:282-305,745,771` с разграничением `should_attach_provider_credentials` и `is_pre_auth_path`.
3. **Строки `[features]` в `Cargo.toml` и условная компиляция `server-providers` (`docs/ARCHITECTURE.md`, `docs/GLOSSARY.md`, `docs/subsystems/providers-and-resolver.md`, `docs/adr/README.md`, `docs/adr/0003`):** исправлено `Cargo.toml:12-22`, `apps/vessel-gui/src-tauri/Cargo.toml:11` (`default-features = false`, имя пакета `vessel`), `src/runtime/providers.rs:135-153,238-289`.
4. **Поддержка AVIF в `detect_safe_raster_mime` (`docs/adr/0005`):** убрана неточная оговорка о неподдерживаемости AVIF и уточнён диапазон `apps/vessel-gui/src-tauri/src/commands/common.rs:22-51` (AVIF поддерживается на строках `44-49`).

### Minor (исправлены)
- Исправлены опечатка `apps/vessel-gui/tauri.conf.json` (несуществующий путь) → `apps/vessel-gui/src-tauri/tauri.conf.json:30` и все сокращённые пути без префиксов (`apps/vessel-gui/...`).
- Заменены `[проверить]` на точные строки: цикл переподключения (`apps/vessel-gui/src-tauri/src/lib.rs:1583-1627`), тикер телеметрии (`1629-1639`, `1894-2020`), `guard_ipc` (`apps/vessel-gui/src-tauri/src/lib.rs:946-961`), `telemetry_outbox` (`src/storage/schema.rs:107-116`), `PublicOnlyDnsResolver` (`src/config.rs:187-195,226-319`), `PlatformChartsResponse` (`src/protocol.rs:1249-1332`), `HTTP_CHUNK_BYTES`/`blocked_from` (`src/audio/http_source.rs:20,68,551-553`), `.toast-wrap` (`apps/vessel-gui/src/styles.css:1669`), `BUG-1`/`BUG-2` (точные строки `useAutoplayAndQueue.ts`, `AppProvider.tsx`, `ExploreSection.tsx`, `RecommendationsSection.tsx`, `apps/vessel-gui/src-tauri/src/commands/catalog.rs:677`).

## 2. Контрольные вопросы свежего разработчика (пройдены)
1. Изоляция V8 (`deno_core`) и парсеров через `default-features = false` + проверка `cargo tree -p vessel` и `cargo test --no-default-features` в `tools/check.ps1` — подтверждено.
2. Три контура защиты глобальных Чартов (`is_qualifying_play` + квоты, фильтрация приватных URL/названий на клиенте и сервере, санитизация `web_url` и allowlist CDN обложек) — подтверждено.
3. Диагностика и фиксация `BUG-1` (гонка `AuthPage` -> `"state"` -> `resetSessionCaches("login")` -> `onAccountChanged`) — подтверждено по коду и `TASKS.md`.

## 3. Раунд 2 (2 независимых аудитора без контекста: структура и сверка с кодом)

По запросу владельца проведена повторная независимая оценка (`dafcc17f` + `4f6bef47`) по разграничению ролей документов и точности описания проблем:
- **Дедупликация баг-трекинга:** детальный построчный разбор `BUG-1` оставлен только в `TASKS.md`; убрано дублирование из `ADR-0008`, `spec/contracts.md`, сокращены описания в `docs/ARCHITECTURE.md` и `docs/subsystems/*.md` до коротких ссылок на ID.
- **Уточнены задачи и пропуски:** дополнена причина `BUG-2` (`src/recommendation/mixes.rs:784-813` + гонка на старте до `server_offline` + пропуск обновления в `PersonalMixesSection.tsx`), добавлены `BUG-3` (перемотка `HttpRangeSource`), `TEST-3` (двустороннее чтение `spec/vectors/*.json` из Rust), `TECH-1` (`webview_cookies.rs`), `DOC-9` (устаревший docstring в `src/model.rs:251-254`), а `DOC-8` дополнен полной картой `z-index` (вплоть до `50000`, `99998`, `99999`) и исключением `AuthPage` `#000000`.
- **Чистка подсистем:** в `tauri-ipc-and-security.md` добавлен обработчик локальных обоев `data_dir/wallpapers` (`apps/vessel-gui/src-tauri/src/lib.rs:1050-1206`), в `providers-and-resolver.md` и `storage-and-secrets.md` убраны описания штатного поведения из разделов «Известные проблемы и долги».

## 4. Вердикт
Все замечания обоих раундов отработаны, битых ссылок и секретов в публичном дереве нет, `tools/check.ps1` проходит с кодом `0`.
