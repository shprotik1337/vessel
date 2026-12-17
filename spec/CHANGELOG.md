# `spec/CHANGELOG.md` — Журнал изменений контрактов клиента Vessel

> Фиксирует каждое изменение межкомпонентных контрактов (`C1–C11`), схем DTO и golden-векторов в `spec/vectors/`.
> Правило: при изменении формата сначала обновляются `spec/contracts.md`, `spec/vectors/*.json` и этот файл, а затем — реализация.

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
