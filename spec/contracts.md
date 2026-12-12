# Формальные контракты клиента Vessel (`spec/contracts.md`)

Все контракты привязаны к проверяемым фрагментам исходного кода. Элементы, не покрытые автоматическими тестами на стороне Rust/JS, вынесены в раздел 6 и дублируются задачами в `TASKS.md`.

## 1. `C-CANON-01`: Канонический ключ трека и дедупликация (`src/model.rs:197-209, 299-305`)

- `provider_key = "{provider.label()}:{id.trim()}"`
- `norm(s) = collapse_whitespace(s.trim()).to_lowercase()` (разбиение по Юникод-пробельным символам и склейка одним ASCII пробелом `' '`).
- `canonical_key = "{norm(title)}::{norm(artist_1)|norm(artist_2)|...}"`
  - При пустом `artists` часть после `::` пуста: `"{norm(title)}::"`.
- **Позитивные/негативные свойства:**
  - Лишние ведущие/хвостовые/двойные пробелы и разный регистр («`  Song Name `» + `Artist` vs `song   name` + `artist`) обязаны давать **равный** `canonical_key`.
  - Разный порядок артистов или разные артисты дают **разный** `canonical_key`.

## 2. `C-PRIV-01`: Приватность плейлистов (`src/model.rs:253-271, 417-471`)

- Новый пользовательский плейлист (`Playlist::new`) создаётся с `is_public = true`.
- `is_private_external_playlist_url_str(raw)` возвращает `true`, если:
  1. После `trim()` для `Url::parse(raw)`:
     - host содержит `soundcloud.com` и полный URL в lowercase содержит `/s-`;
     - host содержит `youtube.` или `youtu.be` и query-параметр `list` (без учёта регистра имени ключа) имеет ID в верхнем регистре из множества `{"LM","WL","LL","SE","SS"}`, либо начинается с `"RD"` или `"OLAK5UY_"`;
     - host содержит `music.yandex.` и в сегментах пути встречаются смежные сегменты `playlists` (case-insensitive) и `3`.
  2. Если `raw` не является валидным URL: `raw.trim().to_ascii_lowercase()` содержит `/s-` или `/playlists/3`.
- `is_private_playlist_title(title)` возвращает `true`, если `title.trim().to_lowercase()` содержит `"лайки"`, `"liked"` или `"любимые"`.

## 3. `C-SEMVER-01`: Разбор и сравнение версий апдейтера (`src/updater.rs:67-105`)

- Допускается строго `MAJOR.MINOR.PATCH` с необязательным префиксом `v` или `V` после `trim()`.
- Каждый сегмент непустой и состоит только из ASCII-цифр `0-9`.
- Одиночные сегменты (`v64`), 2/4 сегмента (`1.8`, `1.8.3.1`), префиксы вроде `+1.8.3`, суффиксы вроде `1.8.3-beta` **отклоняются** (`null`).

## 4. `C-TOKEN-01`: Токены, заголовок `x-vessel-credentials` и DPAPI (`src/protocol.rs:20,71,86-100,344-348`, `src/secrets.rs:24`)

- Префиксы токенов: `vsl_acc_` (access), `vsl_ref_` (refresh), `vsl_dev_` (device), `vsl_usr_` (legacy user session).
- Кодирование заголовка `x-vessel-credentials`: `base64url` без `=` padding (`URL_SAFE_NO_PAD`) от JSON объекта `UserCredentials`.
- Максимальная длина сырого заголовка: `16 384` байта (`16 * 1024`).
- Любые управляющие символы (`\r`, `\n`, `\0`, `0x00..0x1F`, `0x7F`) в значениях полей `UserCredentials` при декодировании **запрещены**.
- Файл локальных секретов Windows: начинается строго с 9-байтной сигнатуры `VSLDPAPI1`.

## 5. `C-FS-01`: Имена файлов для оффлайн-загрузок (`src/provider/download.rs:56-100`)

- `is_windows_reserved_device_name(stem)`: берёт часть до первой точки, `trim()`, `to_ascii_uppercase()`, и отклоняет/предотвращает использование `CON`, `PRN`, `AUX`, `NUL`, `COM1..COM9`, `LPT1..LPT9`.
- Имена треков очищают символы `\ / : * ? " < > | \0`.

## 6. Инварианты без автоматического тестового/векторного покрытия (вынесены в `TASKS.md`)

- `INV-C1` / `INV-PRV-2`: автоматическая проверка `cargo tree` на отсутствие `deno_core` / `v8` в `vessel-tauri` (покрывается скриптом `tools/check.ps1` на Этапе 5).
- `INV-C4` (`guard_ipc` только `"main"`): нет интеграционного теста вторичного WebView окна в CI.
- `INV-UI-2` (`configSanitizer.ts` отбрасывает `__proto__`/`constructor`/`prototype`): нет запускаемого JS unit-теста в `apps/vessel-gui/package.json`.
- Гонка `AuthPage -> resetSessionCaches -> regenerateWave`: зафиксирована как баг высокого приоритета в `TASKS.md` (будет закрыта регрессионным тестом в следующей итерации).
