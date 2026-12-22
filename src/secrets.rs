use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock, RwLock},
};

use anyhow::{Context, Result};
use ed25519_dalek::{Signer, SigningKey};
#[cfg(feature = "desktop-client")]
use keyring::Entry;
use rand_core::RngCore;
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

/// Единый процессный мьютекс для сериализации read-modify-write операций над `secrets.json`.
static SECRET_FILE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn secret_file_lock() -> &'static Mutex<()> {
    SECRET_FILE_LOCK.get_or_init(|| Mutex::new(()))
}

const SERVICE_NAME: &str = "vessel";
#[cfg(windows)]
const DPAPI_MAGIC: &[u8] = b"VSLDPAPI1";

pub const SECRET_USER_SESSION: &str = "vessel-user-session";
pub const SECRET_USER_REFRESH: &str = "vessel-user-refresh";
pub const SECRET_USER_ACCESS_EXP: &str = "vessel-user-access-exp";
pub const SECRET_USER_USERNAME: &str = "vessel-user-username";
pub const SECRET_USER_ID: &str = "vessel-user-id";
pub const SECRET_DEVICE_TOKEN: &str = "vessel-device-token";
pub const SECRET_DEVICE_TOKEN_EXP: &str = "vessel-device-token-exp";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SecretKey {
    SessionToken,
    InstallationId,
    InstallationPrivateKey,
    SoundCloudClientId,
    SoundCloudClientIdOverride,
    SoundCloudOAuthToken,
    YandexToken,
    DeezerArl,
    SpotifySpDc,
    SpotifyOAuthRefreshToken,
    YouTubeCookie,
    YouTubeOAuthRefresh,
}

impl SecretKey {
    pub const ALL: &'static [SecretKey] = &[
        Self::SessionToken,
        Self::InstallationId,
        Self::InstallationPrivateKey,
        Self::SoundCloudClientId,
        Self::SoundCloudClientIdOverride,
        Self::SoundCloudOAuthToken,
        Self::YandexToken,
        Self::DeezerArl,
        Self::SpotifySpDc,
        Self::SpotifyOAuthRefreshToken,
        Self::YouTubeCookie,
        Self::YouTubeOAuthRefresh,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::SessionToken => "session-token",
            Self::InstallationId => "installation-id",
            Self::InstallationPrivateKey => "installation-private-key",
            Self::SoundCloudClientId => "soundcloud-client-id",
            Self::SoundCloudClientIdOverride => "soundcloud-client-id-override",
            Self::SoundCloudOAuthToken => "soundcloud-oauth-token",
            Self::YandexToken => "yandex-token",
            Self::DeezerArl => "deezer-arl",
            Self::SpotifySpDc => "spotify-sp-dc",
            Self::SpotifyOAuthRefreshToken => "spotify-oauth-refresh",
            Self::YouTubeCookie => "youtube-cookie",
            Self::YouTubeOAuthRefresh => "youtube-oauth-refresh",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SecretBackend {
    System,
    File,
}

#[derive(Default)]
struct SecretsSnapshot {
    /// Read-through кэш расшифрованного `secrets.json` (все значения в `Zeroizing<String>`).
    file_values: Option<BTreeMap<String, Zeroizing<String>>>,
    /// Read-through кэш системного keyring по имени ключа (`None` = ключ отсутствует в keyring).
    keyring_values: BTreeMap<String, Option<Zeroizing<String>>>,
}

static SNAPSHOT_REGISTRY: OnceLock<Mutex<HashMap<PathBuf, Arc<RwLock<SecretsSnapshot>>>>> =
    OnceLock::new();

fn canonical_registry_key(path: &std::path::Path) -> PathBuf {
    let resolved = if let Ok(canon) = fs::canonicalize(path) {
        canon
    } else if let (Some(parent), Some(name)) = (path.parent(), path.file_name()) {
        fs::canonicalize(parent)
            .map(|p| p.join(name))
            .unwrap_or_else(|_| path.to_path_buf())
    } else {
        path.to_path_buf()
    };
    #[cfg(windows)]
    {
        PathBuf::from(resolved.to_string_lossy().to_ascii_lowercase())
    }
    #[cfg(not(windows))]
    {
        resolved
    }
}

fn snapshot_for(path: &PathBuf) -> Arc<RwLock<SecretsSnapshot>> {
    let key = canonical_registry_key(path);
    let reg = SNAPSHOT_REGISTRY.get_or_init(|| Mutex::new(HashMap::new()));
    let mut map = reg.lock().unwrap_or_else(|p| p.into_inner());
    Arc::clone(
        map.entry(key)
            .or_insert_with(|| Arc::new(RwLock::new(SecretsSnapshot::default()))),
    )
}

#[derive(Clone, Debug)]
pub struct SecretStore {
    fallback_file: PathBuf,
    system_enabled: bool,
}

#[derive(Default, Deserialize, Serialize)]
struct SecretFile {
    values: BTreeMap<String, String>,
}

impl Drop for SecretFile {
    fn drop(&mut self) {
        for value in self.values.values_mut() {
            value.zeroize();
        }
    }
}

impl SecretStore {
    pub fn new(fallback_file: PathBuf) -> Self {
        Self {
            fallback_file,
            system_enabled: true,
        }
    }

