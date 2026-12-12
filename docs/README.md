# Карта документации Vessel (Client & Core)

> **Граница публичного репозитория:** здесь описаны архитектура клиентского ядра (`vessel-core`), desktop-оболочки Tauri 2 (`apps/vessel-gui/src-tauri`) и React-интерфейса (`apps/vessel-gui/src`), а также публичный клиентский контракт взаимодействия с официальным сервером. Реализация приватного бэкенда (`apps/vessel-server`) и эксплуатационные инструкции VPS ведутся отдельно и не входят в этот репозиторий.

## С чего начать

1. **[Архитектура (`docs/ARCHITECTURE.md`)](ARCHITECTURE.md)** — общая схема слоёв (`React UI ↔ Tauri IPC ↔ vessel-core ↔ HTTP/SSE/WS`), границы доверия, хранение данных, отказоустойчивость и перечень сквозных инвариантов `INV-C*`.
2. **[Глоссарий (`docs/GLOSSARY.md`)](GLOSSARY.md)** — точные определения доменных сущностей (`TrackRef`, `canonical_key`, токены `vsl_*`, `Server-Only`, `VSLDPAPI1`, `My Wave`, `Smart Shuffle`, `Outbox`).
3. **[Индекс архитектурных решений (`docs/adr/README.md`)](adr/README.md)** — почему выбраны Tauri 2, режим Server-Only, Auth v2, `PublicOnlyDnsResolver` и fail-closed апдейтер.
4. **[Контракты и эталонные векторы (`../spec/README.md`)](../spec/README.md)** — проверяемые форматы DTO, канонизации и приватности плейлистов + детерминированный генератор test-векторов.

## Спецификации подсистем (`docs/subsystems/`)

| Документ | Область кода | Когда читать |
|---|---|---|
| [audio-engine.md](subsystems/audio-engine.md) | `src/audio/` | Работа с буферизацией `HttpRangeSource`, HLS, декодированием, эквалайзером, кроссфейдом и выводом CPAL |
| [providers-and-resolver.md](subsystems/providers-and-resolver.md) | `src/provider/`, `src/runtime/providers.rs`, `src/runtime/playback_resolver/` | Метаданные 5 платформ + Local, разделение client (`server-providers` off) / core (`server-providers` on), remote transport |
| [storage-and-secrets.md](subsystems/storage-and-secrets.md) | `src/storage/`, `src/secrets.rs`, `src/vault_sync.rs`, `src/config.rs` | Локальная SQLite БД, `is_public` миграции, `telemetry_outbox`, DPAPI `VSLDPAPI1`, Vault-синхронизация |
| [tauri-ipc-and-security.md](subsystems/tauri-ipc-and-security.md) | `apps/vessel-gui/src-tauri/`, `src/updater.rs`, `.github/workflows/package.yml` | Изоляция IPC (`guard_ipc`), прокси `vessel-img://`, CSP, анти-SSRF DNS resolver, Ed25519-апдейтер |
| [frontend-ui.md](subsystems/frontend-ui.md) | `apps/vessel-gui/src/` | Экраны React 18, `AppProvider`, очередь и «Моя волна», система кастомизации и `styles.css` |

## Дополнительно

- [CONTRIBUTING.md](../CONTRIBUTING.md) — правила веток/коммитов, обновления контрактов (`spec/`) и локальной проверки (`tools/check.ps1`).
- [TASKS.md](../TASKS.md) и [ROADMAP.md](../ROADMAP.md) — текущий трекер долгов, багов, открытых вопросов (`owner`) и состояние готовности.
