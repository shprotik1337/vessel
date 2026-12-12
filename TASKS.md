# Трекер задач — Vessel Client

Статусы: `todo` · `in-progress` · `review` · `done` · `blocked (<чем>)` · `owner` (требует решения владельца).
Формат коммитов: `<ID>: <scope>: <summary>`.

---

## DOC-0. Подготовка документации и аудит истории секретов
**Статус:** done  
**Объём:** план итерации `docs/plans/2026-12-12-docs-bootstrap.md`, базовый `TASKS.md`, `.private/` в `.gitignore`, скан всей истории Git на секреты (без правки истории). Не включает правку продового кода.  
**Критерии приёмки:**
- `.private/` присутствует в `.gitignore`;
- скан истории Git выполнен по всем коммитам, результаты зафиксированы в отчёте владельцу;
- созданы план и трекер.

## DOC-1. Инвентаризация клиентской кодовой базы (только чтение)
**Статус:** done  
**Объём:** параллельный разбор `vessel-core` (`src/`, 91+ файл), `apps/vessel-gui/src-tauri` (18 Rust-файлов, `tauri.conf.json`, `capabilities/default.json`), `apps/vessel-gui/src` (React 18 / TS, кастомизация, `styles.css`), `Cargo.toml`, `.github/workflows/package.yml`; построение карты границ, форматов, SQLite-схемы и терминов.  
**Критерии приёмки:** зафиксированы все модули, границы и неявные контракты со ссылками `file:line`.  
**Зависит от:** DOC-0

## DOC-2. Архитектура, глоссарий и спецификации подсистем
**Статус:** done  
**Объём:** `docs/README.md`, `docs/ARCHITECTURE.md`, `docs/GLOSSARY.md` и спецификации ключевых подсистем (`docs/subsystems/*.md`) со ссылками `file:line`, нумерованными инвариантами `INV-*` и разделом «Открытые вопросы».  
**Критерии приёмки:** каждый тезис подтверждён `file:line` или помечен `[проверить]`; отсутствуют приватные серверные секреты и детали VPS.  
**Зависит от:** DOC-1

## DOC-3. Восстановление архитектурных решений (ADR)
**Статус:** done  
**Объём:** `docs/adr/README.md`, `0001-decision-records.md` и 7 восстановленных ADR (`0002`..`0008`) по ключевым решениям клиента.  
**Критерии приёмки:** каждый ADR содержит контекст с `file:line`, альтернативы, решение, критерии проверки, последствия и блок «Для владельца простыми словами».  
**Зависит от:** DOC-2

## DOC-4. Контракты и независимые эталонные векторы (`spec/`)
**Статус:** done  
**Объём:** схемы контрактов в `spec/contracts.md`, независимый генератор векторов (`spec/generate-vectors.mjs`), golden-векторы `spec/vectors/client-contracts.json` (позитивные и негативные), верификатор `spec/verify-contracts.mjs` и перечень непокрытых инвариантов.  
**Критерии приёмки:** генератор детерминированно воспроизводит векторы; продовый код не изменён.  
**Зависит от:** DOC-2

## DOC-5. Правила и автоматика проверки (`CONTRIBUTING.md`, `check.ps1`, хуки)
**Статус:** done  
**Объём:** `CONTRIBUTING.md`, единый скрипт `tools/check.ps1`, шаблон `.githooks/pre-commit`, актуализация локального `AGENTS.md` (в `.gitignore`).  
**Критерии приёмки:** `tools/check.ps1` прогоняет все проверки одной командой и завершается с кодом 0.  
**Зависит от:** DOC-4

## DOC-6. Финализация трекера и `ROADMAP.md`
**Статус:** done  
**Объём:** перенос всех найденных багов, непокрытых инвариантов и вопросов владельца (`owner`) в `TASKS.md` + честный `ROADMAP.md`.  
**Критерии приёмки:** каждая найденная проблема и непокрытый инвариант оформлены задачей с проверяемыми критериями приёмки.  
**Зависит от:** DOC-3, DOC-4, DOC-5

