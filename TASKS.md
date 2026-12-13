# Трекер задач — Vessel Client

Статусы: `todo` · `in-progress` · `review` · `done` · `blocked (<чем>)` · `owner` (требует решения владельца).
Формат коммитов: `<ID>: <scope>: <summary>`.

---

## DOC-0. Подготовка документации и аудит истории секретов
**Статус:** done  
**Объём:** план итерации `docs/plans/2026-12-12-docs-bootstrap.md`, базовый `TASKS.md`, `.private/` и локальные бинарные/архивные артефакты (`vessel-rpc.gif`, `vesselserver.zip`) в `.gitignore`, скан всей истории Git на секреты (без правки истории). Не включает правку продового кода.  
**Критерии приёмки:**
- `.private/`, `vessel-rpc.gif` и `vesselserver.zip` присутствуют в `.gitignore`;
- скан истории Git выполнен по всем коммитам, результаты зафиксированы;
- созданы план и трекер.

## DOC-1. Инвентаризация клиентской кодовой базы (только чтение)
**Статус:** done  
**Объём:** параллельный разбор `vessel-core` (`src/`: ядро, аудио, `wave/`, `recommendation/`, `user.rs`, `runtime/`), `apps/vessel-gui/src-tauri` (`tauri.conf.json`, `capabilities/default.json`, `lib.rs`, `commands/*.rs`, `webview_cookies.rs`), `apps/vessel-gui/src` (React 18 / TS, кастомизация, `styles.css`), `Cargo.toml`, `.github/workflows/*.yml`; построение карты границ, форматов, SQLite-схемы и терминов.  
**Критерии приёмки:** зафиксированы все модули, границы и неявные контракты со ссылками `file:line`.  
**Зависит от:** DOC-0

## DOC-2. Архитектура, глоссарий и спецификации подсистем
**Статус:** done  
**Объём:** `docs/README.md`, `docs/ARCHITECTURE.md`, `docs/GLOSSARY.md` и 6 спецификаций подсистем (`docs/subsystems/*.md`, включая `runtime-state-and-wave.md`) со ссылками `file:line`, нумерованными инвариантами `INV-*` и разделом «Открытые вопросы».  
**Критерии приёмки:** каждый тезис подтверждён `file:line`; отсутствуют приватные серверные секреты, адреса VPS и детали приватного бэкенда.  
**Зависит от:** DOC-1

## DOC-3. Восстановление архитектурных решений (ADR)
**Статус:** done  
**Объём:** `docs/adr/README.md`, `0001-decision-records.md` и 10 восстановленных ADR (`0002`..`0011`) по ключевым решениям клиента (включая `AudioEngine`/HLS, изолированный OAuth WebView, `UserManager` и гибридную Волну).  
**Критерии приёмки:** каждый ADR содержит контекст с `file:line`, альтернативы, решение, критерии проверки, последствия и блок «Для владельца простыми словами».  
**Зависит от:** DOC-2

## DOC-4. Контракты и независимые эталонные векторы (`spec/`)
**Статус:** done  
**Объём:** схемы контрактов в `spec/contracts.md`, независимый генератор векторов (`spec/generate-vectors.mjs`), golden-векторы `spec/vectors/client-contracts.json` (`schemaVersion: 2`, позитивные и негативные), верификатор `spec/verify-contracts.mjs` с per-case ассертами и перечень непокрытых инвариантов.  
**Критерии приёмки:** генератор детерминированно воспроизводит векторы; продовый код не изменён.  
**Зависит от:** DOC-2

## DOC-5. Правила и автоматика проверки (`CONTRIBUTING.md`, `check.ps1`, хуки)
**Статус:** done  
**Объём:** `CONTRIBUTING.md`, единый скрипт `tools/check.ps1` (case-insensitive проверка дерева и расширений БД/секретов, UTF-8 paths, `spec/`, `npm run build`, `cargo check -p vessel`, `cargo tree -p vessel`, `cargo test`), активированный `.githooks/pre-commit`, актуализация локального `AGENTS.md` (в `.gitignore`).  
**Критерии приёмки:** `tools/check.ps1` прогоняет все проверки одной командой и завершается с кодом 0.  
**Зависит от:** DOC-4

