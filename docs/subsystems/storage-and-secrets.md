# Подсистема: Локальное хранилище, секреты и Vault Sync

## 1. Зачем нужна
Управляет локальной профильной SQLite БД пользователя (избранное, плейлисты, история, очередь, локальные треки, отложенные удаления артистов, кэш рекомендаций и оффлайн-очередь телеметрии), защитой локальных токенов (Keyring + Windows DPAPI `VSLDPAPI1`), конфигурацией `AppConfig` и синхронизацией учётных данных провайдеров с серверным Vault.

## 2. Границы подсистемы
- **БД и профили:** `src/user.rs` (`UserManager`), `src/storage/mod.rs`, `schema.rs`, `library.rs`, `playlist.rs`, `history.rs`, `queue.rs`, `cache.rs`, `artist.rs`, `local_tracks.rs`, `telemetry.rs`.
- **Секреты:** `src/secrets.rs` (`SecretStore`, `SecretKey`, модуль `dpapi`).
- **Vault-синхронизация:** `src/vault_sync.rs`.
- **Конфиг и SSRF-резолвер:** `src/config.rs`.

## 3. Внутреннее устройство
- **Профильная SQLite БД (`src/user.rs:75-180`, `src/storage/schema.rs:1-130,140-255`, `src/storage/mod.rs:1-60`):**
  - Менеджер профилей `UserManager` открывает `{data_dir}/Users/{profile}/library.sqlite3` (при первом запуске создавая `Users/default/` и мигрируя устаревший корневой `paths.database_file` из `src/config.rs:32`).
  - Схема содержит: `schema_meta`, `playlists` (`is_public`, `is_album`, `artist_name`), `playlist_tracks`, `library_tracks`, `history`, `queue_state`, `queue_tracks`, `recommendation_cache`, `followed_artists`, `pending_artist_deletions`, `local_tracks`, `telemetry_outbox`, `telemetry_meta`.
  - Однократная транзакционная миграция `migrated_playlists_public_v3` (флаг сохраняется в **`telemetry_meta`**, `src/storage/schema.rs:170-176,229`) переводит пользовательские и безопасные публичные импортированные плейлисты в публичный статус (`is_public = 1`), исключая явно приватные ссылки (`SoundCloud /s-`, YouTube `LM`/`WL`/`LL`/`SE`/`SS`/`RD*`/`OLAK5UY_*`, Яндекс `/playlists/3`) и плейлисты «Лайки» / «Любимые» / «Liked» (`src/model.rs:417-471`).
  - При очистке сессии `clear_user_session_data` (`src/storage/mod.rs:305-322`) очищает `playlist_tracks`, `playlists`, `library_tracks`, `history`, `queue_tracks`, `queue_state`, `followed_artists`, `recommendation_cache`, `telemetry_outbox` и `telemetry_meta`, сохраняя `local_tracks` и `pending_artist_deletions`.
- **Оффлайн-очередь телеметрии (`src/storage/telemetry.rs:6-100`):**
  - Вместимость не более `MAX_OUTBOX_ROWS = 5_000` строк (старейшие вытесняются при переполнении); неудачные батчи помечаются `attempts` и удаляются после `MAX_ATTEMPTS = 25`.
- **Хранилище секретов (`src/secrets.rs:101-428`):**
  - Приоритет записи: OS Credential Manager (`SERVICE_NAME = "vessel"`). При сбое или превышении лимита Windows Credential Manager (2 560 байт) старая запись удаляется из keyring, а значение пишется в `secrets.json` под процессным мьютексом `SECRET_FILE_LOCK`.
  - На Windows `secrets.json` шифруется через `CryptProtectData` (`CRYPTPROTECT_UI_FORBIDDEN = 0x1`) с 9-байтным префиксом `VSLDPAPI1`. Открытый файл автоматически мигрирует в DPAPI при первом чтении (`src/secrets.rs:357-374`). Из-за привязки DPAPI к учётной записи ОС локальный кэш не расшифровывается после переустановки Windows (секреты провайдеров восстанавливаются из Vault после входа).
  - Ключи: 12 вариантов `SecretKey` + именованные ключи сессий `vessel-user-session`, `vessel-user-refresh`, `vessel-device-token`.
- **Изоляция аккаунтов (`src/vault_sync.rs:1-100,300-335`):**
  - Секреты аккаунта хранятся в пространстве имён `vessel:account:{user_id}:{key_name}`, версии — `vessel:account:{user_id}:version:{provider_kind}`, отложенные удаления — `pending_delete:{provider_kind}`, а расхождения контента при совпадающей/отсутствующей версии помечаются ключом `conflict:{provider_kind}` (`divergent_content_same_version` / `unversioned_local_conflict`).
  - `SpotifyOAuthRefreshToken`, `YouTubeCookie` и `YouTubeOAuthRefresh` никогда не отправляются в облачный Vault (`provider_for_credential` возвращает `None`, `src/vault_sync.rs:84-88`).

## 4. Инварианты
- **`INV-STR-1` (Приватные ссылки не открываются миграциями):** ссылки и заголовки, попадающие под `is_private_external_playlist_url` или `is_private_playlist_title`, никогда не становятся `is_public = true` (`src/model.rs:417-471`).
- **`INV-STR-2` (Отсутствие plaintext-секретов на диске Windows):** при любом сохранении файла секретов на Windows он начинается с префикса `VSLDPAPI1` и привязан к текущему пользователю ОС (`src/secrets.rs:24,414-422`).
- **`INV-STR-3` (Анти-гонка TOCTOU секретов):** операции read-modify-write файла секретов сериализованы `SECRET_FILE_LOCK` (`src/secrets.rs:16-20`), а смена аккаунта и применение Vault сериализованы `VAULT_SYNC_LOCK` + `ACCOUNT_GENERATION` (`src/vault_sync.rs:27-55`).
- **`INV-STR-4` (Ограниченный размер outbox):** таблица `telemetry_outbox` ограничена 5 000 записями и 25 попытками отправки (`src/storage/telemetry.rs:6-34,98-100`).
- **`INV-STR-5` (Несинхронизируемые локальные токены):** YouTube-токены и `SpotifyOAuthRefreshToken` никогда не покидают устройство в Vault-запросах (`src/vault_sync.rs:84-88`).

## 5. Известные проблемы и долги
- **Legacy `get_database_path` (`SEC-4`):** IPC-команда `get_database_path` (`apps/vessel-gui/src-tauri/src/commands/system.rs:268-271`) возвращает устаревший `core.paths.database_file` вместо реального пути активного профиля `UserManager` (`{data_dir}/Users/{profile}/library.sqlite3`).
- Обнаружен устаревший doc-комментарий над `Playlist::is_public` в `src/model.rs:251-254` (противоречит `Playlist::new` на `src/model.rs:270`) — заведено как **`DOC-9`** в `TASKS.md`.

## 6. Открытые вопросы
- `[?]` Полный справочник полей `AppConfig` (`src/config.rs:1-584`) будет вынесен при необходимости изменения конфигурации.
