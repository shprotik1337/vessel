# Подсистема: Фронтенд React 18 и Дизайн-система (`apps/vessel-gui/src`)

## 1. Зачем нужна
Реализует весь пользовательский интерфейс Vessel: навигацию между экранами, управление очередью и «Моей волной», визуализацию проигрывателя (мини-плеер, `PlayerPage`, `FullscreenPlayer`), настройки, раздел «Общество» и движок кастомизации тем/стекла.

## 2. Границы подсистемы
- **Корень приложения и маршрутизация:** `apps/vessel-gui/src/App.tsx` (ErrorBoundary + выбор активного View).
- **Состояние приложения:** `apps/vessel-gui/src/store/AppProvider.tsx`, `useAutoplayAndQueue.ts`.
- **Страницы и ключевые компоненты:** `pages/Home.tsx`, `WaveSection.tsx`, `AuthPage.tsx`, `AuthForm.tsx`, `Community.tsx`, `Room.tsx`, `Settings.tsx` и остальные в `pages/` и `components/`.
- **Типы и кастомизация:** `api/types.ts`, `customization/*` (`configSanitizer.ts`, `builtinThemes.ts`, `cssVariables.ts`, `CustomizationContext.tsx`), `styles.css`.

## 3. Внутреннее устройство
- **Карта экранов (`apps/vessel-gui/src/App.tsx:199-284,397-409`):** `home`, `search`, `library` (`playlists`), `playlist`, `artist`, `artist-releases`, `artist-singles`, `artist-tracks`, `wave`, `player`, `queue`, `favorites`, `downloads`, `local`, `recent`, `community`, `room`, `user-profile`, `auth`, модалка `settings`, а также оверлеи `QueueDrawer`, `FullscreenPlayer`, `UpdateModal`, `MigrationModal`, `UserSelector`.
- **Дизайн-система и CSS-переменные (`apps/vessel-gui/src/styles.css:1-19`):**
  - Базовая тёмная палитра — AMOLED `#000000`, поддержка светлого режима `[data-theme-mode="light"]` и матового стекла (`backdrop-filter: blur(...)`) с динамическим ambient-фоном от обложки трека (`.app-ambient-backdrop`).
  - Нижний отступ контента вычисляется через `--safe-area-bottom: max(180px, calc(var(--player-height, 68px) + var(--player-bottom-offset, 8px) + var(--safe-area-bottom-gap, 104px)))` (`apps/vessel-gui/src/styles.css:17`).
  - Шкала `z-index` (по классам `apps/vessel-gui/src/styles.css`): ambient `0` → контент `2` → сайдбар и нижний плеер `50` → titlebar `1000` → оверлеи/панели `9998–10000` → модалка настроек `.settings-modal-backdrop` `50000` (`13724`) → диалоги `.ov` `60000` → контекстные меню `.mini-ctx-menu`/`.ctx` `65000` → `.toast-wrap` `70000` (`1669`) → зоны перетаскивания `.screen-drop-zones-overlay`/`.screen-drop-zone` `99998`/`99999` (`5320,5333`, перекрывают даже тосты и меню).
- **Санитайзер кастомизации (`apps/vessel-gui/src/customization/configSanitizer.ts:15-100`):** защищён от prototype pollution (`isForbiddenProtoKey`: `__proto__`, `constructor`, `prototype`), валидирует позиции/стили сайдбара и плеера, мигрирует устаревшие удалённые опции (`miniPlayerShape: "capsule"`, `floating` sidebar) и санитизирует hex-цвета.
- **Home и «Моя волна» (`store/AppProvider.tsx`, `store/useAutoplayAndQueue.ts`, `components/WaveSection.tsx`):**
  - Обычное стартовое состояние: `Home` отображает «Моя волна», «Рекомендации», «Персональные миксы», «Чарты» и «Возможно, вам понравится».
  - `AppProvider` слушает Tauri-события `"state"` и `"server-reconnected"` (транслируя DOM-событие `"vessel:server-reconnected"`), которое обрабатывается секциями `apps/vessel-gui/src/pages/home_sections/RecommendationsSection.tsx:94`, `apps/vessel-gui/src/pages/home_sections/ExploreSection.tsx:112`, `apps/vessel-gui/src/pages/home_sections/ChartsSection.tsx:233`, а также `apps/vessel-gui/src/store/useAutoplayAndQueue.ts:915` и `apps/vessel-gui/src/pages/Community.tsx:189`; `resetSessionCaches` (`apps/vessel-gui/src/store/AppProvider.tsx:303-330`) сбрасывает 4-часовой кэш и триггерит `"vessel:account-changed"`.

## 4. Инварианты
- **`INV-UI-1` (Ноль захардкоженных цветов темы в основных экранах):** фоны, бордеры и текст должны использовать CSS-переменные из `:root` / `cssVariables.ts` (`apps/vessel-gui/src/styles.css:2-18`). *Исключение (требует решения владельца, `DOC-8`):* экран входа `apps/vessel-gui/src/pages/AuthPage.tsx:21` и `apps/vessel-gui/src/components/auth/auth.css:104-118` фиксируют AMOLED `#000000` даже в Light-теме.
- **`INV-UI-2` (Безопасность кастомизации):** любые пользовательские конфиги перед применением обязаны пройти `sanitizeConfig` и отбросить ключи `__proto__`/`constructor`/`prototype` (`apps/vessel-gui/src/customization/configSanitizer.ts:15-36`).
- **`INV-UI-3` (Предсказуемая иерархия слоёв и safe-area):** плавающий плеер (`z-index: 50`) не перекрывает кликабельный контент (`--safe-area-bottom`), а портальные диалоги/меню (`60000`/`65000`) и тосты (`70000`) всегда поверх рабочих панелей (`apps/vessel-gui/src/styles.css:17,1599,1669,1696,1707`).
- **`INV-UI-4` (Обработка `server_offline`):** при потере связи UI показывает статус оффлайна (`server-offline-banner`), блокирует зависимые сетевые действия и обновляется по `"vessel:server-reconnected"` (см. ограничения кэша Home в `BUG-2`).

## 5. Известные проблемы и долги
- **Зависание спиннера «Моей волны» после логина через `AuthPage`:** гонка Tauri-события `"state"` и `resetSessionCaches("login")` — подробная цепочка и критерии исправления заведены как **`BUG-1`** в `TASKS.md`.
- **Отравление и устаревание 4-часового UI-кэша Home при стартовом оффлайне:** затрагивает `ExploreSection`, `RecommendationsSection` и `PersonalMixesSection` — заведено как **`BUG-2`** в `TASKS.md`.
- **Отсутствие JS/UI unit-тестов:** `apps/vessel-gui/package.json:8` запускает только `tsc && vite build`, без проверки `configSanitizer.ts` и сторов волны — заведено как **`TEST-1`** в `TASKS.md`.

## 6. Открытые вопросы
- Требуется решение владельца по единой шкале `z-index` в `:root` (включая `50000` и `99998`/`99999`) и тёмному `#000000` экрану `AuthPage` в Light-теме — см. **`DOC-8`** в `TASKS.md`.
