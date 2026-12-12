# Реестр архитектурных решений (ADR) — Vessel Client

Статусы ADR: `предложено` · `принято` · `восстановлено` (выведено из существующего кода и подлежит подтверждению) · `отклонено` · `заменено <ADR-NNNN>`.

| Номер | Решение | Статус | Ключевые файлы |
|---|---|---|---|
| [ADR-0001](0001-decision-records.md) | Фиксация архитектурных решений через ADR в `docs/adr/` | принято | `docs/adr/README.md` |
| [ADR-0002](0002-tauri2-and-rust-core.md) | Десктопная оболочка на Tauri 2 + единое ядро `vessel-core` на Rust | восстановлено | `Cargo.toml`, `apps/vessel-gui/src-tauri/` |
| [ADR-0003](0003-server-only-client-split.md) | Server-Only режим стриминга и изоляция `server-providers` (V8/парсеры) от клиента | восстановлено | `Cargo.toml:12-22`, `apps/vessel-gui/src-tauri/Cargo.toml:11`, `src/runtime/providers.rs:135-153,252-289` |
| [ADR-0004](0004-auth-v2-dpapi-vault-sync.md) | Двухступенчатая схема токенов (`vsl_dev_` / Auth v2) + DPAPI `VSLDPAPI1` + `ACCOUNT_GENERATION` | восстановлено | `src/secrets.rs`, `src/protocol.rs:344-348`, `src/vault_sync.rs` |
| [ADR-0005](0005-image-proxy-and-ssrf-dns.md) | Прокси `vessel-img://` с растровым фильтром + `PublicOnlyDnsResolver` и исключением FakeIP | восстановлено | `src/config.rs`, `apps/vessel-gui/src-tauri/src/lib.rs`, `commands/common.rs` |
| [ADR-0006](0006-sqlite-storage-and-public-playlists.md) | Профильный SQLite (`telemetry_meta`) с миграцией `is_public = 1` и приватными фильтрами | восстановлено | `src/storage/schema.rs`, `src/storage/mod.rs`, `src/model.rs:417-471` |
| [ADR-0007](0007-fail-closed-ed25519-updater-and-ci.md) | Герметный релизный CI и fail-closed автообновление по Ed25519-подписи | восстановлено | `src/updater.rs`, `.github/workflows/package.yml` |
| [ADR-0008](0008-dual-server-failover-and-offline-fallback.md) | Официальный пул RU / PL / EU с failover и автоматический оффлайн-режим | восстановлено | `src/config.rs:68-84`, `src/provider/remote.rs`, `apps/vessel-gui/src-tauri/src/lib.rs` |
| [ADR-0009](0009-custom-audio-engine-and-hls.md) | Собственный аудиодвижок (`CPAL` + `Symphonia` + `HttpRangeSource` + HLS) и верифицированный `ffmpeg.exe` | восстановлено | `src/audio/engine.rs`, `src/audio/http_source.rs`, `apps/vessel-gui/src-tauri/src/commands/downloads.rs:351-394` |
| [ADR-0010](0010-isolated-oauth-webview.md) | Изолированные эфемерные OAuth WebView-окна (`login-profiles/` + `guard_ipc`) для переноса лайков | восстановлено | `apps/vessel-gui/src-tauri/src/commands/providers.rs`, `apps/vessel-gui/src-tauri/src/lib.rs:946-961,1020-1031` |
| [ADR-0011](0011-user-manager-and-hybrid-wave.md) | Профили `UserManager`, цикл состояния `App`/`Runtime`/`driver_loop` и гибридная Волна | восстановлено | `src/user.rs`, `src/runtime/mod.rs`, `src/wave/`, `apps/vessel-gui/src-tauri/src/lib.rs:371-520` |