## DOC-7. Независимое ревью документации и итоги
**Статус:** done  
**Объём:** независимый ревьюер сверяет все ссылки `file:line`, ищет противоречия и пробелы; отчёт сохраняется в `docs/reviews/2026-12-12-docs-bootstrap-review.md`; вносятся правки и заполняются «Согласование» и «Итоги» плана.  
**Критерии приёмки:** замечания ревьюера отработаны, контрольные вопросы свежему агенту пройдены, `tools/check.ps1` зелёная.  
**Зависит от:** DOC-6

---

## Продуктовый и технический бэклог (по итогам инвентаризации)

## BUG-1. Исправить зависание спиннера «Моей волны» (`"Настраиваем под вас…"`) после входа через `AuthPage`
**Статус:** todo  
**Приоритет:** высокий  
**Объём:** при логине/регистрации (`apps/vessel-gui/src-tauri/src/commands/auth.rs:119-343`) Rust-драйвер рассылает `"state"` с `Authenticated` до вызова `resetSessionCaches("login")` в `apps/vessel-gui/src/App.tsx:399-408`; это запускает `regenerateWave` (`apps/vessel-gui/src/store/useAutoplayAndQueue.ts:748-824`, `waveBuildingRef = true`), а следом `onAccountChanged` (`1000-1019`) увеличивает `waveRequestIdRef` без сброса `waveBuildingRef` и `waveLoading`, из-за чего `finally` (`816-821`) пропускает очистку спиннера.  
**Критерии приёмки:**
- после входа/регистрации через `AuthPage` «Моя волна» загружает треки без ручного перезапуска приложения;
- `resetSessionCaches` (`apps/vessel-gui/src/store/AppProvider.tsx:303-330`) / `onAccountChanged` безопасно сбрасывает или отменяет незавершённую сборку волны с учётом `waveLoading` и `waveBuildingRef`;
- `tools/check.ps1` зелёная.

## BUG-2. Защитить кэш Home от сохранения оффлайн-заглушек и починить обновление при реконнекте
**Статус:** todo  
**Объём:** при старте до установки `server_offline = true` (гонка между `load_core` и `restore_and_hydrate_session` в `apps/vessel-gui/src-tauri/src/lib.rs:630,1560-1580` или единичный сетевой сбой) `src/recommendation/mixes.rs:784-813` синтезирует до 12 заглушек артистов без `artwork_url` и кэширует их в SQLite, а `apps/vessel-gui/src/pages/home_sections/ExploreSection.tsx:182-184` сохраняет непустые массивы без аватарок на 4 часа в `localStorage`. Кроме того, по событию `"vessel:server-reconnected"` секции `apps/vessel-gui/src/pages/home_sections/ExploreSection.tsx:107-109,133-150`, `apps/vessel-gui/src/pages/home_sections/RecommendationsSection.tsx:92-98,207-232` и `apps/vessel-gui/src/pages/home_sections/PersonalMixesSection.tsx:65-67,89-93,112` только инкрементируют `reloadTick`, возвращая старый кэш (в отличие от `apps/vessel-gui/src/pages/home_sections/ChartsSection.tsx:247-266`).  
**Критерии приёмки:**
- заглушки без `artwork_url` / оффлайн-фолбэки не кэшируются в SQLite и 4-часовой `localStorage`;
- после `"vessel:server-reconnected"` `ExploreSection`, `RecommendationsSection` и `PersonalMixesSection` принудительно перезапрашивают свежие данные (игнорируя устаревший оффлайн-кэш).

## BUG-3. Автообновление истёкшего relay-URL при перемотке в `HttpRangeSource`
**Статус:** todo  
**Объём:** на длинных потоках при протухшем relay-URL или обрыве при перемотке `HttpRangeSource` (`docs/subsystems/audio-engine.md`) отдаёт ошибку вместо прозрачного перерезолва `PlaybackSource` на уровне `src/runtime/playback.rs`.  
**Критерии приёмки:** при 403/410 или истечении ссылки в процессе перемотки `Runtime` перезапрашивает источник у провайдера и продолжает воспроизведение с нужной позиции.

## TEST-1. Покрыть unit-тестами `configSanitizer.ts` и гонки очереди/волны на фронтенде (`INV-UI-2`)
**Статус:** todo  
**Объём:** подключить легковесный JS test runner (например `node --test` / `vitest`) для проверки защиты от `__proto__`/`constructor`/`prototype`, миграции legacy-полей кастомизации и сценария `BUG-1`.  
**Критерии приёмки:** тесты запускаются из `tools/check.ps1` и проверяют как позитивные конфиги, так и попытку prototype pollution.

