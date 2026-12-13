# План и итоги архитектурного рефакторинга Vessel Client — Цикл 1 (`2026-12-13`)

> **Статус:** Завершён (`M1`, `M3`, клиентские DTO/UI `M4a`, `M5` выполнены). Подробности распила ядра и фронтенда — в [2026-12-13-refactoring-2.md](2026-12-13-refactoring-2.md).

---

## 1. Цель цикла

Подготовить клиентское ядро `vessel-core`, мост `apps/vessel-gui/src-tauri` и React UI (`apps/vessel-gui/src`) к коммерческому росту, косметической подписке и безопасной командной разработке:
1. Жёсткое разделение клиентских и серверных зависимостей (`desktop-client` / `server-providers`) без попадания V8/`deno_core` в десктопный бинарник и без десктопных аудио-крейтов в серверный профиль.
2. Закрытие долгов безопасности, приватности и CI (`PRIV-1`, `PRIV-2`, `BUILD-1`, `SEC-3`, `SEC-4`, `BUG-1..3`, `TEST-3`, проверка дрейфа DTO и CSS-карантин).
3. Подготовка клиентского контракта косметической подписки (`/api/v1/account/entitlements`, `AccountContext`, `AccountPlanBadge`) без квот на прослушивание, скачивание или комнаты.

---

## 2. Выполненные клиентские вехи

- **M1 (CI, контракты, безопасность и приватность):**
  - В `.github/workflows/ci.yml` подключён `tools/check.ps1 -PublicCi`; в `.github/workflows/package.yml` добавлен проброс `VESSEL_OFFICIAL_SERVER_URL_EU` и актуализированы комментарии ветки `release`.
  - В `tests/spec_contracts.rs` добавлена проверка эталонов `spec/vectors/client-contracts.json`; унифицирована `is_private_external_playlist_url` (`PRIV-1`).
  - Удалены остаточные серверные пути из публичных модулей `src/lyrics.rs` и `src/provider/deezer/cache.rs` с переходом на передачу каталогов через конфигурацию/API (`PRIV-2`).
  - Усилена изоляция `SEC-3` (`.on_new_window`, разделение SSO-доменов по провайдерам, байтовый LRU-лимит `64 MiB` и HTTPS-only в `IMAGE_CACHE`, локальный шрифт Inter в бандле) и `SEC-4` (`get_database_path` через активный профиль, удалён неиспользуемый `%TEMP%`-код в `src/updater.rs`).
  - Закрыт `BUG-3` (авто-восстановление истёкшего потока в `src/runtime/playback.rs`) и устранены небезопасные `.lock().unwrap()` в потоковых горячих путях.
- **M3 (Границы `vessel-core`):**
  - Удалена неиспользуемая зависимость `open`; разведены feature-флаги `desktop-client` / `server-providers`; добавлен `[profile.server-release]` в `Cargo.toml`; проверка матрицы фич (`--no-default-features`, `--features desktop-client`, `--all-features`) встроена в `tools/check.ps1`.
- **M4a (Клиентский контракт косметической подписки):**
  - Добавлены протокольные DTO тарифа и entitlements (`AccountEntitlementsResponse` и сопутствующие типы в `src/protocol/billing.rs`), клиентский вызов `/api/v1/account/entitlements`, UI-контекст `AccountContext.tsx` и бейдж `AccountPlanBadge.tsx` (с CSS Module). Адаптер конкретной платёжной системы (`PAY-1` / `M4b`) осознанно отложен до выбора шлюза владельцем.
- **M5 (Tauri-мост, React и карантин CSS):**
  - Разбит `apps/vessel-gui/src-tauri/src/lib.rs` на `driver.rs`, `tray.rs`, `image_proxy.rs`, `session_sync.rs`, добавлен тест `guard_ipc_allows_only_main_window`.
  - Настроена проверка дрейфа контрактов Rust ↔ TS (`apps/vessel-gui/tools/check-contracts.mjs`), исправлены `BUG-1` и `BUG-2` (с тестами `apps/vessel-gui/tests/`), убран фоновый 4-секундный `setInterval(api.getState)` в `AppProvider.tsx`, добавлены CSS-переменные `--z-*` и карантин `styles.css` (`apps/vessel-gui/tools/check-css.mjs`).

---

## 3. Итоги

- Клиент, Tauri-мост и фронтенд переведены на проверяемые границы (`tools/check.ps1`) и подготовлены к дальнейшему распилу монолитов ядра/UI в [Цикле 2](2026-12-13-refactoring-2.md).
- Открытые продуктово-юридические решения (`LIC-1`, `PAY-1`, `SEC-1`, `DOC-8`) и оставшиеся технические задачи зафиксированы в [../../TASKS.md](../../TASKS.md).
