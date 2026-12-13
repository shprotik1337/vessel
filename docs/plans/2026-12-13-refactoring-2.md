# План и итоги архитектурного рефакторинга Vessel — Цикл 2 (`2026-12-13`)

> **Статус:** Завершён (`C2-1`, `C2-2`, `C2-3`, `C2-4` выполнены без изменения публичного API и поведения). Предыдущий цикл: [2026-12-13-refactoring-1.md](2026-12-13-refactoring-1.md).

---

## 1. Цель цикла

Устранить оставшиеся крупные монолиты внутри `vessel-core` и ключевых подсистем `apps/vessel-gui`, оставшиеся после серверного и инфраструктурного рефакторинга Цикла 1 — без ломки работающего стриминга/аудио, фиче-гейтов (`desktop-client` / `server-providers`) и дизайн-системы `vessel-ui`.

---

## 2. Выполненные спринты

### C2-1. Контракты и конфигурация ядра (`src/protocol/`, `src/config/`)
- **`src/protocol.rs` (2 143 строки) → `src/protocol/`**:
  - `mod.rs` (реэкспорт и общая вспомогательная функция `redacted_opt`), `catalog.rs`, `auth.rs`, `user.rs`, `telemetry.rs`, `community.rs`, `billing.rs`, `tests.rs`.
  - Обновлён [apps/vessel-gui/tools/check-contracts.mjs](../../apps/vessel-gui/tools/check-contracts.mjs) для сканирования всех `*.rs` в каталоге `src/protocol/`.
- **`src/config.rs` (1 605 строк) → `src/config/`**:
  - `mod.rs`, `paths.rs` (`AppPaths` с `#[cfg(feature = "desktop-client")]`, `HotkeyBindings`), `ssrf.rs` (`PublicOnlyDnsResolver`, `enable_strict_server_ssrf_mode`, валидация URL), `release_sig.rs` (Ed25519 + SHA-256), `endpoints.rs` (официальные узлы, health-пробы и failover), `settings.rs` (`AppConfig`, `VesselServerConfig`, `DiscordRpcSettings`), `tests.rs`.

### C2-2. Удалённый транспорт и Vault Sync (`src/provider/remote/`, `src/vault_sync/`)
- **`src/provider/remote.rs` (2 243 строки) → `src/provider/remote/`**:
  - `mod.rs` (`ServerClient`, `VaultTransportError`), `transport.rs` (failover, capped decode, `ensure_secure_transport`), `auth_flow.rs` (refresh/PoW/`resolve_active_bearer`), `catalog.rs`, `auth_user.rs`, `telemetry.rs`, `community.rs`, `server_provider.rs` (`ServerProvider`), `tests.rs`.
- **`src/vault_sync.rs` (1 462 строки) → `src/vault_sync/`**:
  - `mod.rs` (`ACCOUNT_GENERATION`, `VAULT_SYNC_LOCK`, ключи namespace), `local.rs`, `sync.rs`, `tests.rs` (все сценарии изоляции аккаунтов, конфликтов версий и гонок поколений).

### C2-3. Стейт приложения и рантайм (`src/app/`, `src/runtime/`)
- **`src/app.rs` (1 144 строки) → `src/app/`**:
  - `mod.rs` (`PlaybackStatus`, `PlayerState`, `App`, `load`, `queue_snapshot`, `take_effects`), `actions.rs` (`handle`, `handle_audio_event`), `controls.rs` (`control_*`, навигация по очереди), `gui.rs` (`gui_*`), `tests.rs`.
- **`src/runtime/mod.rs` (1 072 строки) → `src/runtime/{mod,dispatch,poll,tests}.rs`**:
  - Сохранены все `#[cfg(feature = "desktop-client")]`-гейты и безусловный экспорт `playback_resolver` / `providers` для сервера.

### C2-4. Крупные клиентские модули (`apps/vessel-gui/src/`)
- **`pages/Artist.tsx` (1 745 → 379 строк) → `pages/artist/`**:
  - `artistUtils.ts`, `useArtistData.ts`, `ArtistHeroSkeleton.tsx`, `ArtistHeroHeader.tsx`, `ArtistReleaseCard.tsx`, `ArtistReleasePreview.tsx`, `ArtistSubViews.tsx`.
- **`store/useAutoplayAndQueue.ts` (1 221 → 365 строк) → `store/queue/`**:
  - `waveStorage.ts`, `useQueueExpansion.ts`, `useShuffleControls.ts`, `useWaveControls.ts`. Сохранены BUG-1 (`cancelWaveOnAccountChange` + `vessel:account-changed`), обрезка хвоста autoplay при `repeat !== "off"` и все события/ключи `localStorage`.
- **`customization/CustomizationContext.tsx` (1 203 → 179 строк) → `customization/`**:
  - `layoutTransforms.ts`, `useCustomizationSync.ts`, `useChromeControls.ts`, `useThemePresets.ts`. Сохранены все экспорты, облачная синхронизация, слоты пресетов и живой предпросмотр тем под будущую косметическую монетизацию.

---

## 3. Осознанно отложено на будущее (правило бойскаута)

Чтобы не вносить лишний регрессионный риск без текущей продуктовой задачи:
1. **`apps/vessel-gui/src/pages/Room.tsx` (1 250 строк) и `pages/Community.tsx` (1 168 строк):** не дробить без конкретной фичи; распилить в момент добавления новых косметических/социальных возможностей комнат (синхронизация хоста и контекстные меню требуют осторожной проверки вживую).
2. **`EqualizerPopover.tsx` (1 055 строк), `WaveSection.tsx` (1 000 строк) и `styles.css` (19 059 строк):** `styles.css` зафиксирован под карантином `check-css.mjs`; новые и перерабатываемые экраны переводятся на CSS Modules постепенно.
3. **`src/provider/youtube/*` и `src/audio/http_source.rs`:** продакшен-горячие модули стриминга/аудио — трогать только точечно при исправлении багов или расширении провайдерного покрытия тестами.

---

## 4. Итоговая проверка Цикла 2

После завершения `C2-4` выполнены полные проверки:
- `apps/vessel-gui`: `npm.cmd run build` (`tsc && vite build`), `lint:css` (`!important=1174/1174`, модульный CSS чист), `check:contracts` (Rust ↔ TS DTO), `npm.cmd run test` (`BUG-1`, `BUG-2`).
- `tools/check.ps1`: проверка секретов, `spec/`-векторов, зависимостей `cargo tree` (клиент без V8, серверная граница без десктопных аудио-крейтов), тесты `vessel` (`11 passed`) и тесты `vessel-core` на всех 3 фиче-конфигурациях (`--no-default-features`, `--features desktop-client`, `--all-features`) + `spec_contracts`.
