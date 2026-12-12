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
- **Структура экрана `Home` (`apps/vessel-gui/src/pages/Home.tsx:52-119`):**
  1. **«Моя волна»** (`WaveSection`, всегда показана);
  2. **«Рекомендации»** (`RecommendationsBlockContent`);
  3. **«Персональные миксы»** (`MixesBlockContent`, рендерится только при `(state?.library?.length ?? 0) > 0 || (state?.playlists?.length ?? 0) > 0`);
  4. **«Чарты»** (`ChartsSection`, 4-колоночная панель сразу после персональных миксов);
  5. **«Возможно, вам понравится»** (`ExploreBlockContent`, при тех же условиях наличия треков/плейлистов).
- **Дизайн-система и вычисление отступов (`apps/vessel-gui/src/styles.css:1-19`, `apps/vessel-gui/src/customization/cssVariables.ts:86-88`, `apps/vessel-gui/src/App.tsx:307-309`):**
  - Базовая тёмная палитра — AMOLED `#000000`, поддержка светлого режима `[data-theme-mode="light"]` и матового стекла (`backdrop-filter: blur(...)`) с динамическим ambient-фоном (`PageAmbientBackdrop`).
  - Нижний отступ контента по умолчанию задаётся в CSS через `--safe-area-bottom: max(180px, calc(var(--player-height, 68px) + var(--player-bottom-offset, 8px) + var(--safe-area-bottom-gap, 104px)))` (`apps/vessel-gui/src/styles.css:17`) и динамически перезаписывается из JS в `apps/vessel-gui/src/customization/cssVariables.ts:86-88` и `apps/vessel-gui/src/App.tsx:307-309` (`24px` при скрытом плеере / `Math.max(180, playerHeight + 112)` при видимом).
- **Полная карта `z-index` в `apps/vessel-gui/src/styles.css`:**
  - `0` — `.app-ambient-backdrop` / фоновые подложки (`:51, 75, 91, 106, 123, 1811, 4019, 8516, 9468, 17859`)
  - `1–3` — `.app`, `.content`, карточки и бейджи (`:30, 822, 844, 991, 1038`)
  - `10–60` — внутренние контролы, `.sidebar` `50 !important` (`:907`), `.player` `50` (`:1599`)
  - `100–200` — внутренние слои карточек и заголовков (`:2054, 4373, 4499, 4654, 5602, 7000, 14299`)
  - `995–1000` — плавающие бары и `.titlebar` `1000` (`:132, 575, 9677, 16101, 16129`)
  - `9998–10000` — выдвижные оверлеи, дроверы и полноэкранные панели (`:1793, 4204, 4905, 4960, 9004, 9260, 9594, 15429, 17024, 18354`)
  - `50000` — модальное окно настроек `.settings-modal-backdrop` (`:13724`)
  - `60000` — общие модальные диалоги `.ov` (`:1707, 6487, 13507`)
  - `65000` — контекстные меню `.ctx` и `.mini-ctx-menu` (`:1686, 1696`)
  - `70000` — уведомления `.toast-wrap` (`:1669`)
  - `99998–99999` — зоны перетаскивания `.screen-drop-zones-overlay` / `.screen-drop-zone` (`:5320, 5333`)
- **Санитайзер кастомизации (`apps/vessel-gui/src/customization/configSanitizer.ts:15-100`):** защищён от prototype pollution (`isForbiddenProtoKey`: `__proto__`, `constructor`, `prototype`), валидирует параметры сайдбара/плеера и мигрирует устаревшие опции (`miniPlayerShape: "capsule"`, `floating` sidebar).
- **События синхронизации (`apps/vessel-gui/src/store/AppProvider.tsx:303-330`):** транслирует `"server-reconnected"` в DOM-событие `"vessel:server-reconnected"` (обрабатывается `RecommendationsSection`, `ExploreSection`, `ChartsSection`, `useAutoplayAndQueue`, `Community`); `resetSessionCaches` сбрасывает 4-часовой кэш и эмитит `"vessel:account-changed"`.

## 4. Инварианты
- **`INV-UI-1` (Ноль захардкоженных цветов темы в основных экранах):** фоны, бордеры и текст используют CSS-переменные из `:root` / `cssVariables.ts` (`apps/vessel-gui/src/styles.css:2-18`). *Исключение (`DOC-8`):* `apps/vessel-gui/src/pages/AuthPage.tsx:21` и `apps/vessel-gui/src/components/auth/auth.css:104-118` фиксируют `#000000` даже в Light-теме.
- **`INV-UI-2` (Безопасность кастомизации):** любые пользовательские конфиги проходят `sanitizeConfig` с отклонением `__proto__`/`constructor`/`prototype` (`apps/vessel-gui/src/customization/configSanitizer.ts:15-36`).
- **`INV-UI-3` (Предсказуемая иерархия слоёв и safe-area):** плавающий плеер (`50`) не перекрывает контент (`--safe-area-bottom`), а диалоги (`60000`), меню (`65000`), тосты (`70000`) и drop-зоны (`99998–99999`) строго разнесены по слоям.
- **`INV-UI-4` (Обработка `server_offline`):** при потере связи UI показывает статус оффлайна, блокирует сетевые действия и обновляется по `"vessel:server-reconnected"` (с учётом известных багов кэша в `BUG-2`).

## 5. Известные проблемы и долги
- **Зависание спиннера «Моей волны» после логина через `AuthPage`:** гонка Tauri-события `"state"` и `resetSessionCaches("login")` (**`BUG-1`** в `TASKS.md`).
- **Отравление и устаревание 4-часового UI-кэша Home при стартовом оффлайне:** затрагивает `ExploreSection`, `RecommendationsSection` и `PersonalMixesSection` (**`BUG-2`** в `TASKS.md`).
- **Отсутствие JS/UI unit-тестов:** `apps/vessel-gui/package.json:8` запускает только `tsc && vite build`, без проверки `configSanitizer.ts`, `utils.ts` и сторов (**`TEST-1`** в `TASKS.md`).

## 6. Открытые вопросы
- Требуется решение владельца по сведению шкалы `z-index` в CSS-токены `:root` и тёмному `#000000` экрану `AuthPage` в Light-теме — см. **`DOC-8`** в `TASKS.md`.
