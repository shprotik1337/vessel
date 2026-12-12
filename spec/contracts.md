# Формальные контракты клиента Vessel (`spec/contracts.md`)

Все контракты сверены с реальным Rust/TS кодом (`file:line`). Элементы, ещё не имеющие двустороннего чтения `spec/vectors/*.json` из Rust/TS, вынесены в раздел 7 и `TASKS.md`.

## 1. `C-CANON-01`: Ключи трека (`src/model.rs:197-209, 299-305`)

- `provider_key = "{provider.label()}:{id.trim()}"` (где `label()` принимает `"SoundCloud"`, `"Yandex Music"`, `"Deezer"`, `"Spotify"`, `"YouTube Music"`, `"На устройстве"` — `src/model.rs:108-128`).
- `normalizovat_text(s)` = `s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()`. Важно: `\uFEFF` (BOM) в Rust **не** считается whitespace (`split_whitespace()` его сохраняет).
- `canonical_key = "{norm(title)}::{norm(artist_1)|norm(artist_2)|...}"` (при пустом списке артистов: `"{norm(title)}::"`). Разный порядок артистов даёт разный ключ.

## 2. `C-PRIV-01`: Приватность плейлистов (`src/model.rs:253-272, 417-471`)

- Новый плейлист `Playlist::new(title, now_ms)` создаётся с `is_public = true` (`src/model.rs:258-272`).
- `is_private_external_playlist_url_str(raw)` возвращает `true`, если:
  1. Для распарсенного `Url::parse(raw.trim())`:
     - host содержит `soundcloud.com` и полный `url.as_str().to_ascii_lowercase()` содержит `/s-`;
     - host содержит `youtube.` или `youtu.be` и query-параметр `list` (ASCII case-insensitive имени ключа) после `.trim().to_ascii_uppercase()` входит в `{"LM","WL","LL","SE","SS"}` или начинается с `"RD"` / `"OLAK5UY_"`. Важно: применяется **ASCII** uppercase (`"ß"` не превращается в `"SS"`);
     - host содержит `music.yandex.` и в сырых `path_segments()` (без выброса пустых сегментов `""`, поэтому `/playlists//3` даёт `false`) встречаются смежные сегменты `[a, "3"]`, где `a.eq_ignore_ascii_case("playlists")`.
  2. При ошибке `Url::parse`: `raw.trim().to_ascii_lowercase()` содержит `/s-` или `/playlists/3`.
- `is_private_playlist_title(title)` возвращает `true`, если `title.trim().to_lowercase()` содержит `"лайки"`, `"liked"` или `"любимые"`.
- _(Примечание: фронтендный хелпер `apps/vessel-gui/src/lib/utils.ts:602-660` местами расходится с Rust — заведено как `PRIV-1` в `TASKS.md`.)_

## 3. `C-SEMVER-01`: Разбор и сравнение версий апдейтера (`src/updater.rs:67-105`)

- `parse_semver(ver)`: `trim()`, опциональный одиночный префикс `'v'`/`'V'`, ровно 3 сегмента через `'.'`, каждый непустой из ASCII-цифр `0-9` (отклоняет `v64`, `1.8`, `+1.8.3`, `1.8.3-rc1`, пустые сегменты).
- `normalize_version(ver)`: `"{major}.{minor}.{patch}"` или `""` при невалидной версии.
- `compare_semver(a, b)`: `-1`, если хотя бы один аргумент невалиден; иначе `-1` (`a < b`), `0` (`a == b`), `1` (`a > b`).

## 4. `C-TOKEN-01`: Токены, `x-vessel-credentials` и DPAPI (`src/protocol.rs:20,31-128,344-348`, `src/secrets.rs:24`)

- Префиксы токенов: `vsl_acc_` (access), `vsl_ref_` (refresh), `vsl_dev_` (device), `vsl_usr_` (legacy session).
- Заголовок `x-vessel-credentials` (`UserCredentials::decode`, `src/protocol.rs:95-128`):
  1. `trimmed = raw.trim()`, **UTF-8 байтовая длина** `<= 16_384`;
  2. строгое декодирование `URL_SAFE_NO_PAD` (только `[A-Za-z0-9_-]`, запрещены `=`, пробелы/переносы внутри, невалидная длина mod 4 == 1), длина декодированных байт `<= 16_384`;
  3. валидный UTF-8 JSON в структуру `UserCredentials` с полями `soundcloud_client_id`, `soundcloud_oauth_token`, `yandex_token`, `deezer_arl`, `spotify_sp_dc`, `spotify_oauth_refresh`, `youtube_cookie`, `youtube_oauth_refresh` (неизвестные ключи сервером не читаются благодаря serde по умолчанию);
  4. среди этих **8 известных полей** ни одно значение не может содержать `\r`, `\n` или `\0` (остальные символы вроде `\t` разрешены проверкой `v.contains(['\r', '\n', '\0'])` на `src/protocol.rs:123`).
- Файл локальных секретов Windows `secrets.json`: начинается с 9-байтной сигнатуры `VSLDPAPI1` (`src/secrets.rs:24`).

## 5. `C-FS-01`: Загрузки на диск (`src/provider/download.rs:56-110`)

- `is_windows_reserved_device_name(stem)`: берёт часть до первой точки, `trim()`, `to_ascii_uppercase()`, и отклоняет `CON`, `PRN`, `AUX`, `NUL`, `COM1..COM9`, `LPT1..LPT9`.
- `track_file_name(track, source)`: берёт `artists[0]` (или `"Unknown"`), формирует `"{artist} - {title}"`, заменяет `\ / : * ? " < > | \0` на `' '`, удаляет `char::is_control()`, триммит пробелы и ведущие/хвостовые `'.'`, при пустом имени или `is_windows_reserved_device_name` добавляет префикс `"track_"`, ограничивает 160 Unicode-символами (`chars().take(160)`) и добавляет расширение из белого списка (`mp3`/`flac`/`m4a`/`aac`/`wav`/`ogg`/`opus`/`webm`).

## 6. `C-UI-01`: Защита `configSanitizer.ts` от prototype pollution (`apps/vessel-gui/src/customization/configSanitizer.ts:15-17,113,147,219`)

- Словари `home.blockWidths`, `home.canvasPositions`, `home.blockAligns` обязаны отбрасывать ключи `__proto__`, `constructor`, `prototype` при парсинге/санитизации JSON-конфига.

## 7. Непокрытые двусторонними тестами контракты (заведены в `TASKS.md`)

- `INV-C4` (`guard_ipc` только `"main"`): нет интеграционного теста вторичного WebView окна (`TEST-2`).
- `INV-UI-2` (`configSanitizer.ts`): нет запускаемого JS unit-теста (`TEST-1`).
- Двусторонняя сверка `spec/vectors/client-contracts.json` из Rust-тестов (`TEST-3`).
_(Примечание: изоляция `INV-C1`/`INV-PRV-2` проверяется `cargo tree --locked -p vessel` в `tools/check.ps1`.)_
