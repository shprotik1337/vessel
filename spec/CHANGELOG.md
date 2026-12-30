# `spec/CHANGELOG.md` — Журнал изменений контрактов клиента Vessel

> Фиксирует каждое изменение межкомпонентных контрактов (`C1–C11`), схем DTO и golden-векторов в `spec/vectors/`.
> Правило: при изменении формата сначала обновляются `spec/contracts.md`, `spec/vectors/*.json` и этот файл, а затем — реализация.

## 2026-12-30 (`v1.9.8` — Реал-тайм синхронизация подписки `EntitlementsUpdated`, `X-Vessel-Entitlements-Hash` и `ETag`)
- **C3 / C10 (`CommunityWsServerMsg`, `/api/v1/community/ws`, `/api/v1/community/presence/heartbeat`, `/api/v1/account/entitlements`):**
  - В `CommunityWsServerMsg` обратно-совместимо добавлен вариант `EntitlementsUpdated { entitlements: AccountEntitlements }` (`{"type":"entitlements_updated","entitlements":{...}}`); старые клиенты безопасно пропускают его через `#[serde(other)] Unknown`.
  - В `POST /api/v1/community/presence/heartbeat` (HTTP-фоллбек без WS) добавлен заголовок ответа `X-Vessel-Entitlements-Hash` (`16-hex` хэш актуального `AccountEntitlements`).
  - В `GET /api/v1/account/entitlements` добавлена поддержка `ETag` / `If-None-Match` → `304 Not Modified`.

## 2026-12-29 (`v1.9.8` — Счётчики прослушиваний/подписчиков артиста, `TrackRef.play_count` и шэринг артиста `/a/{provider}/{id}`)
- **C1 / C3 / C10 (`TrackRef`, `ArtistProfile`, `PublicShareArtistResponse`):**
  - В `TrackRef` обратно-совместимо добавлено `play_count: Option<u64>` (`#[serde(default, skip_serializing_if = "Option::is_none")]`, `play_count?: number | null` в `contracts.ts`).
  - В `ArtistProfile` обратно-совместимо добавлено `followers: Option<u64>` (`#[serde(default, skip_serializing_if = "Option::is_none")]`, `followers?: number | null` в `contracts.ts`) для честного разделения слушателей за месяц (`monthly_listeners`) и подписчиков (`followers`).
  - Добавлен `PublicShareArtistResponse` для `GET /api/v1/public/share/artist/{provider}/{id}` и публичных ссылок `https://vesselmusic.fun/a/{provider}/{id}` (`vessel://artist/{provider}/{id}?name=...`).

## 2026-12-28 (`v1.9.8` — Серверная генерация Персональных миксов `POST /api/v1/recommendations/mixes`)
- **C3 / C10 (`ServerPersonalMixesRequest`, `ServerPersonalMixesResponse`, `MixItem`):**
  - `MixItem` перенесён из `vessel_protocol::ipc` в общий `vessel_protocol::protocol` (с обратным реэкспортом `pub use crate::protocol::MixItem;` в `ipc.rs`, без изменения JSON-схемы `camelCase` и TypeScript-контракта `contracts.ts`).
  - Добавлен серверный контракт `POST /api/v1/recommendations/mixes` (`ServerPersonalMixesRequest { providers, liked_tracks, seed_tracks, limit, force_refresh }` → `ServerPersonalMixesResponse { mixes: Vec<MixItem>, taste_profile_ready: bool }`), устраняющий шторм из 70+ клиентских `/providers/*/search` при запуске ПК-клиента.

## 2026-12-28 (`v1.9.5` — `TrackRef.artist_ids` для точного перехода к артисту по ID)
- **C1 / C10 (`TrackRef`):** обратно-совместимо добавлено поле `artist_ids: Vec<Option<String>>` (`#[serde(default, skip_serializing_if = "Vec::is_empty")]`, `artist_ids?: Array<string | null>` в `contracts.ts`), выровненное по индексам `artists`.
  - Серверные провайдеры заполняют `artist_ids` из ответа трека без дополнительных HTTP-запросов: SoundCloud (`uid:<user_id>` с прямым `GET /users/{id}` и обратной совместимостью с legacy-слагами через `/resolve`), VK Музыка (`main_artists`/`featured_artists[].id`), YouTube Music (`browseEndpoint.browseId`), Яндекс Музыка (`artist.id`), Deezer (`artist.id`/`contributors[].id`/`ART_ID`), Spotify (`artist.uri`).
  - Санитайзер `sanitize_client_track_ref` фильтрует `artists` и `artist_ids` синхронно и отклоняет небезопасные символы (`/ \ ? # % ..`, whitespace, control chars, > 128 символов).