    /// Файловое хранилище без системного keyring (для изолированных интеграционных тестов).
    pub fn file_only_isolated(fallback_file: PathBuf) -> Self {
        Self {
            fallback_file,
            system_enabled: false,
        }
    }

    #[cfg(test)]
    pub(crate) fn file_only(fallback_file: PathBuf) -> Self {
        Self {
            fallback_file,
            system_enabled: false,
        }
    }

    fn cache(&self) -> Arc<RwLock<SecretsSnapshot>> {
        snapshot_for(&self.fallback_file)
    }

    /// Сбрасывает in-memory read-through кэш секретов для этого хранилища.
    pub fn invalidate_cache(&self) {
        let cache = self.cache();
        let mut snap = cache.write().unwrap_or_else(|p| p.into_inner());
        snap.file_values = None;
        snap.keyring_values.clear();
    }

    fn update_cached_file(&self, file: &SecretFile) {
        let cache = self.cache();
        let mut snap = cache.write().unwrap_or_else(|p| p.into_inner());
        let map = file
            .values
            .iter()
            .map(|(k, v)| (k.clone(), Zeroizing::new(v.clone())))
            .collect();
        snap.file_values = Some(map);
    }

    fn update_cached_keyring_key(&self, name: &str, value: Option<&str>) {
        if !self.system_enabled {
            return;
        }
        let cache = self.cache();
        let mut snap = cache.write().unwrap_or_else(|p| p.into_inner());
        snap.keyring_values.insert(
            name.to_string(),
            value
                .filter(|v| !v.is_empty())
                .map(|v| Zeroizing::new(v.to_string())),
        );
    }

    pub fn set(&self, key: SecretKey, value: &str) -> Result<SecretBackend> {
        self.set_named(key.name(), value)
    }

    pub fn get(&self, key: SecretKey) -> Result<Option<String>> {
        self.get_named(key.name())
    }

    pub fn remove(&self, key: SecretKey) -> Result<()> {
        self.remove_named(key.name())
    }

    /// Возвращает стабильный идентификатор установки (device ID) или генерирует и сохраняет новый UUID v4.
    /// Возвращает ошибку, если сгенерированный ID не удалось сохранить в хранилище.
    pub fn try_ensure_installation_id(&self) -> Result<String> {
        static DEVICE_ID_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        let _guard = DEVICE_ID_LOCK
            .get_or_init(|| Mutex::new(()))
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if let Some(existing) = self
            .get(SecretKey::InstallationId)
            .context("Не удалось прочитать идентификатор установки (installation_id)")?
        {
            let trimmed = existing.trim().to_string();
            if !trimmed.is_empty() {
                return Ok(trimmed);
            }
        }
        let generated = uuid::Uuid::new_v4().to_string();
        self.set_named(SecretKey::InstallationId.name(), &generated)
            .context("Не удалось сохранить идентификатор установки (installation_id)")?;
        Ok(generated)
    }

    /// Возвращает стабильный идентификатор установки (device ID) или генерирует новый UUID v4.
    pub fn ensure_installation_id(&self) -> String {
        match self.try_ensure_installation_id() {
            Ok(id) => id,
            Err(err) => {
                crate::dlog!("[secrets] ensure_installation_id persist failed: {err:#}");
                uuid::Uuid::new_v4().to_string()
            }
        }
    }

    /// Возвращает `(device_id, seed_bytes, public_key_hex)` для Ed25519-подписи запросов устройства.
    /// При первом обращении генерирует и сохраняет приватный 32-байтный seed в keyring/DPAPI.
    pub fn ensure_device_keypair(&self) -> Result<(String, Zeroizing<[u8; 32]>, String)> {
        static DEVICE_KEYPAIR_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        let _guard = DEVICE_KEYPAIR_LOCK
            .get_or_init(|| Mutex::new(()))
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let device_id = self.try_ensure_installation_id()?;
        if let Some(existing_hex) = self
            .get(SecretKey::InstallationPrivateKey)
            .context("Не удалось прочитать приватный ключ устройства")?
        {
            let existing_hex = Zeroizing::new(existing_hex);
            if let Ok(bytes) = hex::decode(existing_hex.trim()) {
                let bytes = Zeroizing::new(bytes);
                if bytes.len() == 32 {
                    let mut seed = Zeroizing::new([0u8; 32]);
                    seed.copy_from_slice(&bytes);
                    let sk = SigningKey::from_bytes(&seed);
                    let pk_hex = hex::encode(sk.verifying_key().to_bytes());
                    return Ok((device_id, seed, pk_hex));
                }
            }
        }
        let mut seed = Zeroizing::new([0u8; 32]);
        rand_core::OsRng.fill_bytes(&mut *seed);
        let seed_hex = Zeroizing::new(hex::encode(&*seed));
        self.set(SecretKey::InstallationPrivateKey, &seed_hex)
            .context("Не удалось сохранить приватный ключ устройства")?;
        let sk = SigningKey::from_bytes(&seed);
        let pk_hex = hex::encode(sk.verifying_key().to_bytes());
        Ok((device_id, seed, pk_hex))
    }