## DOC-6. Финализация трекера и `ROADMAP.md`
**Статус:** done  
**Объём:** перенос всех найденных багов, пробелов безопасности/гигиены/CI, непокрытых инвариантов и вопросов владельца (`owner`) в `TASKS.md` + честный `ROADMAP.md`.  
**Критерии приёмки:** каждая найденная проблема и непокрытый инвариант оформлены задачей с проверяемыми критериями приёмки.  
**Зависит от:** DOC-3, DOC-4, DOC-5

## DOC-7. Независимое ревью документации и итоги
**Статус:** done  
**Объём:** три раунда независимого ревью (включая аудит 3 сеньор-ревьюеров без контекста), валидация ссылок и `file:line`, отчёт `docs/reviews/2026-12-12-docs-bootstrap-review.md`, финальная проверка `tools/check.ps1` и заполнение разделов плана.  
**Критерии приёмки:** замечания ревьюеров отработаны, битых ссылок и утечек в публичном дереве нет, `tools/check.ps1` зелёная.  
**Зависит от:** DOC-6

---

## Продуктовый и технический бэклог (по итогам инвентаризации и ревью)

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
**Объём:** при старте до установки `server_offline = true` (`apps/vessel-gui/src-tauri/src/lib.rs:630,1560-1580`) `src/recommendation/mixes.rs:784-813` синтезирует до 12 заглушек артистов без `artwork_url` и кэширует их в SQLite, а `apps/vessel-gui/src/pages/home_sections/ExploreSection.tsx:182-184` сохраняет непустые массивы без аватарок на 4 часа в `localStorage`. Кроме того, по событию `"vessel:server-reconnected"` секции `apps/vessel-gui/src/pages/home_sections/ExploreSection.tsx:107-109,133-150`, `apps/vessel-gui/src/pages/home_sections/RecommendationsSection.tsx:92-98,207-232` и `apps/vessel-gui/src/pages/home_sections/PersonalMixesSection.tsx:65-67,89-93,112` только инкрементируют `reloadTick`, возвращая старый кэш (в отличие от `apps/vessel-gui/src/pages/home_sections/ChartsSection.tsx:247-266`).  
**Критерии приёмки:**
- заглушки без `artwork_url` / оффлайн-фолбэки не кэшируются в SQLite и 4-часовой `localStorage`;
- после `"vessel:server-reconnected"` `ExploreSection`, `RecommendationsSection` и `PersonalMixesSection` принудительно перезапрашивают свежие данные.

## BUG-3. Автообновление истёкшего relay-URL при перемотке в `HttpRangeSource`
**Статус:** done  
**Объём:** на длинных потоках при протухшем relay-URL или обрыве при перемотке `HttpRangeSource` (`docs/subsystems/audio-engine.md`) отдаёт ошибку вместо прозрачного перерезолва `PlaybackSource` на уровне `src/runtime/playback.rs`.  
**Критерии приёмки:** при 401/403/410 или обрыве ссылки в процессе воспроизведения/перемотки `Runtime::try_recover_expired_stream` перезапрашивает источник у провайдера (до 2 попыток) и продолжает воспроизведение с `position_ms` через `AudioEngine::play_at`.

## PRIV-1. Синхронизировать JS `isPrivateExternalPlaylistUrl` с эталоном Rust (`src/model.rs`)
**Статус:** done  
**Приоритет:** высокий  
**Объём:** функция `isPrivateExternalPlaylistUrl` в `apps/vessel-gui/src/lib/utils.ts:595-665` не распознаёт сокращённый домен `youtu.be` (хотя Rust `is_private_external_playlist_url_str` на `src/model.rs:417-471` его разрешает) и расходится по неизвестным хостам и префиксам `FE*`/`MPRE*`. При создании/миграции UI может показывать некорректный статус приватности.  
**Критерии приёмки:**
- правила доменов (`youtu.be`) и префиксов плейлистов в `apps/vessel-gui/src/lib/utils.ts` на 100% совпадают с `src/model.rs:417-471`;
- обе реализации проверяются одинаковым набором векторов `spec/vectors/client-contracts.json` (`C-PRIV-01`).

## PRIV-2. Удалить хардкод Linux VPS-путей и `ProtectHome=true` из публичного кода `vessel-core`
**Статус:** done  
**Объём:** в `src/lyrics.rs:40-65` и `src/provider/deezer/cache.rs:35-65` присутствуют захардкоженные серверные каталоги окружения и комментарий про `ProtectHome=true`, которые не должны оставаться в публичном клиентском ядре `G:\vessel`.  
**Критерии приёмки:**
- упоминания серверных Linux-каталогов и unit-конфигурации удалены из `src/lyrics.rs` и `src/provider/deezer/cache.rs` (передача каталога кэша идёт через конфиг/API);
- сканеры публичной гигиены и единый прогон `tools/check.ps1` проходят без ошибок.

