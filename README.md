# Vessel

<p align="center">
  <a href="https://github.com/shprotik1337/vessel/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/shprotik1337/vessel/ci.yml?branch=release&amp;style=for-the-badge&amp;logo=githubactions&amp;logoColor=white&amp;label=CI" alt="CI"></a>
  <a href="#системные-требования"><img src="https://img.shields.io/badge/Platform-Windows-0078D4?style=for-the-badge&amp;logo=windows95&amp;logoColor=white" alt="Windows"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-GPL--3.0--only-2EA44F?style=for-the-badge&amp;logo=gnu&amp;logoColor=white" alt="License: GPL-3.0-only"></a>
</p>

<p align="center">
  <a href="apps/vessel-gui/src-tauri"><img src="https://img.shields.io/badge/Desktop-Tauri%202%20%2B%20WebView2-24C8DB?style=for-the-badge&amp;logo=tauri&amp;logoColor=white" alt="Tauri 2"></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/Rust%20Core-2024-000000?style=for-the-badge&amp;logo=rust&amp;logoColor=white" alt="Rust 2024"></a>
  <a href="apps/vessel-gui/src"><img src="https://img.shields.io/badge/Frontend-React%2018%20%2B%20TypeScript-3178C6?style=for-the-badge&amp;logo=react&amp;logoColor=white" alt="React + TypeScript"></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/Audio-CPAL%20%2B%20Symphonia-8A63D2?style=for-the-badge&amp;logo=rust&amp;logoColor=white" alt="CPAL and Symphonia"></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/Storage-SQLite-07405E?style=for-the-badge&amp;logo=sqlite&amp;logoColor=white" alt="SQLite"></a>
</p>

**Vessel** — настольный музыкальный клиент для Windows с нативным аудиодвижком на Rust, объединённой библиотекой нескольких стриминговых платформ, синхронизированными текстами, совместными комнатами и гибкой кастомизацией интерфейса.