    /// Неблокирующее чтение из RAM-кэша `SecretsSnapshot` (`None` = промах кэша, нужен I/O).
    pub fn try_get_cached_named(&self, name: &str) -> Option<Option<String>> {
        let cache = self.cache();
        let snap = cache.read().unwrap_or_else(|p| p.into_inner());
        if self.system_enabled {
            if let Some(cached_kr) = snap.keyring_values.get(name) {
                if let Some(val) = cached_kr {
                    if !val.is_empty() {
                        return Some(Some(val.to_string()));
                    }
                }
                if let Some(ref file_vals) = snap.file_values {
                    return Some(
                        file_vals
                            .get(name)
                            .filter(|v| !v.trim().is_empty())
                            .map(|v| v.to_string()),
                    );
                }
            }
            None
        } else {
            snap.file_values.as_ref().map(|file_vals| {
                file_vals
                    .get(name)
                    .filter(|v| !v.trim().is_empty())
                    .map(|v| v.to_string())
            })
        }
    }

    /// Асинхронное чтение секрета: fast-path из RAM-снимка без блокировки Tokio,
    /// при холодном промахе уходит в `spawn_blocking`.
    pub async fn get_named_async(&self, name: &str) -> Result<Option<String>> {
        if let Some(hit) = self.try_get_cached_named(name) {
            return Ok(hit);
        }
        let this = self.clone();
        let owned = name.to_string();
        tokio::task::spawn_blocking(move || this.get_named(&owned))
            .await
            .context("get_named_async blocking task failed")?
    }

    pub async fn get_refresh_token_async(&self) -> Option<String> {
        self.get_named_async(SECRET_USER_REFRESH)
            .await
            .ok()
            .flatten()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }

    pub async fn get_access_expires_at_ms_async(&self) -> Option<i64> {
        self.get_named_async(SECRET_USER_ACCESS_EXP)
            .await
            .ok()
            .flatten()
            .and_then(|s| s.trim().parse::<i64>().ok())
    }

    pub async fn get_device_token_async(&self) -> Option<(String, i64)> {
        let tok = self
            .get_named_async(SECRET_DEVICE_TOKEN)
            .await
            .ok()
            .flatten()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())?;
        let exp = self
            .get_named_async(SECRET_DEVICE_TOKEN_EXP)
            .await
            .ok()
            .flatten()
            .and_then(|s| s.trim().parse::<i64>().ok())
            .unwrap_or(0);
        Some((tok, exp))
    }

    /// Асинхронная обёртка `ensure_installation_id` (не блокирует Tokio при холодном чтении или записи DPAPI/keyring).
    pub async fn ensure_installation_id_async(&self) -> String {
        if let Some(Some(existing)) = self.try_get_cached_named(SecretKey::InstallationId.name()) {
            let trimmed = existing.trim().to_string();
            if !trimmed.is_empty() {
                return trimmed;
            }
        }
        let this = self.clone();
        tokio::task::spawn_blocking(move || this.ensure_installation_id())
            .await
            .unwrap_or_else(|_| uuid::Uuid::new_v4().to_string())
    }

    /// Асинхронная обёртка `ensure_device_keypair` (при первом создании пишет ключ в `spawn_blocking`).
    pub async fn ensure_device_keypair_async(
        &self,
    ) -> Result<(String, Zeroizing<[u8; 32]>, String)> {
        let this = self.clone();
        tokio::task::spawn_blocking(move || this.ensure_device_keypair())
            .await
            .context("ensure_device_keypair_async blocking task failed")?
    }

    /// Асинхронная обёртка `sign_device_message`.
    pub async fn sign_device_message_async(
        &self,
        message: Vec<u8>,
    ) -> Result<(String, String, String)> {
        let this = self.clone();
        tokio::task::spawn_blocking(move || this.sign_device_message(&message))
            .await
            .context("sign_device_message_async blocking task failed")?
    }

    /// Асинхронное сохранение токена устройства без блокировки Tokio event loop.
    pub async fn save_device_token_async(&self, token: String, expires_at_ms: i64) {
        let this = self.clone();
        let _ = tokio::task::spawn_blocking(move || {
            this.save_device_token(&token, expires_at_ms);
        })
        .await;
    }

    /// Подписывает произвольное сообщение ключом устройства и возвращает `(device_id, public_key_hex, signature_hex)`.
    pub fn sign_device_message(&self, message: &[u8]) -> Result<(String, String, String)> {
        let (device_id, seed, pk_hex) = self.ensure_device_keypair()?;
        let sk = SigningKey::from_bytes(&seed);
        let sig_hex = hex::encode(sk.sign(message).to_bytes());
        Ok((device_id, pk_hex, sig_hex))
    }