## BUILD-1. Починить релизные и CI workflow (`.github/workflows/package.yml` и `ci.yml`)
**Статус:** done  
**Приоритет:** высокий  
**Объём:**
1. В `.github/workflows/package.yml` отсутствует проброс переменной `VESSEL_OFFICIAL_SERVER_URL_EU` (`src/config.rs:68-84` поддерживает 3 узла RU/PL/EU), а комментарий всё ещё ссылается на ветку `main` вместо `release`.
2. `.github/workflows/ci.yml:1-77` прогоняет только базовый тест и `--no-bundle`, но не запускает `tools/check.ps1` (`spec/`, секреты, `cargo tree --locked -p vessel`, `cargo check -p vessel`, `--no-default-features`).  
**Критерии приёмки:**
- `.github/workflows/package.yml` пробрасывает `VESSEL_OFFICIAL_SERVER_URL_EU` (при наличии секрета) и имеет актуальные комментарии ветки `release`;
- `.github/workflows/ci.yml` проверяет `spec/` контракты, запрет `deno_core`/`v8` в `vessel` (`cargo tree`) и тесты `--no-default-features`.

## SEC-3. Усилить изоляцию OAuth WebView, кэш `IMAGE_CACHE`, локальный шрифт Inter и политику `http://`
**Статус:** done  
**Приоритет:** высокий  
**Объём:** закрыть поверхность атаки, выявленную при аудите `apps/vessel-gui/src-tauri` и UI:
1. В `build_isolated_login_window` (`apps/vessel-gui/src-tauri/src/commands/providers.rs:165-174`) добавить `.on_new_window` (блокировка всплывающих окон / редиректа в дефолтный браузер с IPC-контекстом) и разделить общий `COMMON_SSO_DOMAINS` (`apps/vessel-gui/src-tauri/src/commands/providers.rs:67-92`) по конкретному провайдеру.
2. В `IMAGE_CACHE` (`apps/vessel-gui/src-tauri/src/lib.rs:643-648,869-870`) кроме лимита на одну картинку (`5 MiB`) ввести глобальный лимит записей/памяти LRU (исключение OOM при долгой сессии).
3. Перенести шрифт Inter локально в бандл, убрав внешние запросы на `https://fonts.googleapis.com` и `https://fonts.gstatic.com` из `apps/vessel-gui/index.html:7-8` и `apps/vessel-gui/src-tauri/tauri.conf.json:30`.
4. Отказаться от незашифрованного `http://` в `fetch_image_direct` и `vessel-img://` (`apps/vessel-gui/src-tauri/src/lib.rs:1210,1218`) (за исключением уже строго валидированных доменов или перевод строго на HTTPS).  
**Критерии приёмки:** пункты 1–4 реализованы, `apps/vessel-gui/src-tauri` и `tools/check.ps1` проходят с кодом `0`.

## SEC-4. Устранить legacy `get_database_path` и мёртвый `%TEMP%` апдейтер (`src/updater.rs`)
**Статус:** done  
**Объём:**
1. IPC-команда `get_database_path` (`apps/vessel-gui/src-tauri/src/commands/system.rs:268-271`) возвращает устаревший `core.paths.database_file` вместо реального пути активного профиля `UserManager` (`{data_dir}/Users/{profile}/library.sqlite3`).
2. Рабочий `install_verified_update` (`apps/vessel-gui/src-tauri/src/commands/system.rs:580`) уже качает релиз в приватный `update_staging_root(&core.paths.cache_dir)` через `download_verified_installer_to_private_dir`, однако в ядре осталась неиспользуемая функция `src/updater.rs:525-580` (`download_verified_installer`), создающая каталог в открытом `std::env::temp_dir()`.  
**Критерии приёмки:**
- `get_database_path` возвращает путь активного профиля `UserManager`;
- неиспользуемая небезопасная ветка в `src/updater.rs:525-580` удалена или переведена на приватный каталог.

## TEST-1. Покрыть unit-тестами `configSanitizer.ts`, `utils.ts` и гонки волны (`INV-UI-2`)
**Статус:** todo  
**Объём:** подключить JS test runner (`node --test` / `vitest`) для проверки защиты от `__proto__`/`constructor`/`prototype`, миграции legacy-полей кастомизации, паритета `isPrivateExternalPlaylistUrl` (`PRIV-1`) и сценария `BUG-1`.  
**Критерии приёмки:** тесты запускаются из `tools/check.ps1` и проверяют как позитивные конфиги, так и попытку prototype pollution.