## 2026-12-22 (`v1.9.3` — Чанкованная синхронизация избранного/плейлистов и курсорный `/liked`)
- **C3 / C4 (`user/library/import`, `user/playlists/append`, `providers/{provider}/liked`):**
  - Добавлен идемпотентный чанкованный импорт избранного `POST /api/v1/user/library/import` (`ImportLibraryRequest` / `ImportLibraryResponse`, максимум `USER_LIBRARY_IMPORT_CHUNK_MAX = 300` треков за запрос, лимит тела `512 KiB`, порядок сохраняется через `base_liked_at_ms`).
  - Добавлена чанкованная догрузка треков для больших плейлистов `POST /api/v1/user/playlists/append` (`AppendPlaylistTracksRequest`, максимум `USER_PLAYLIST_APPEND_CHUNK_MAX = 300` треков за запрос, идемпотентно по `start_position`, с финальной подрезкой хвоста `is_final`).
  - Обратно-совместимо расширен `POST /api/v1/providers/{provider}/liked`: опциональные `cursor` и `paged` в `LikedRequest`, ответ `LikedTracksPage { tracks, next_cursor? }` (совместим по JSON с `TracksResponse`).
  - Добавлен IPC payload `LikesImportProgressPayload` (событие `likes-import-progress`) для отображения прогресса постраничного импорта лайков.

## 2026-12-21 (`v1.9.3` — Спринт E1: усиление `C-PRIV-01` и единый контракт приватности URL)
- **C-PRIV-01 (`playlistPrivacyUrls`):** `is_private_external_playlist_url` и `is_shareable_external_playlist_url` в `crates/vessel-protocol/src/model.rs`, `apps/vessel-gui/src/lib/playlistUrl.ts` и `spec/generate-vectors.mjs` приведены к единой строгой нормализации: снятие хвостовой точки хоста, строгое percent-декодирование сегментов и фрагментов (fail-closed `true` на битом `%`-кодировании), закрытие обходов `/browse/VLLM`, `music.yandex.*/users/*/likes`, `#playlist/*/3`, `playlists//3`, `playlists/%33`, VK `?access_key=` / `vk.com.`, SoundCloud `?secret_token=`, Spotify `/collection/` & `?pt=`, Deezer `/loved` & `/profile/`; внешние импорты переведены в default-private по белому списку `is_shareable_external_playlist_url`.

## 2026-12-19 (`v1.9.3` — Спринт A3: `ts-rs` кодогенерация, устойчивость версий API/WS, `ProviderDescriptor`)
- **C10 (`Rust ↔ TS` через `ts-rs`):** канонические модели и DTO из `crates/vessel-protocol` получили опциональный derive `ts_rs::TS` (`feature = "ts-bindings"`); `apps/vessel-gui/src/api/generated/contracts.ts` генерируется детерминированно тестом `generated_ts_contracts_are_up_to_date` (подключён в `tools/check.ps1`), ручные дубли DTO удалены из `apps/vessel-gui/src/api/types.ts` и `commands/workshop.ts`.
- **C3 / C6 / C7 / C8 (эволюция версий протокола):** добавлены `#[serde(other)] Unknown` для `UserRole`, `SubscriptionStatus`, `WorkshopKind` и `RoomWsServerMsg`; добавлен типизированный `CommunityWsServerMsg` для `/api/v1/community/ws`; в `ServerInfo` (`/api/v1/capabilities`) добавлено поле `min_client_version: Option<String>` и helper `check_server_compatibility()`; в `ImportedPlaylist` добавлено явное поле `is_album: bool`.