[Возможности](#возможности) · [Провайдеры](#провайдеры) · [Установка](#установка) · [Сборка](#сборка-из-исходников) · [Структура проекта](#структура-проекта) · [Архитектура](#архитектура) · [Лицензия](#лицензия)

## Возможности

- **Нативный аудиодвижок (CPAL + Symphonia):** потоковое воспроизведение с HTTP Range-буферизацией в RAM (512 КиБ чанки, фоновая предзагрузка), HLS, пик-лимитер с динамическим запасом по громкости, предусилитель (`0…+12 дБ`), AGC, кроссфейд и изменение скорости (`0.5×–2.0×`).
- **Интерактивный 11-полосный эквалайзер:** параметрический эквалайзер (`20 Гц – 20.48 кГц`, `±12 дБ`) с графиком суммарной и поканальной АЧХ под частоту дискретизации DSP — перетаскивание полос по частоте и усилению прямо на кривой, точная подстройка с `Shift`, колесо мыши, управление с клавиатуры, сброс двойным кликом, встроенные пресеты по категориям и до 12 пользовательских пресетов.
- **Единая библиотека и рекомендации:** избранное, плейлисты, импорт коллекций по ссылкам, локальные треки, кэширование, «Моя волна» и персональные миксы.
- **Тексты и полноэкранный режим:** пословная и построчная синхронизация текстов (Musixmatch, Wordly, LRCLIB), динамический ambient-фон и информация об артистах (Genius, Wikipedia).
- **Сообщество и синхронизация:** аккаунты с синхронизацией медиатеки и настроек, друзья, комнаты совместного прослушивания в реальном времени и Discord Rich Presence.
- **Интерфейс и кастомизация:** тёмная AMOLED / светлая / пользовательские темы, матовое стекло (`backdrop-filter`), пользовательские обои, настраиваемый сайдбар (`dock`, `compact`, `round`, `island`) и мини-плеер.
- **Безопасность и автообновления:** клиентский бинарник изолирован от стриминг-парсеров и V8 (`default-features = false`, `Server-Only`), локальные секреты шифруются через Windows DPAPI (`VSLDPAPI1`), строгий CSP и автообновление из GitHub Releases с проверкой Ed25519-подписи (`SHA256SUMS.txt.sig`) и SHA-256.

## Провайдеры

- **YouTube Music** (поиск, артисты, альбомы, плейлисты, серверное воспроизведение)
- **SoundCloud** (поиск, лайки, плейлисты, progressive/HLS)
- **Deezer** (поиск, каталог, расшифровка и серверный кэш)
- **Яндекс Музыка** (поиск, коллекции, личная волна)
- **VK Музыка** (нативный поиск, треки, карточки артистов, перенос лайков и плейлистов через серверный пул)
- **Spotify** (метаданные, библиотека, плейлисты и карточки артистов с воспроизведением через резолвер доноров)
- **Локальные файлы** (MP3, FLAC, AAC/M4A, OGG/Vorbis, WAV)

## Установка

Скачай установщик `Vessel_<version>_x64-setup.exe` (или портативный `vessel.exe`) из [Releases](https://github.com/shprotik1337/vessel/releases/latest) и запусти — NSIS-инсталлятор настроит приложение автоматически. Каждый релиз сопровождается файлом контрольных сумм `SHA256SUMS.txt` и Ed25519-подписью `SHA256SUMS.txt.sig`.

## Системные требования

- Windows 10/11 x64 с WebView2 Runtime (предустановлен в Windows 11, [скачать для Windows 10](https://developer.microsoft.com/en-us/microsoft-edge/webview2/));
- Rust (stable, edition 2024) и Node.js ≥ 22 — только для сборки из исходников.

## Сборка из исходников

```bash
git clone https://github.com/shprotik1337/vessel.git
cd vessel/apps/vessel-gui
npm ci
npm run tauri build
```

Готовый NSIS-инсталлятор появится в `target/release/bundle/nsis/Vessel_<version>_x64-setup.exe`. Для сборки портативного бинарника без инсталлятора используй `npm run tauri build -- --no-bundle`.

Режим разработки с горячей перезагрузкой:

```bash
npm run tauri dev
```

## Структура проекта

```text
vessel/
├── Cargo.toml                  # workspace + крейт vessel-core (ядро)
├── vendor/v8/                  # vendored крейт v8 для сборки deno_core/botguard на Windows
├── .github/workflows/          # CI (ci.yml) и подписанные релизы (package.yml)
├── src/                        # ядро на Rust (vessel-core)
│   ├── lib.rs                  # логирование и экспорт модулей
│   ├── app.rs                  # синхронное состояние App и обработка Action → AppEffect
│   ├── action.rs / effect.rs   # события и команды между App и Runtime
│   ├── config.rs               # config.toml, пути приложения и PublicOnlyDnsResolver
│   ├── model.rs / protocol.rs  # модели треков/коллекций и DTO клиент↔сервер
│   ├── credentials.rs          # типы ключей провайдеров
│   ├── secrets.rs              # Windows Credential Manager + DPAPI-хранилище секретов
│   ├── vault_sync.rs           # синхронизация учётных данных провайдеров
│   ├── updater.rs              # проверка релизов GitHub + верификация Ed25519 и SHA-256
│   ├── lyrics.rs               # тексты песен (Musixmatch, Wordly, LRCLIB)
│   ├── user.rs / importer.rs   # локальные профили и импорт плейлистов
│   ├── storage/                # SQLite: библиотека, плейлисты, очередь, история, кэш
│   ├── audio/                  # CPAL + Symphonia, HttpRangeSource, HLS, EQ/AGC/Crossfade
│   ├── provider/               # провайдеры (youtube, spotify, deezer, soundcloud, yandex, remote)
│   ├── runtime/                # Tokio-рантайм, PlaybackResolver, поиск, воспроизведение, волна
│   ├── wave/                   # движок «Моей волны»
│   ├── recommendation/         # рекомендации главной, миксы, autoplay, smart shuffle
│   └── onboarding/             # сетевая диагностика и мастер первичной настройки
└── apps/vessel-gui/            # настольное приложение (Tauri 2)
    ├── package.json            # React 18 + TypeScript + Vite
    ├── src/                    # фронтенд
    │   ├── App.tsx             # маршрутизация экранов и глобальные оверлеи
    │   ├── store.tsx / store/  # глобальное состояние, прогресс плеера, навигация, тосты
    │   ├── api/commands/       # типизированные обёртки Tauri invoke()
    │   ├── components/         # BottomPlayer, FullscreenPlayer, EqualizerGraph/Popover, Sidebar, QueueDrawer…
    │   ├── customization/      # CustomizationContext, CSS-токены, темы, стекло, санитайзер конфига
    │   ├── services/           # интеграция апдейтера
    │   └── pages/              # Home, Search, Library, PlayerPage, Artist, Playlist, Community, Room, Settings…
    └── src-tauri/              # бэкенд Tauri 2
        ├── tauri.conf.json     # конфигурация окна, CSP и NSIS-бандла
        ├── capabilities/       # минимальные права IPC строго для окна main
        └── src/
            ├── lib.rs          # GuiCore, цикл драйвера, протокол vessel-img://, трей
            ├── commands/       # модульные команды Tauri (auth, catalog, community, playback, providers…)
            ├── community.rs    # WebSocket-клиент комнат и сообщества
            ├── discord_rpc.rs  # Discord Rich Presence
            └── webview_cookies.rs
```

## Архитектура

**Однонаправленный поток данных.** Фронтенд вызывает команды Tauri (`src-tauri/src/commands/`), защищённые проверкой главного окна (`guard_ipc`). Команды работают с `GuiCore` — обёрткой над ядром:

- **`App` (синхронный)** — владеет очередью, библиотекой, плейлистами и состоянием плеера; принимает `Action`, возвращает `AppEffect`;
- **`Runtime` (асинхронный, Tokio)** — исполняет сетевые запросы к локальным и серверным провайдерам, `PlaybackResolver`, аудиодвижок `AudioEngine` и генерацию волны, возвращая результаты через `Action`.

Фоновый `driver_loop` в `src-tauri/src/lib.rs` (тик 50 мс) прокручивает события, сбрасывает изменения в SQLite/конфиг через отдельный поток `vessel-persist` и рассылает обновления во фронтенд событиями `state` и `progress`. Изображения проксируются и проверяются через кастомный протокол `vessel-img://`.

## Лицензия

Проект распространяется по лицензии [GNU GPL v3.0](LICENSE).