## TEST-2. Добавить интеграционный тест изоляции IPC для вторичных WebView-окон (`INV-C4`)
**Статус:** todo  
**Объём:** проверка в `apps/vessel-gui/src-tauri` того, что любое окно с `label != "main"` отклоняется `guard_ipc` (`apps/vessel-gui/src-tauri/src/lib.rs:946-961`) и `vessel-img://` (`1022-1031`).  
**Критерии приёмки:** автотест в `apps/vessel-gui/src-tauri` стабильно проходит в `cargo test`.

## TEST-3. Двусторонний Rust-тест в `vessel-core` по golden-векторам `spec/vectors/client-contracts.json`
**Статус:** done  
**Объём:** интеграционный тест, читающий `spec/vectors/client-contracts.json` (`schemaVersion: 2`) и сверяющий `TrackRef::canonical_key`, `provider_key`, `is_private_external_playlist_url_str`, `is_private_playlist_title`, `parse_semver`, `track_file_name`, `is_windows_reserved_device_name` и декодирование `UserCredentials::decode`.  
**Критерии приёмки:** при расхождении эталонов `spec/` и Rust-кода падает `cargo test --locked -p vessel-core`.

## TECH-1. Аудит edge-кейсов извлечения cookies (`webview_cookies.rs`) на разных версиях WebView2
**Статус:** todo  
**Объём:** проверить устойчивость `apps/vessel-gui/src-tauri/src/webview_cookies.rs` на разных редакциях/версиях Windows WebView2 при эфемерном входе для переноса лайков.  
**Критерии приёмки:** подтверждены границы таймингов/таймаутов и поведение при очистке `login-profiles/`.

## DOC-9. Актуализировать устаревший doc-комментарий над `Playlist::is_public` (`src/model.rs`)
**Статус:** todo  
**Объём:** doc-комментарий на `src/model.rs:251-254` всё ещё описывает дефолт `false` для вручную созданных плейлистов, хотя `Playlist::new` (`src/model.rs:270`) задаёт `true` (`false` используется лишь при десериализации старого JSON).  
**Критерии приёмки:** комментарий в `src/model.rs:251-254` точно отражает фактическую семантику `Playlist::new` и `#[serde(default)]`.

## SEC-1. Решение по ранним коммитам с упоминанием устаревшего доменного суффикса в истории Git
**Статус:** owner  
**Контекст:** при аудите истории репозитория найдены два ранних коммита периода миграции на Server-Only контур, в `src/config.rs` которых фигурировал ныне удалённый суффикс домена (пароли, приватные ключи, токены и реальные IP в истории публичного репо отсутствуют).  
**Критерии приёмки:** решение владельца — оставить историю как есть (если суффикс более не используется/не критичен) или выполнить очистку истории (`git-filter-repo`) перед публичным релизом.

## DOC-8. Подтвердить ADR (`0002`–`0011`), шкалу CSS `z-index` и тёмный `AuthPage` в Light-теме
**Статус:** owner  
**Контекст:**
1. Решения `ADR-0002`..`ADR-0011` выведены из кода со статусом `восстановлено`.
2. В `apps/vessel-gui/src/styles.css` разрозненные слои `z-index` (`0`, `1–3`, `10–60`, `100–200`, `995–1000`, `9998–10000`, `50000` `.settings-modal-backdrop` на `:13724`, `60000` `.ov` на `:1707`, `65000` `.ctx`/`.mini-ctx-menu` на `:1686,1696`, `70000` `.toast-wrap` на `:1669`, `99998`/`99999` `.screen-drop-zone*` на `:5320,5333`) требуют вынесения в единую шкалу CSS-переменных `:root`.
3. `apps/vessel-gui/src/pages/AuthPage.tsx:21` и `apps/vessel-gui/src/components/auth/auth.css:104-118` жёстко задают `#000000` (исключение из `INV-UI-1` для Light-темы).  
**Критерии приёмки:** владелец подтверждает статус ADR (`принято`), целевую таблицу `z-index` (включая вопрос, должны ли drop-зоны перекрывать тосты) и решение, оставлять ли `AuthPage` всегда AMOLED `#000000` или адаптировать под Light-тему.
