# Карта документации Vessel (Client & Core)

> **Граница публичного репозитория:** здесь описаны архитектура клиентского ядра (`vessel-core`), desktop-оболочки Tauri 2 (`apps/vessel-gui/src-tauri`) и React-интерфейса (`apps/vessel-gui/src`), а также публичный клиентский контракт взаимодействия с официальным сервером. Серверная реализация находится за рамками публичного репозитория.

## С чего начать

1. **[Архитектура (`docs/ARCHITECTURE.md`)](ARCHITECTURE.md)** — общая схема слоёв (`React UI ↔ Tauri IPC ↔ GuiCore/Runtime ↔ vessel-core ↔ HTTP/WS`), границы доверия, `UserManager`, хранение данных и сквозные инварианты `INV-C*`.
2. **[Глоссарий (`docs/GLOSSARY.md`)](GLOSSARY.md)** — точные определения сущностей (`TrackRef`, `canonical_key`, `GuiCore`, `Runtime`, `AppEffect`, `HttpRangeSource`, `UserManager`, `guard_ipc`, токены `vsl_*`, `VSLDPAPI1`, `ApprovedPickerRegistry`).
3. **[Индекс архитектурных решений (`docs/adr/README.md`)](adr/README.md)** — почему выбраны Tauri 2, Server-Only граница, Auth v2, `PublicOnlyDnsResolver`, кастомный `AudioEngine`, изолированный OAuth WebView и гибридная Волна.
4. **[Контракты и эталонные векторы (`../spec/README.md`)](../spec/README.md)** — проверяемые форматы DTO, канонизации, приватности плейлистов и детерминированный генератор test-векторов.

## Спецификации подсистем (`docs/subsystems/`)

| Документ | Область кода | Когда читать |
|---|---|---|
| [runtime-state-and-wave.md](subsystems/runtime-state-and-wave.md) | `src/app.rs`, `src/action.rs`, `src/effect.rs`, `src/runtime/`, `src/wave/`, `src/recommendation/`, `src/user.rs` | Состояние `App`/`GuiCore`, цикл `driver_loop`/`Runtime`, `UserManager` и гибридная Волна/рекомендации |
| [audio-engine.md](subsystems/audio-engine.md) | `src/audio/` | Буферизация `HttpRangeSource`/`SharedTrackBuffer`, HLS, декодирование, эквалайзер, кроссфейд и CPAL |
| [providers-and-resolver.md](subsystems/providers-and-resolver.md) | `src/provider/`, `src/runtime/providers.rs`, `src/runtime/playback_resolver/` | Метаданные 5 платформ + Local, граница `server-providers`, failover `RU/PL/EU`, `isPrivateExternalPlaylistUrl` |
| [storage-and-secrets.md](subsystems/storage-and-secrets.md) | `src/storage/`, `src/secrets.rs`, `src/vault_sync.rs`, `src/config.rs` | Профили SQLite `library.sqlite3`, `telemetry_meta`, `is_public` миграция, `telemetry_outbox`, DPAPI `VSLDPAPI1`, Vault Sync |
| [tauri-ipc-and-security.md](subsystems/tauri-ipc-and-security.md) | `apps/vessel-gui/src-tauri/`, `src/updater.rs`, `.github/workflows/` | Изоляция IPC (`guard_ipc`), прокси `vessel-img://`, OAuth WebView, bundled `ffmpeg.exe`, Ed25519-апдейтер и CI |
| [frontend-ui.md](subsystems/frontend-ui.md) | `apps/vessel-gui/src/` | Экраны React 18, `Home`, `AppProvider`, система кастомизации, `--safe-area-bottom` и карта `z-index` |

## Дополнительно

- [CONTRIBUTING.md](../CONTRIBUTING.md) — правила веток/коммитов, обновления контрактов (`spec/`) и локальной проверки (`tools/check.ps1`).
- [TASKS.md](../TASKS.md) и [ROADMAP.md](../ROADMAP.md) — текущий трекер долгов, багов, открытых вопросов (`owner`) и состояние готовности.