    /// Сохраняет токены авторизации пользователя из ответа `AuthResponse` (поддерживает и v2, и legacy)
    /// одной атомарной пакетной операцией. При отсутствии `refresh_token` в ответе явно удаляет
    /// прежний `SECRET_USER_REFRESH`, предотвращая утечку старого refresh-токена.
    pub fn save_auth_response(&self, resp: &crate::protocol::AuthResponse) -> Result<()> {
        let active_token = resp
            .access_token
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&resp.token);
        let exp_str = resp.access_expires_at_ms.map(|e| e.to_string());
        let mut ops: Vec<(&str, Option<&str>)> = Vec::with_capacity(5);
        ops.push((SECRET_USER_SESSION, Some(active_token)));
        ops.push((SECRET_USER_USERNAME, Some(resp.user.username.as_str())));
        ops.push((SECRET_USER_ID, Some(resp.user.id.as_str())));
        if let Some(trimmed) = resp
            .refresh_token
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            ops.push((SECRET_USER_REFRESH, Some(trimmed)));
        } else {
            ops.push((SECRET_USER_REFRESH, None));
        }
        if let Some(ref exp) = exp_str {
            ops.push((SECRET_USER_ACCESS_EXP, Some(exp.as_str())));
        } else {
            ops.push((SECRET_USER_ACCESS_EXP, None));
        }
        if let Err(err) = self.update_batch(&ops) {
            crate::dlog!("[secrets] save_auth_response batch error: {err:#}");
            return Err(err);
        }
        Ok(())
    }

    /// Полностью очищает локальные токены пользовательской сессии одной пакетной операцией.
    pub fn clear_user_auth_tokens(&self) -> Result<()> {
        let ops: [(&str, Option<&str>); 6] = [
            (SECRET_USER_SESSION, None),
            (SECRET_USER_REFRESH, None),
            (SECRET_USER_ACCESS_EXP, None),
            (SECRET_USER_USERNAME, None),
            (SECRET_USER_ID, None),
            (SecretKey::SessionToken.name(), None),
        ];
        if let Err(err) = self.update_batch(&ops) {
            crate::dlog!("[secrets] clear_user_auth_tokens batch error: {err:#}");
            return Err(err);
        }
        Ok(())
    }

    pub fn get_refresh_token(&self) -> Option<String> {
        self.get_named(SECRET_USER_REFRESH)
            .ok()
            .flatten()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }

    pub fn get_access_expires_at_ms(&self) -> Option<i64> {
        self.get_named(SECRET_USER_ACCESS_EXP)
            .ok()
            .flatten()
            .and_then(|s| s.trim().parse::<i64>().ok())
    }

    pub fn get_device_token(&self) -> Option<(String, i64)> {
        let tok = self
            .get_named(SECRET_DEVICE_TOKEN)
            .ok()
            .flatten()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())?;
        let exp = self
            .get_named(SECRET_DEVICE_TOKEN_EXP)
            .ok()
            .flatten()
            .and_then(|s| s.trim().parse::<i64>().ok())
            .unwrap_or(0);
        Some((tok, exp))
    }

    pub fn save_device_token(&self, token: &str, expires_at_ms: i64) {
        let exp = expires_at_ms.to_string();
        let ops = [
            (SECRET_DEVICE_TOKEN, Some(token.trim())),
            (SECRET_DEVICE_TOKEN_EXP, Some(exp.as_str())),
        ];
        if let Err(err) = self.update_batch(&ops) {
            crate::dlog!("[secrets] save_device_token batch error: {err:#}");
        }
    }

    pub fn clear_device_token(&self) {
        let ops = [
            (SECRET_DEVICE_TOKEN, None),
            (SECRET_DEVICE_TOKEN_EXP, None),
        ];
        if let Err(err) = self.update_batch(&ops) {
            crate::dlog!("[secrets] clear_device_token batch error: {err:#}");
        }
    }

    /// Атомарно применяет пакет вставок/удалений секретов за один цикл read → DPAPI → write
    /// вместо N последовательных перезаписей файла.
    pub fn update_batch(&self, ops: &[(&str, Option<&str>)]) -> Result<()> {
        if ops.is_empty() {
            return Ok(());
        }
        let _guard = secret_file_lock().lock().unwrap_or_else(|p| p.into_inner());
        let mut file_ops: Vec<(&str, Option<&str>)> = Vec::with_capacity(ops.len());
        for &(name, value_opt) in ops {
            match value_opt {
                Some(value) => {
                    #[cfg(feature = "desktop-client")]
                    if self.system_enabled {
                        if let Ok(entry) = Entry::new(SERVICE_NAME, name) {
                            if entry.set_password(value).is_ok() {
                                self.update_cached_keyring_key(name, Some(value));
                                file_ops.push((name, None));
                                continue;
                            }
                            let _ = entry.delete_credential();
                            self.update_cached_keyring_key(name, None);
                        }
                    }
                    file_ops.push((name, Some(value)));
                }
                None => {
                    #[cfg(feature = "desktop-client")]
                    if self.system_enabled {
                        if let Ok(entry) = Entry::new(SERVICE_NAME, name) {
                            match entry.delete_credential() {
                                Ok(()) | Err(keyring::Error::NoEntry) => {
                                    self.update_cached_keyring_key(name, None);
                                }
                                Err(err) => {
                                    crate::dlog!(
                                        "[secrets] keyring delete_credential({name}) failed: {err}"
                                    );
                                    // Не отравляем кэш значением None при реальной ошибке удаления
                                    let cache = self.cache();
                                    let mut snap = cache.write().unwrap_or_else(|p| p.into_inner());
                                    snap.keyring_values.remove(name);
                                }
                            }
                        }
                    }
                    file_ops.push((name, None));
                }
            }
        }

        let has_inserts = file_ops.iter().any(|(_, v)| v.is_some());
        if !has_inserts && !self.fallback_file.exists() {
            self.update_cached_file(&SecretFile::default());
            return Ok(());
        }
        let mut file = self.load_file_for_write_unlocked()?;
        let mut changed = false;
        for (name, value_opt) in file_ops {
            match value_opt {
                Some(val) => {
                    if file.values.get(name).map(String::as_str) != Some(val) {
                        file.values.insert(name.to_string(), val.to_string());
                        changed = true;
                    }
                }
                None => {
                    if file.values.remove(name).is_some() {
                        changed = true;
                    }
                }
            }
        }
        if changed {
            self.save_file_unlocked(&file)?;
        }
        self.update_cached_file(&file);
        Ok(())
    }

    /// Динамический ключ по имени — для токенов сессий, устройств и сторонних серверов.
    ///
    /// При успешной записи в системный keyring (Windows Credential Manager)
    /// файловая копия удаляется, чтобы не хранить секреты в открытом файле.
    /// Если системный keyring недоступен, данные сохраняются в DPAPI-зашифрованный fallback-файл.
    pub fn set_named(&self, name: &str, value: &str) -> Result<SecretBackend> {
        let _guard = secret_file_lock().lock().unwrap_or_else(|p| p.into_inner());
        #[cfg(feature = "desktop-client")]
        if self.system_enabled {
            if let Ok(entry) = Entry::new(SERVICE_NAME, name) {
                if entry.set_password(value).is_ok() {
                    self.update_cached_keyring_key(name, Some(value));
                    let _ = self.remove_named_file_value_unlocked(name);
                    return Ok(SecretBackend::System);
                }
                // Удаляем устаревшую запись в keyring при откате на файловый DPAPI-бэкенд
                let _ = entry.delete_credential();
                self.update_cached_keyring_key(name, None);
            }
        }
        self.set_named_file_value_unlocked(name, value)?;
        Ok(SecretBackend::File)
    }

    pub fn get_named(&self, name: &str) -> Result<Option<String>> {
        let cache = self.cache();
        // Быстрый путь (read-lock в RAM): ноль обращений к диску, DPAPI и системному keyring.
        if let Some(hit) = self.try_get_cached_named(name) {
            return Ok(hit);
        }

        // Холодный путь сериализован через secret_file_lock(), чтобы избежать гонки
        // воскрешения токена (get_named vs remove_named/set_named/update_batch).
        let _guard = secret_file_lock().lock().unwrap_or_else(|p| p.into_inner());

        let need_keyring = {
            let snap = cache.read().unwrap_or_else(|p| p.into_inner());
            if self.system_enabled {
                if let Some(cached_kr) = snap.keyring_values.get(name) {
                    if let Some(val) = cached_kr {
                        if !val.is_empty() {
                            return Ok(Some(val.to_string()));
                        }
                    }
                    if let Some(ref file_vals) = snap.file_values {
                        return Ok(file_vals
                            .get(name)
                            .filter(|v| !v.trim().is_empty())
                            .map(|v| v.to_string()));
                    }
                    false
                } else {
                    true
                }
            } else {
                if let Some(ref file_vals) = snap.file_values {
                    return Ok(file_vals
                        .get(name)
                        .filter(|v| !v.trim().is_empty())
                        .map(|v| v.to_string()));
                }
                false
            }
        };

        #[cfg(feature = "desktop-client")]
        if need_keyring && self.system_enabled {
            match Entry::new(SERVICE_NAME, name).and_then(|entry| entry.get_password()) {
                Ok(val) if !val.is_empty() => {
                    self.update_cached_keyring_key(name, Some(&val));
                    return Ok(Some(val));
                }
                Ok(_) | Err(keyring::Error::NoEntry) => {
                    // Ключ гарантированно отсутствует в системном keyring — безопасно кэшируем None.
                    self.update_cached_keyring_key(name, None);
                }
                Err(err) => {
                    // Транзиентная системная ошибка Credential Manager: НЕ отравляем кэш до рестарта.
                    crate::dlog!(
                        "[secrets] keyring read transient error for {name} (not cached): {err}"
                    );
                }
            }
        }
        #[cfg(not(feature = "desktop-client"))]
        let _ = need_keyring;

        {
            let snap = cache.read().unwrap_or_else(|p| p.into_inner());
            if let Some(ref file_vals) = snap.file_values {
                return Ok(file_vals
                    .get(name)
                    .filter(|v| !v.trim().is_empty())
                    .map(|v| v.to_string()));
            }
        }

        let file = self.load_file_unlocked()?;
        self.update_cached_file(&file);
        if let Some(val) = file.values.get(name).filter(|v| !v.trim().is_empty()) {
            return Ok(Some(val.clone()));
        }
        Ok(None)
    }

    pub fn remove_named(&self, name: &str) -> Result<()> {
        let _guard = secret_file_lock().lock().unwrap_or_else(|p| p.into_inner());
        #[cfg(feature = "desktop-client")]
        if self.system_enabled {
            if let Ok(entry) = Entry::new(SERVICE_NAME, name) {
                match entry.delete_credential() {
                    Ok(()) | Err(keyring::Error::NoEntry) => {
                        self.update_cached_keyring_key(name, None);
                    }
                    Err(err) => {
                        crate::dlog!("[secrets] keyring delete_credential({name}) failed: {err}");
                    }
                }
            }
        }
        self.remove_named_file_value_unlocked(name)
    }

    fn load_file_for_write_unlocked(&self) -> Result<SecretFile> {
        match self.load_file_unlocked() {
            Ok(file) => Ok(file),
            Err(err) => {
                // Временная ошибка ОС/диска (блокировка антивирусом, PermissionDenied, sharing violation)
                // или отказ Windows DPAPI (сбой профиля/ключа): НИКОГДА не сносим `secrets.json` в `.corrupt`,
                // чтобы не уничтожить остальные аккаунты и токены.
                let preserve_file = err.chain().any(|c| {
                    if c.is::<std::io::Error>() {
                        return true;
                    }
                    #[cfg(windows)]
                    if c.is::<dpapi::DpapiError>() {
                        return true;
                    }
                    false
                });
                if preserve_file {
                    return Err(err);
                }
                crate::dlog!(
                    "[secrets] файл секретов повреждён ({}), переносим в .corrupt: {err:#}",
                    self.fallback_file.display()
                );
                let corrupt = self.fallback_file.with_extension("json.corrupt");
                let _ = replace_file_atomic(&self.fallback_file, &corrupt);
                Ok(SecretFile::default())
            }
        }
    }

    fn set_named_file_value_unlocked(&self, name: &str, value: &str) -> Result<()> {
        let mut file = self.load_file_for_write_unlocked()?;
        file.values.insert(name.to_string(), value.to_string());
        self.save_file_unlocked(&file)?;
        self.update_cached_file(&file);
        Ok(())
    }

    fn remove_named_file_value_unlocked(&self, name: &str) -> Result<()> {
        if !self.fallback_file.exists() {
            self.update_cached_file(&SecretFile::default());
            return Ok(());
        }
        let mut file = self.load_file_for_write_unlocked()?;
        if file.values.remove(name).is_some() {
            self.save_file_unlocked(&file)?;
        }
        self.update_cached_file(&file);
        Ok(())
    }

    fn load_file_unlocked(&self) -> Result<SecretFile> {
        if !self.fallback_file.exists() {
            return Ok(SecretFile::default());
        }
        let raw = Zeroizing::new(fs::read(&self.fallback_file).with_context(|| {
            format!(
                "Не удалось прочитать локальные секреты {}",
                self.fallback_file.display()
            )
        })?);
        if raw.is_empty() {
            return Ok(SecretFile::default());
        }

        #[cfg(windows)]
        if let Some(encrypted) = raw.strip_prefix(DPAPI_MAGIC) {
            let decrypted = Zeroizing::new(
                dpapi::unprotect(encrypted)
                    .context("Не удалось расшифровать локальные секреты через Windows DPAPI")?,
            );
            return serde_json::from_slice(&decrypted).context("Локальные секреты повреждены");
        }

        let parsed: SecretFile =
            serde_json::from_slice(&raw).context("Локальные секреты повреждены")?;

        // Прозрачная миграция старого открытого secrets.json в DPAPI-формат на Windows.
        #[cfg(windows)]
        {
            let _ = self.save_file_unlocked(&parsed);
        }

        Ok(parsed)
    }

    #[allow(dead_code)]
    fn remove_file_value(&self, key: SecretKey) -> Result<()> {
        let _guard = secret_file_lock().lock().unwrap_or_else(|p| p.into_inner());
        if !self.fallback_file.exists() {
            return Ok(());
        }
        let mut file = self.load_file_for_write_unlocked()?;
        if file.values.remove(key.name()).is_some() {
            self.save_file_unlocked(&file)?;
        }
        Ok(())
    }

    fn save_file_unlocked(&self, value: &SecretFile) -> Result<()> {
        if value.values.is_empty() {
            if self.fallback_file.exists() {
                let _ = fs::remove_file(&self.fallback_file);
            }
            return Ok(());
        }
        if let Some(parent) = self.fallback_file.parent() {
            fs::create_dir_all(parent).with_context(|| {
                format!("Не удалось создать каталог секретов {}", parent.display())
            })?;
        }
        let json_bytes = Zeroizing::new(
            serde_json::to_vec(value).context("Не удалось собрать локальные секреты")?,
        );

        #[cfg(windows)]
        let payload = {
            let protected = dpapi::protect(&json_bytes)
                .context("Не удалось зашифровать локальные секреты через Windows DPAPI")?;
            let mut buf = Vec::with_capacity(DPAPI_MAGIC.len() + protected.len());
            buf.extend_from_slice(DPAPI_MAGIC);
            buf.extend_from_slice(&protected);
            buf
        };

        #[cfg(not(windows))]
        let payload = json_bytes;

        write_private_atomic(&self.fallback_file, &payload)
    }
}

