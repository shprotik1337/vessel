# Подсистема: Фронтенд React 18 и Дизайн-система (`apps/vessel-gui/src`)

## 1. Зачем нужна
Реализует весь пользовательский интерфейс Vessel: навигацию между экранами, управление очередью и «Моей волной», визуализацию проигрывателя (мини-плеер, `PlayerPage`, `FullscreenPlayer`), настройки, раздел «Общество» и движок кастомизации тем/стекла.

## 2. Границы подсистемы
- **Корень приложения и маршрутизация:** `apps/vessel-gui/src/App.tsx` (ErrorBoundary + выбор активного View).
- **Состояние приложения:** `apps/vessel-gui/src/store/AppProvider.tsx`, `useAutoplayAndQueue.ts`.
- **Страницы и ключевые компоненты:** `pages/Home.tsx`, `WaveSection.tsx`, `AuthPage.tsx`, `AuthForm.tsx`, `Community.tsx`, `Room.tsx`, `Settings.tsx` и остальные в `pages/` и `components/`.
- **Типы и кастомизация:** `api/types.ts`, `customization/*` (`configSanitizer.ts`, `builtinThemes.ts`, `cssVariables.ts`, `CustomizationContext.tsx`), `styles.css`.

## 3. Внутреннее устройство
- **Карта экранов (`apps/vessel-gui/src/App.tsx:7-33`):** `home`, `search`, `library` (`playlists`), `playlist`, `artist`, `player`, `queue`, `favorites`, `downloads`, `local`, `recent`, `community`, `room`, `user-profile`, `auth`, модалка `settings`, а также оверлеи `QueueDrawer`, `FullscreenPlayer`, `UpdateModal`, `MigrationModal`, `UserSelector`.
- **Дизайн-система и CSS-переменные (`styles.css:1-19`):**
  - Базовая тёмная палитра — AMOLED `#000000`, поддержка светлого режима `[data-theme-mode="light"]` и матового стекла (`backdrop-filter: blur(...)`) с динамическим ambient-фоном от обложки трека (`.app-ambient-backdrop`).
  - Нижний отступ контента вычисляется через `--safe-area-bottom: max(180px, calc(var(--player-height, 68px) + var(--player-bottom-offset, 8px) + var(--safe-area-bottom-gap, 104px)))` (`styles.css:17`).
  - Шкала `z-index` (по проверенным классам `styles.css`): ambient `0` → контент `2` → сайдбар и нижний плеер `50` → titlebar `1000` → оверлеи/панели `9998–9999` → диалоги `.ov` `60000` → контекстные меню `.mini-ctx-menu`/`.ctx` `65000`.
- **Санитайзер кастомизации (`customization/configSanitizer.ts:15-100`):** защищён от prototype pollution (`isForbiddenProtoKey`: `__proto__`, `constructor`, `prototype`), валидирует позиции/стили сайдбара и плеера, мигрирует устаревшие удалённые опции (`miniPlayerShape: "capsule"`, `floating` sidebar) и санитизирует hex-цвета.
- **Home и «Моя волна» (`store/AppProvider.tsx`, `store/useAutoplayAndQueue.ts`, `components/WaveSection.tsx`):**
  - Обычное стартовое состояние: `Home` отображает «Моя волна», «Рекомендации», «Персональные миксы», «Чарты» и «Возможно, вам понравится».
  - `AppProvider` слушает Tauri-события `"state"` и `"server-reconnected"` (транслируя DOM-событие `"vessel:server-reconnected"`), а `resetSessionCaches` сбрасывает 4-часовой кэш и триггерит `onAccountChanged`.

## 4. Инварианты
- **`INV-UI-1` (Ноль захардкоженных цветов темы в компонентах):** фоны, бордеры и текст должны использовать CSS-переменные из `:root` / `cssVariables.ts`, обеспечивая переключение AMOLED Dark / Light / Glass (`styles.css:2-18`).
- **`INV-UI-2` (Безопасность кастомизации):** любые пользовательские конфиги перед применением обязаны пройти `sanitizeConfig` и отбросить ключи `__proto__`/`constructor`/`prototype` (`customization/configSanitizer.ts:15-36`).
- **`INV-UI-3` (Предсказуемая иерархия слоёв и safe-area):** плавающий плеер (`z-index: 50`) не перекрывает кликабельный контент (компенсация через `--safe-area-bottom`), а портальные диалоги и `.mini-ctx-menu` (`60000`/`65000`) всегда поверх всех панелей (`styles.css:17,1599,1696,1707`).
- **`INV-UI-4` (Обработка `server_offline`):** при потере связи UI показывает статус оффлайна (`server-offline-banner`), блокирует зависимые сетевые действия и автоматически переобновляется по `"vessel:server-reconnected"` (`AppProvider.tsx`, `Home.tsx`).

## 5. Известные проблемы и долги
- **[БАГ, зафиксирован в `TASKS.md`]: Бесконечная загрузка «Моей волны» (`"Настраиваем под вас…"`) после входа через `AuthPage`:**
  - `auth_login`/`auth_register` обновляют `account_state = Authenticated` раньше, чем завершается вход; приходящее событие `"state"` запускает `regenerateWave` (`waveBuildingRef.current = true`, `waveLoading = true`, `reqId = 1`).
  - Следом `AuthPage` `onSuccess` вызывает `resetSessionCaches("login")` -> `onAccountChanged`, который инкрементирует `waveRequestIdRef.current += 1` **без сброса `waveBuildingRef.current` и `waveLoading`**.
  - В итоге ветка `finally` внутри `regenerateWave` видит `reqId !== waveRequestIdRef.current` и пропускает очистку флага загрузки навсегда.
- **Скрипт сборки фронтенда:** сборка в `apps/vessel-gui/package.json:8` запускает `tsc && vite build`, но отдельный e2e/UI test runner пока отсутствует.

## 6. Открытые вопросы
- `[?]` Документировать точные номера строк `finally`-блока `regenerateWave` и `onAccountChanged` в `apps/vessel-gui/src/store/useAutoplayAndQueue.ts` и детали `resetSessionCaches` в `AppProvider.tsx` при следующем проходе.
- `[?]` Нужно ли вынести список актуальных z-index слоёв (`70000`, `9999`, `65000`, `60000`) в централизованный CSS-реестр переменных в `:root`?