## 2026-12-18 (`v1.9.3` — аудит безопасности, приватности и надёжности)
- **C-PRIV-01 (`playlistPrivacyUrls` / `vk_music`):** добавлены golden-векторы `vk_music` (`canon-vk-music`, `vk-audios-private`, `vk-access-key-underscore-private`, `vk-access-key-slash-private`, `vk-public-playlist`) в `spec/generate-vectors.mjs`, `spec/vectors/client-contracts.json` и `tests/spec_contracts.rs`. Ссылки VK с секретным `access_key` и `/audios*` строго считаются приватными; `is_public = false` теперь блокирует отправку в Чарты и для внешних плейлистов.
- **Обложки плейлистов:** единый лимит `data:image/*` выровнен до `512 KiB` на клиенте (`commands/library.rs`) и сервере (`storage/mod.rs`).

## 2026-12-17 (`v1.8.10` / VK Музыка)
- **C1 / C3 / C10 (`ProviderKind::VkMusic`):** добавлен нативный серверный провайдер `vk_music` (`ProviderKind::VkMusic`, `SearchProvider::VkMusic`, `UserCredentials::vk_token`, CDN-хосты обложек `userapi.com` и `vkuserphoto.net` в `is_allowed_image_host`). Импорт лайков («Моей музыки») идёт через `POST /api/v1/providers/vk_music/liked` с `profile_url` (юзернейм/ссылка профиля ВК) без входа пользователя в свой аккаунт; импорт плейлистов — через стандартный `POST /api/v1/providers/vk_music/playlists/import`.

## 2026-12-15 (`v1.8.7+`)
- **C6 (`Room` — настройки комнаты):** добавлен DTO `RoomUpdateSettingsRequest { title?, max_members?, is_private? }` и эндпоинт `POST /community/rooms/{room_id}/settings` (только для создателя) с live-рассылкой `RoomSnapshot`.
- **C6 (`Room` — роль «Соведущий» `co_host` и эстафета `controller_user_id`):** обратно-совместимо добавлены `RoomPlaybackState.controller_user_id: Option<String>`, DTO `RoomSetMemberRoleRequest { user_id, role }` (`"co_host" | "guest"`), расширена роль `RoomMemberInfo.role` до `"host" | "co_host" | "guest"`, добавлен клиентский метод `POST /community/rooms/{room_id}/role`.
- **C6 (`Room` suggestions — альбомы/коллекции):** обратно-совместимо расширены `RoomTrackSuggestion`, `RoomSuggestTrackRequest`, `RoomWsClientMsg::SuggestTrack` и `RoomWsServerMsg::PlayApprovedTrack` полями `tracks: Vec<TrackRef>` (до 50 треков) и `collection_title: Option<String>` для предложения и одобрения целых альбомов/плейлистов в очередь комнаты.
- **C7 (`Workshop` v1):** добавлены клиентские DTO `src/protocol/workshop.rs` (`WorkshopItem`, `WorkshopPublishRequest`, `WorkshopListResponse`, `WorkshopInstallResponse`, `WorkshopReportRequest`), поддержка `extra_media_data_urls` (`custom_art`, `cursor`, `thumb`) и параметрических точек `band_points` (`11 × { frequency, gainDb, q }`) в `payload` эквалайзера (см. `ADR-0012`).
- **Реестр `C1–C11`:** введена сквозная нумерация контрактов в `docs/ARCHITECTURE.md` §3.

## 2026-12-14 (`v1.8.6`)
- **C9 (`Parametric DSP Equalizer`):** добавлен golden-вектор `spec/vectors/equalizer-response.json`, закрепляющий математический паритет 11-полосного biquad-каскада между `src/audio/equalizer.rs` и `apps/vessel-gui/src/components/player/equalizerResponse.ts` (см. `ADR-0013`).

## 2026-12-13 (`v1.8.4`)
- **C8 (`Cosmetic Entitlements & Billing`):** добавлен модуль контрактов `src/protocol/billing.rs` (`UserRole`, `SubscriptionStatus`, `CosmeticEntitlements`, `AccountEntitlementsResponse`, см. `ADR-0015`).
- **C10 (`Rust ↔ TS DTO`):** скрипт `apps/vessel-gui/tools/check-contracts.mjs` обновлён для проверки всех файлов в каталоге `src/protocol/*.rs`.

## 2026-12-12 (`v1.8.3`)
- **Базовые векторы (`C1`, `C2`, `C11`):** создан `spec/contracts.md`, детерминированный генератор `spec/generate-vectors.mjs`, валидатор `spec/verify-contracts.mjs` и эталонный файл `spec/vectors/client-contracts.json`.