#[cfg(windows)]
mod dpapi {
    use std::ptr::{null, null_mut};

    use anyhow::Result;
    use zeroize::Zeroize;

    #[derive(Debug, Clone, Copy)]
    pub(super) struct DpapiError(pub(super) &'static str);

    impl std::fmt::Display for DpapiError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(self.0)
        }
    }

    impl std::error::Error for DpapiError {}

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptProtectData(
            p_data_in: *const DataBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut std::ffi::c_void,
            p_prompt_struct: *mut std::ffi::c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;

        fn CryptUnprotectData(
            p_data_in: *const DataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut std::ffi::c_void,
            p_prompt_struct: *mut std::ffi::c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(h_mem: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    }

    pub fn protect(plaintext: &[u8]) -> Result<Vec<u8>> {
        let mut input = plaintext.to_vec();
        let cb_data = u32::try_from(input.len())
            .map_err(|_| anyhow::Error::new(DpapiError("CryptProtectData input exceeds u32::MAX")))?;
        let in_blob = DataBlob {
            cb_data,
            pb_data: input.as_mut_ptr(),
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: null_mut(),
        };
        let ok = unsafe {
            CryptProtectData(
                &in_blob,
                null(),
                null(),
                null_mut(),
                null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        input.zeroize();
        if ok == 0 || out_blob.pb_data.is_null() {
            return Err(anyhow::Error::new(DpapiError("CryptProtectData failed")));
        }
        let out = unsafe {
            let slice = std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize);
            let vec = slice.to_vec();
            LocalFree(out_blob.pb_data as *mut std::ffi::c_void);
            vec
        };
        Ok(out)
    }

    pub fn unprotect(ciphertext: &[u8]) -> Result<Vec<u8>> {
        let mut input = ciphertext.to_vec();
        let cb_data = u32::try_from(input.len())
            .map_err(|_| anyhow::Error::new(DpapiError("CryptUnprotectData input exceeds u32::MAX")))?;
        let in_blob = DataBlob {
            cb_data,
            pb_data: input.as_mut_ptr(),
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: null_mut(),
        };
        let ok = unsafe {
            CryptUnprotectData(
                &in_blob,
                null_mut(),
                null(),
                null_mut(),
                null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 || out_blob.pb_data.is_null() {
            return Err(anyhow::Error::new(DpapiError("CryptUnprotectData failed")));
        }
        let out = unsafe {
            let slice =
                std::slice::from_raw_parts_mut(out_blob.pb_data, out_blob.cb_data as usize);
            let vec = slice.to_vec();
            slice.zeroize();
            LocalFree(out_blob.pb_data as *mut std::ffi::c_void);
            vec
        };
        Ok(out)
    }
}

pub(crate) use crate::fs_util::replace_file_atomic;

fn unique_atomic_temp_path(path: &std::path::Path) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_else(|| std::ffi::OsString::from("secrets.json"));
    name.push(format!(".tmp-{}", uuid::Uuid::new_v4().simple()));
    path.with_file_name(name)
}

#[cfg(unix)]
fn write_private_atomic(path: &std::path::Path, value: &[u8]) -> Result<()> {
    use std::os::unix::fs::OpenOptionsExt;

    if fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        anyhow::bail!("символические ссылки в хранилище секретов запрещены");
    }
    let tmp = unique_atomic_temp_path(path);
    let write_res: Result<()> = (|| {
        let mut file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&tmp)
            .with_context(|| format!("Не удалось открыть {}", tmp.display()))?;
        std::io::Write::write_all(&mut file, value)
            .with_context(|| format!("Не удалось записать {}", tmp.display()))?;
        let _ = file.sync_all();
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    if let Err(err) = replace_file_atomic(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(err).with_context(|| format!("Не удалось обновить {}", path.display()));
    }
    Ok(())
}

#[cfg(not(unix))]
fn write_private_atomic(path: &std::path::Path, value: &[u8]) -> Result<()> {
    if fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        anyhow::bail!("символические ссылки в хранилище секретов запрещены");
    }
    let tmp = unique_atomic_temp_path(path);
    let write_res: Result<()> = (|| {
        let mut file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&tmp)
            .with_context(|| format!("Не удалось создать {}", tmp.display()))?;
        std::io::Write::write_all(&mut file, value)
            .with_context(|| format!("Не удалось записать {}", tmp.display()))?;
        let _ = file.sync_all();
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    if let Err(err) = replace_file_atomic(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(err).with_context(|| format!("Не удалось обновить {}", path.display()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_fallback_roundtrip_works() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("secrets.json");
        let store = SecretStore::file_only(path.clone());
        assert_eq!(
            store.set(SecretKey::YandexToken, "super-secret-token").unwrap(),
            SecretBackend::File
        );
        #[cfg(windows)]
        {
            let disk = fs::read(&path).unwrap();
            assert!(disk.starts_with(DPAPI_MAGIC));
            assert!(!String::from_utf8_lossy(&disk).contains("super-secret-token"));
        }
        assert_eq!(
            store.get(SecretKey::YandexToken).unwrap().as_deref(),
            Some("super-secret-token")
        );
        store.remove(SecretKey::YandexToken).unwrap();
        assert_eq!(store.get(SecretKey::YandexToken).unwrap(), None);
        assert!(!path.exists());
    }

    #[test]
    fn legacy_plaintext_secrets_migrate_to_dpapi() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("secrets.json");
        fs::write(&path, r#"{"values":{"yandex-token":"legacy-val"}}"#).unwrap();

        let store = SecretStore::file_only(path.clone());
        assert_eq!(
            store.get(SecretKey::YandexToken).unwrap().as_deref(),
            Some("legacy-val")
        );
        #[cfg(windows)]
        {
            let disk = fs::read(&path).unwrap();
            assert!(disk.starts_with(DPAPI_MAGIC));
            assert!(!String::from_utf8_lossy(&disk).contains("legacy-val"));
        }
    }

    #[test]
    fn device_keypair_is_stable_and_signs() {
        let temp = tempfile::tempdir().unwrap();
        let store = SecretStore::file_only(temp.path().join("secrets.json"));
        let (id1, seed1, pk1) = store.ensure_device_keypair().unwrap();
        let (id2, seed2, pk2) = store.ensure_device_keypair().unwrap();
        assert_eq!(id1, id2);
        assert_eq!(seed1, seed2);
        assert_eq!(pk1, pk2);
        assert_eq!(pk1.len(), 64);

        let (_, _, sig) = store.sign_device_message(b"hello-vessel").unwrap();
        assert_eq!(sig.len(), 128);
    }

    #[test]
    fn b1_update_batch_is_atomic_and_corrupt_json_recovers_while_io_error_preserves_file() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("secrets.json");
        let store = SecretStore::file_only(path.clone());

        store
            .update_batch(&[
                ("k1", Some("v1")),
                ("k2", Some("v2")),
                ("k3", Some("v3")),
            ])
            .unwrap();
        assert_eq!(store.get_named("k1").unwrap().as_deref(), Some("v1"));
        assert_eq!(store.get_named("k2").unwrap().as_deref(), Some("v2"));
        assert_eq!(store.get_named("k3").unwrap().as_deref(), Some("v3"));

        store
            .update_batch(&[("k1", None), ("k2", Some("v2_new"))])
            .unwrap();
        assert_eq!(store.get_named("k1").unwrap(), None);
        assert_eq!(store.get_named("k2").unwrap().as_deref(), Some("v2_new"));
        assert_eq!(store.get_named("k3").unwrap().as_deref(), Some("v3"));

        // При настоящей порче JSON файл переносится в .corrupt и хранилище восстанавливается
        fs::write(&path, b"{not valid json!!!").unwrap();
        store.set_named("fresh", "ok").unwrap();
        assert_eq!(store.get_named("fresh").unwrap().as_deref(), Some("ok"));
        assert!(path.with_extension("json.corrupt").exists());

        // При I/O ошибке (например, директория вместо файла) НЕ уносим путь в .corrupt
        let dir_as_file = temp.path().join("locked.json");
        fs::create_dir(&dir_as_file).unwrap();
        let locked_store = SecretStore::file_only(dir_as_file.clone());
        assert!(locked_store.set_named("x", "y").is_err());
        assert!(dir_as_file.exists());
        assert!(!dir_as_file.with_extension("json.corrupt").exists());
        // ensure_device_keypair также обязан пробрасывать ошибку записи ключа
        assert!(locked_store.ensure_device_keypair().is_err());

        // На Windows ошибка DPAPI (нерасшифровываемый блоб VSLDPAPI1) НЕ должна переносить файл в .corrupt
        #[cfg(windows)]
        {
            let dpapi_path = temp.path().join("dpapi_locked.json");
            let mut fake_dpapi = Vec::from(DPAPI_MAGIC);
            fake_dpapi.extend_from_slice(b"not-a-valid-dpapi-blob");
            fs::write(&dpapi_path, &fake_dpapi).unwrap();
            let dpapi_store = SecretStore::file_only(dpapi_path.clone());
            assert!(dpapi_store.set_named("k", "v").is_err());
            assert_eq!(fs::read(&dpapi_path).unwrap(), fake_dpapi);
            assert!(!dpapi_path.with_extension("json.corrupt").exists());
        }
    }
}
