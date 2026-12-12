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
  - Шкала `z-index` (по проверенным классам `apps/vessel-gui/src/styles.css`): ambient `0` → контент `2` → сайдбар и нижний плеер `50` → titlebar `1000` → оверлеи/панели `9998–9999` → диалоги `.ov` `60000` → контекстные меню `.mini-ctx-menu`/`.ctx` `65000` → `.toast-wrap` `70000` (`apps/vessel-gui/src/styles.css:1669`).
- **Санитайзер кастомизации (`apps/vessel-gui/src/customization/configSanitizer.ts:15-100`):** защищён от prototype pollution (`isForbiddenProtoKey`: `__proto__`, `constructor`, `prototype`), валидирует позиции/стили сайдбара и плеера, мигрирует устаревшие удалённые опции (`miniPlayerShape: "capsule"`, `floating` sidebar) и санитизирует hex-цвета.
- **Home и «Моя волна» (`store/AppProvider.tsx`, `store/useAutoplayAndQueue.ts`, `components/WaveSection.tsx`):**
  - Обычное стартовое состояние: `Home` отображает «Моя волна», «Рекомендации», «Персональные миксы», «Чарты» и «Возможно, вам понравится».
  - `AppProvider` слушает Tauri-события `"state"` и `"server-reconnected"` (транслируя DOM-событие `"vessel:server-reconnected"`), которое обрабатывается секциями `apps/vessel-gui/src/pages/home_sections/RecommendationsSection.tsx:94`, `apps/vessel-gui/src/pages/home_sections/ExploreSection.tsx:112`, `apps/vessel-gui/src/pages/home_sections/ChartsSection.tsx:233`, а также `apps/vessel-gui/src/store/useAutoplayAndQueue.ts:915` и `apps/vessel-gui/src/pages/Community.tsx:189`; `resetSessionCaches` (`apps/vessel-gui/src/store/AppProvider.tsx:303-330`) сбрасывает 4-часовой кэш и триггерит `"vessel:account-changed"`.

## 4. Инварианты
- **`INV-UI-1` (Ноль захардкоженных цветов темы в компонентах):** фоны, бордеры и текст должны использовать CSS-переменные из `:root` / `cssVariables.ts`, обеспечивая переключение AMOLED Dark / Light / Glass (`apps/vessel-gui/src/styles.css:2-18`).
- **`INV-UI-2` (Безопасность кастомизации):** любые пользовательские конфиги перед применением обязаны пройти `sanitizeConfig` и отбросить ключи `__proto__`/`constructor`/`prototype` (`apps/vessel-gui/src/customization/configSanitizer.ts:15-36`).
- **`INV-UI-3` (Предсказуемая иерархия слоёв и safe-area):** плавающий плеер (`z-index: 50`) не перекрывает кликабельный контент (компенсация через `--safe-area-bottom`), а портальные диалоги и `.mini-ctx-menu` (`60000`/`65000`) и тосты (`.toast-wrap`, `70000`) всегда поверх всех панелей (`apps/vessel-gui/src/styles.css:17,1599,1669,1696,1707`).
- **`INV-UI-4` (Обработка `server_offline`):** при потере связи UI показывает статус оффлайна (`server-offline-banner`), блокирует зависимые сетевые действия и автоматически переобновляется по `"vessel:server-reconnected"` (`AppProvider.tsx`, `ExploreSection.tsx`, `RecommendationsSection.tsx`).

## 5. Известные проблемы и долги
- **[БАГ, зафиксирован в `TASKS.md`]: Бесконечная загрузка «Моей волны» (`"Настраиваем под вас…"`) после входа через `AuthPage`:**
  - `auth_login`/`auth_register` (`apps/vessel-gui/src-tauri/src/commands/auth.rs:119-343`) обновляют `account_state = Authenticated` раньше, чем завершается вход; приходящее событие `"state"` запускает `regenerateWave` (`apps/vessel-gui/src/store/useAutoplayAndQueue.ts:748-824`, выставляя `waveBuildingRef.current = true`, `waveLoading = true`, `reqId = ++waveRequestIdRef.current`).
  - Следом `AuthPage` `onSuccess` (`apps/vessel-gui/src/App.tsx:399-408`) вызывает `resetSessionCaches("login")` (`apps/vessel-gui/src/store/AppProvider.tsx:303-330`) -> `onAccountChanged` (`apps/vessel-gui/src/store/useAutoplayAndQueue.ts:1000-1019`), который инкрементирует `waveRequestIdRef.current += 1` **без сброса `waveBuildingRef.current` и `waveLoading`**.
  - В итоге ветка `finally` внутри `regenerateWave` (`apps/vessel-gui/src/store/useAutoplayAndQueue.ts:816-821`) видит `reqId !== waveRequestIdRef.current` и пропускает очистку флага загрузки навсегда.
- **Скрипт сборки фронтенда:** сборка в `apps/vessel-gui/package.json:8` запускает `tsc && vite build`, но отдельный e2e/UI test runner пока отсутствует.

## 6. Открытые вопросы
- `[?]` Нужно ли вынести список актуальных z-index слоёв (`70000`, `65000`, `60000`, `9999`) в централизованный CSS-реестр переменных в `:root`? (Заведено в `TASKS.md` как `DOC-8`).