## TEST-2. Добавить интеграционный тест изоляции IPC для вторичных WebView-окон (`INV-C4`)
**Статус:** todo  
**Объём:** проверка в `apps/vessel-gui/src-tauri` того, что любое окно с `label != "main"` отклоняется `guard_ipc` (`apps/vessel-gui/src-tauri/src/lib.rs:946-961`).  
**Критерии приёмки:** автотест в `apps/vessel-gui/src-tauri` стабильно проходит в `cargo test`.

## TEST-3. Двусторонний Rust-тест в `vessel-core` по golden-векторам `spec/vectors/client-contracts.json`
**Статус:** todo  
**Объём:** добавить интеграционный тест, читающий `spec/vectors/client-contracts.json` и сверяющий `TrackRef::canonical_key`, `is_private_external_playlist_url_str`, `is_private_playlist_title`, `parse_semver`, `is_windows_reserved_device_name` и декодирование `UserCredentials`.  
**Критерии приёмки:** при расхождении эталонов `spec/` и Rust-кода падает `cargo test --locked -p vessel-core`.

## TECH-1. Аудит edge-кейсов извлечения cookies (`webview_cookies.rs`) на разных версиях WebView2
**Статус:** todo  
**Объём:** проверить устойчивость `apps/vessel-gui/src-tauri/src/webview_cookies.rs` на разных редакциях/версиях Windows WebView2 при эфемерном входе для переноса лайков.  
**Критерии приёмки:** подтверждены границы таймингов/таймаутов и поведение при очистке временного профиля WebView.

## DOC-9. Актуализировать устаревший doc-комментарий над `Playlist::is_public` (`src/model.rs`)
**Статус:** todo  
**Объём:** doc-комментарий на `src/model.rs:251-254` всё ещё описывает дефолт `false` для вручную созданных плейлистов, хотя `Playlist::new` (`src/model.rs:270`) задаёт `true` (`false` используется лишь при десериализации старого JSON).  
**Критерии приёмки:** комментарий в `src/model.rs:251-254` точно отражает фактическую семантику `Playlist::new` и `#[serde(default)]`.

## SEC-1. Решение по ранним коммитам с упоминанием старого доменного суффикса в истории Git
**Статус:** owner  
**Контекст:** при сканировании всей истории `git log --all -p` найдены только два старых коммита (`706806fb`, `a8cc2ae2`) в `src/config.rs`, где проверялся ныне удалённый суффикс домена (секреты, пароли, приватные ключи и реальные IP в истории публичного репо отсутствуют).  
**Критерии приёмки:** решение владельца — оставить историю как есть (если суффикс более не используется/не критичен) или выполнить очистку истории (`git-filter-repo`) перед публичным релизом.

## DOC-8. Подтвердить ADR (`0002`–`0008`), шкалу CSS `z-index` и тёмный `AuthPage` в Light-теме
**Статус:** owner  
**Контекст:**
1. Решения `ADR-0002`..`ADR-0008` выведены из кода со статусом `восстановлено`.
2. В `apps/vessel-gui/src/styles.css` разрозненные слои `z-index` (`0`, `2`, `50`, `1000`, `9998–10000`, `50000` для `.settings-modal-backdrop` на `13724`, `60000` `.ov`, `65000` `.mini-ctx-menu`, `70000` `.toast-wrap` на `1669`, `99998`/`99999` `.screen-drop-zone*` на `5320,5333`) требуют вынесения в единую шкалу CSS-переменных.
3. `apps/vessel-gui/src/pages/AuthPage.tsx:21` и `apps/vessel-gui/src/components/auth/auth.css:104-118` жёстко задают `#000000` (исключение из `INV-UI-1` для Light-темы).
**Критерии приёмки:** владелец подтверждает статус ADR (`принято`), целевую таблицу `z-index` (включая, нужно ли дроп-зонам перекрывать тосты) и решение, оставлять ли `AuthPage` всегда AMOLED `#000000` или адаптировать под Light-тему.
