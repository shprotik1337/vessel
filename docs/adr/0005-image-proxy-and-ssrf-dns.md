# ADR-0005: Прокси `vessel-img://` с растровым фильтром + `PublicOnlyDnsResolver` и FakeIP

**Статус:** восстановлено  
**Дата:** 2026-12-12

## Контекст и проблема
Обложки треков приходят с разных внешних CDN и должны загружаться через строгий CSP без риска SVG-XSS в WebView. Одновременно на ПК многих пользователей работают VPN-клиенты с режимом FakeIP (`198.18.0.0/15`), которые блокировались бы строгой анти-SSRF проверкой частных/зарезервированных IP (`src/config.rs:187-245`, `apps/vessel-gui/src-tauri/src/commands/common.rs:22-51`).

## Рассмотренные варианты
| Вариант | Плюсы | Минусы |
|---|---|---|
| Разрешить любые `https://` `img-src` в WebView | Нет проксирования в Rust | Риск SVG/XSS и утечка IP пользователя внешним доменам напрямую из WebView |
| Отключить проверку IP в `PublicOnlyDnsResolver` полностью | Работает любой VPN | Открывает SSRF во внутреннюю сеть |
| Схема `vessel-img://` (только для `"main"`) с растровым magic-check + узкое исключение FakeIP `198.18.0.0/15` только на клиенте | Блокирует SVG/XSS, работает за FakeIP VPN, `server_strict` остаётся закрытым | Требует ограничений `IMAGE_CACHE` и вычистки legacy `http://`/внешних шрифтов (`SEC-3`) |

## Решение
1. Введена схема `vessel-img://` (`apps/vessel-gui/src-tauri/tauri.conf.json:30`, `apps/vessel-gui/src-tauri/src/lib.rs:643-889,1020-1304`), доступная строго главному окну `"main"` (`ctx.webview_label() != "main"` -> `403`) и проверяющая magic-байты растровых изображений (`detect_safe_raster_mime`: PNG, JPEG, GIF, WebP, BMP, ICO, AVIF в `apps/vessel-gui/src-tauri/src/commands/common.rs:22-51`).
2. `PublicOnlyDnsResolver` разрешает `198.18.0.0/15` только на клиенте для VPN FakeIP, но запрещает его при `STRICT_SERVER_SSRF_MODE` (`src/config.rs:187-245`).
3. При отсутствии серверной маршрутизации (`!is_image_server_routed`) или fallback `vessel-img://` выполняет прямой запрос через `fetch_image_direct` (`apps/vessel-gui/src-tauri/src/lib.rs:726-848`) с защитой `PublicOnlyDnsResolver::strict()`.

## Критерии проверки
1. `apps/vessel-gui/src-tauri/tauri.conf.json:30` не содержит wildcard `https:` в `img-src`.
2. Запросы `vessel-img://` из вторичных окон получают `403`, а SVG/HTML отклоняются `detect_safe_raster_mime`.

## Последствия и известные компромиссы (`SEC-3`)
- (+) Защита от SVG/XSS и SSRF в RFC1918/loopback сохранена даже при FakeIP VPN.
- (-) `fetch_image_direct` раскрывает IP клиента сторонним CDN при прямом фолбэке и допускает `http://`; кэш `IMAGE_CACHE` (`apps/vessel-gui/src-tauri/src/lib.rs:643-648,869-870`) ограничен только на размер одного элемента (`5 MiB`), без общего лимита RAM; `apps/vessel-gui/index.html:7-8` и `apps/vessel-gui/src-tauri/tauri.conf.json:30` обращаются к `fonts.googleapis.com`/`fonts.gstatic.com` — всё это заведено в **`SEC-3`** (`TASKS.md`).

## Для владельца простыми словами
Картинки перед показом проверяются программой на то, что это реальные фото (PNG/JPEG/WebP/AVIF), а не скрытые HTML/SVG-скрипты, и приложение работает даже с VPN в режиме FakeIP без доступа к локальной сети. При этом отказ от `http://`, общий кап памяти для кэша картинок и локальный шрифт Inter запланированы в `SEC-3`.
