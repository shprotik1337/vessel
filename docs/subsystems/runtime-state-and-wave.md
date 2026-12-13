# Подсистема: `Runtime`, управление состоянием (`App`/`GuiCore`) и гибридная Волна

## 1. Зачем нужна
Связывает чистую бизнес-модель (`App`, `Action`, `AppEffect`) с асинхронным исполнителем (`Runtime`), фоновым циклом Tauri (`GuiCore`/`driver_loop`/`persist`), мультипрофильным менеджером локальных БД (`UserManager`) и клиентским контуром генерации/кэширования «Моей волны» и рекомендаций (`wave/`, `recommendation/`).

## 2. Границы подсистемы
- **Модель состояния:** `src/app.rs` (`App`), `src/action.rs` (`Action`), `src/effect.rs` (`AppEffect`).
- **Асинхронный рантайм и цикл GUI:** `src/runtime/mod.rs`, `src/runtime/wave.rs`, `apps/vessel-gui/src-tauri/src/lib.rs:25,371-520`.
- **Локальные профили пользователей:** `src/user.rs` (`User`, `UserManager`, `AccountState`, `UserProfile`).
- **Гибридные рекомендации и Волна:** `src/wave/mod.rs` (16 модулей) и `src/recommendation/mod.rs` (`autoplay`, `home`, `mixes`, `scoring`, `smart_shuffle`).

## 3. Внутреннее устройство
- **Модель `App` → `AppEffect` → `Runtime` → `Action` (`src/app.rs:1-90`, `src/action.rs:1-76`, `src/effect.rs:1-46`, `src/runtime/mod.rs:35-175`):**
  - `App` хранит `home_tracks`, `library`, `playlists`, `queue`, `player`, `now_playing`, `now_playing_is_cached` (обновляется через `Action::PlaybackSourceResolved`), `playback_generation`, dirty-флаги (`queue_dirty`, `playlists_dirty`, `config_dirty`) и не выполняет блокирующий I/O или обращений к `std::fs` / `provider::cache` внутри `App::apply` — вместо этого накапливает `AppEffect`.
  - `driver_loop` (`apps/vessel-gui/src-tauri/src/lib.rs:371-469`) каждые `50мс` блокирует `Arc<Mutex<GuiCore>>`, вызывает `drive_runtime` (`apps/vessel-gui/src-tauri/src/lib.rs:437-469`) → `Runtime::dispatch(effects)`, обрабатывает полученные `Action` через `core.app.handle(action)`, выгружает сохранённые очереди/плейлисты/конфиги в отдельный поток `persist` (`apps/vessel-gui/src-tauri/src/lib.rs:471-520`), и при изменении `state_hash` эмитит в окно `"main"` полный снимок `FullState` (плюс прогресс раз в `200мс`).
  - В `Runtime` поддерживается счётчик поколений для каждого класса фоновых задач (`search_generation`, `playback_generation`, `wave_generation`, `control_search_generation`, `control_wave_generation`, `import_generation`, `onboarding_generation`, `src/runtime/mod.rs:51-61`) и `PlaybackTelemetryTracker` (`71-106`), накапливающий точное активное время воспроизведения для телеметрии.
- **Профили `UserManager` (`src/user.rs:75-180`, `apps/vessel-gui/src-tauri/src/lib.rs:569-583`):**
  - Ищет профили в `{data_dir}/Users/*` (или `users_dir_override`). При первом запуске создаёт `Users/default/library.sqlite3` (мигрируя устаревший корневой `paths.database_file`). Для каждого профиля хранятся `profile.json`, `library.sqlite3` и `backups/`.
- **Гибридная Волна и локальные рекомендации (`src/runtime/wave.rs:14-60`, `src/wave/generator.rs:1-65`, `src/wave/mod.rs`, `src/recommendation/`):**
  - Помимо серверных ручек `/api/v1/wave/*` и `/api/v1/recommendations/*` (`apps/vessel-gui/src-tauri/src/commands/catalog.rs`), ядро содержит клиентский модуль волны (`16` подмодулей в `src/wave/`) и модуль рекомендаций (`src/recommendation/`).
  - `spawn_wave` (`src/runtime/wave.rs:14-60`) читает локальную историю (до `10_000` записей), лайки и треки плейлистов из `Storage`, строит `WaveTasteProfile` + `WaveGenreProfile`, формирует сиды и обращается к `ProviderRegistry` (на клиенте — через серверные `ServerProvider` или `LocalProvider`).
  - `src/recommendation/mixes.rs:775-816` умеет синтезировать до `12` запасных карточек миксов (`CollectionItem`, fallback URL `https://www.deezer.com`) и кэшировать их в локальной SQLite-таблице `recommendation_cache`.

## 4. Инварианты подсистемы
- **`INV-RUN-1` (Бесшумный non-blocking persistence):** `driver_loop` отпускает мьютекс `GuiCore` перед сетевыми/RPC операциями (`apps/vessel-gui/src-tauri/src/lib.rs:411-433`), а запись в SQLite вынесена в выделенный поток `vessel-persist` (`apps/vessel-gui/src-tauri/src/lib.rs:471-520`).
- **`INV-RUN-2` (Отмена устаревших задач по поколению):** все асинхронные задачи `Runtime` сверяют свой `generation` (для поиска, воспроизведения и волны), предотвращая применение запоздалых ответов.
- **`INV-RUN-3` (Точный учёт активного времени):** `PlaybackTelemetryTracker` ставит таймер на паузу синхронно с `on_paused()` (`src/runtime/mod.rs:92-105`), не засчитывая время простоя на паузе.

## 5. Известные проблемы и долги
- Ранняя рассылка `FullState` в `commands/auth.rs` при переходе в `Authenticated` провоцирует гонку спиннера «Моей волны» на фронтенде (**`BUG-1`** в `TASKS.md`).
- При стартовом `server_offline` генерация/фолбэк рекомендаций без активного сервера может отравлять 4-часовой кэш Home (**`BUG-2`** в `TASKS.md`).
- **`BUG-3` (закрыто):** прозрачное переполучение истёкшего relay/YouTube-источника при перемотке реализовано через `Runtime::try_recover_expired_stream` (`src/runtime/playback.rs`, `TASKS.md:78-81`).

## 6. Открытые вопросы
- `[?]` Будет ли клиентский локальный генератор `src/wave/generator.rs` полностью выведен из десктопного режима (после полного переезда на `/api/v1/wave/*`) или сохранится для `WaveSourceMode::LibraryOnly` / оффлайн-миксов по локальным трекам?
