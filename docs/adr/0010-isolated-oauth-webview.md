# ADR-0010: Изолированные эфемерные OAuth WebView для переноса лайков

**Статус:** восстановлено  
**Дата:** 2026-12-12

## Контекст и проблема
Чтобы перенести личные «Любимые треки» (`liked_tracks`) и получить пользовательские cookies/OAuth для 2FA-входа в Spotify, Яндекс Музыку, Deezer или SoundCloud без ввода паролей от чужих сервисов внутрь форм самого Vessel, клиенту требуется интерактивная браузерная авторизация на официальных страницах провайдеров (`apps/vessel-gui/src-tauri/src/commands/providers.rs:101-174`). Смешивать сторонние скрипты/cookies с главным окном `main` недопустимо из-за риска XSS и доступа к Tauri IPC.

## Рассмотренные варианты
| Вариант | Плюсы | Минусы |
|---|---|---|
| Просить пользователя вручную копировать `sp_dc` / `ARL` / cookies из DevTools браузера | Нет WebView-окон в коде | Высокий порог для обычных пользователей и риск ошибок |
| Открывать вход в отдельном окне внутри того же профиля данных, что и `main` | Проще реализация | Общее хранилище WebView2 и риск утечки/доступа к командам приложения |
| Эфемерный `WebviewWindowBuilder` в отдельном профиле `login-profiles/` + `guard_ipc(window == "main")` + блокировка `vessel-img://` + очистка на старте и закрытии | Изолированные cookies от `main`, отсутствие доступа к IPC и обоям, удаление следов после получения токена | Необходимо сопровождать whitelist SSO-доменов и edge-кейсы WebView2 на Windows (`SEC-3`, `TECH-1`) |

## Решение
1. Каждый поток входа (`spotify_login`, `soundcloud_login`, `deezer_login`, `yandex_login`) запускается в отдельном окне `build_isolated_login_window` (`apps/vessel-gui/src-tauri/src/commands/providers.rs:165-174`) со своей временной папкой профиля `login-profiles/` (очищается при старте `sweep_orphaned_login_profiles` и при выходе `cleanup_all_login_webviews` + `clear_all_browsing_data()`, `apps/vessel-gui/src-tauri/src/commands/providers.rs:117-163`).
2. Любой вызов Tauri IPC из окна с `label != "main"` отвергается `apps/vessel-gui/src-tauri/capabilities/default.json:5` и `guard_ipc` (`apps/vessel-gui/src-tauri/src/lib.rs:946-961`); схема `vessel-img://` также отвечает `403` любому окну кроме `"main"` (`apps/vessel-gui/src-tauri/src/lib.rs:1022-1031`).
3. После перехвата целевой cookie (`apps/vessel-gui/src-tauri/src/webview_cookies.rs`, например `sp_dc` на `apps/vessel-gui/src-tauri/src/commands/providers.rs:245-315`) токен шифруется локально (DPAPI) и опционально синхронизируется с Vault (`YouTubeCookie` и `SpotifyOAuthRefreshToken` остаются строго локально — `src/vault_sync.rs:84-88`).

## Критерии проверки
1. Запросы к Tauri commands и `vessel-img://` от окна не `"main"` отклоняются.
2. По завершении/закрытии окна `clear_all_browsing_data()` и удаление `login-profiles/` зачищают временную сессию WebView2.

## Последствия и известные долги
- (+) Пользователь не передаёт пароль от Google/Spotify в Vessel и не хранит долгоживущую веб-сессию внутри браузера приложения.
- (-) **Ограничения изоляции (`SEC-3`, `TECH-1`):** в `build_isolated_login_window` отсутствует перехват `.on_new_window`, все 4 провайдера разделяют общий список `COMMON_SSO_DOMAINS` (`apps/vessel-gui/src-tauri/src/commands/providers.rs:67-92`), а извлечение cookies через `webview_cookies.rs` требует проверки edge-кейсов WebView2 (`TECH-1`, `TEST-2`).

## Для владельца простыми словами
Вход в Spotify, Яндекс, Deezer или SoundCloud для переноса лайков открывается во временном «стерильном» окне браузера без доступа к кнопкам и файлам самого Vessel: как только нужный ключ получен, временный профиль браузера стирается. Дополнительно усилить блокировку всплывающих окон и разделить домены планируется в `SEC-3`.
