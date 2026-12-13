use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    sync::{Mutex, OnceLock},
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

#[derive(Clone, Debug)]
pub struct SecretStore {
    fallback_file: PathBuf,
    system_enabled: bool,
}

#[derive(Default, Deserialize, Serialize)]
struct SecretFile {
    values: BTreeMap<String, String>,
}

impl SecretStore {
    pub fn new(fallback_file: PathBuf) -> Self {
        Self {
            fallback_file,
            system_enabled: true,
        }
    }

    #[cfg(test)]
    pub(crate) fn file_only(fallback_file: PathBuf) -> Self {
        Self {
            fallback_file,
            system_enabled: false,
        }
    }

    pub fn set(&self, key: SecretKey, value: &str) -> Result<SecretBackend> {
        #[cfg(feature = "desktop-client")]
        if self.system_enabled {
            if let Ok(entry) = Entry::new(SERVICE_NAME, key.name()) {
                if entry.set_password(value).is_ok() {
                    let _ = self.remove_file_value(key);
                    return Ok(SecretBackend::System);
                }
                // Если запись в keyring не удалась (например, лимит 2560 байт в Windows Credential Manager),
                // обязательно удаляем устаревшее значение в keyring, чтобы оно не перекрывало новый файл.
                let _ = entry.delete_credential();
            }
        }
        self.set_file_value(key, value)?;
        Ok(SecretBackend::File)
    }

    pub fn get(&self, key: SecretKey) -> Result<Option<String>> {
        #[cfg(feature = "desktop-client")]
        if self.system_enabled {
            if let Ok(value) =
                Entry::new(SERVICE_NAME, key.name()).and_then(|entry| entry.get_password())
                && !value.is_empty()
            {
                return Ok(Some(value));
            }
        }
        let file = self.load_file()?;
        if let Some(val) = file.values.get(key.name()).filter(|v| !v.trim().is_empty()) {
            return Ok(Some(val.clone()));
        }
        Ok(None)
    }

    pub fn remove(&self, key: SecretKey) -> Result<()> {
        self.remove_named(key.name())
    }

    /// Возвращает стабильный идентификатор установки (device ID) или генерирует новый UUID v4.
    pub fn ensure_installation_id(&self) -> String {
        if let Ok(Some(existing)) = self.get(SecretKey::InstallationId) {
            let trimmed = existing.trim().to_string();
            if !trimmed.is_empty() {
                return trimmed;
            }
        }
        let generated = uuid::Uuid::new_v4().to_string();
        let _ = self.set_named(SecretKey::InstallationId.name(), &generated);
        generated
    }

    /// Возвращает `(device_id, seed_bytes, public_key_hex)` для Ed25519-подписи запросов устройства.
    /// При первом обращении генерирует и сохраняет приватный 32-байтный seed в keyring/DPAPI.
    pub fn ensure_device_keypair(&self) -> (String, [u8; 32], String) {
        let device_id = self.ensure_installation_id();
        if let Ok(Some(existing_hex)) = self.get(SecretKey::InstallationPrivateKey) {
            let existing_hex = Zeroizing::new(existing_hex);
            if let Ok(bytes) = hex::decode(existing_hex.trim()) {
                let bytes = Zeroizing::new(bytes);
                if bytes.len() == 32 {
                    let mut seed = [0u8; 32];
                    seed.copy_from_slice(&bytes);
                    let sk = SigningKey::from_bytes(&seed);
                    let pk_hex = hex::encode(sk.verifying_key().to_bytes());
                    return (device_id, seed, pk_hex);
                }
            }
        }
        let mut seed = [0u8; 32];
        rand_core::OsRng.fill_bytes(&mut seed);
        let seed_hex = Zeroizing::new(hex::encode(seed));
        let _ = self.set(SecretKey::InstallationPrivateKey, &seed_hex);
        let sk = SigningKey::from_bytes(&seed);
        let pk_hex = hex::encode(sk.verifying_key().to_bytes());
        (device_id, seed, pk_hex)
    }

    /// Подписывает произвольное сообщение ключом устройства и возвращает `(device_id, public_key_hex, signature_hex)`.
    pub fn sign_device_message(&self, message: &[u8]) -> (String, String, String) {
        let (device_id, mut seed, pk_hex) = self.ensure_device_keypair();
        let sk = SigningKey::from_bytes(&seed);
        seed.zeroize();
        let sig_hex = hex::encode(sk.sign(message).to_bytes());
        (device_id, pk_hex, sig_hex)
    }

    /// Сохраняет токены авторизации пользователя из ответа `AuthResponse` (поддерживает и v2, и legacy).
    pub fn save_auth_response(&self, resp: &crate::protocol::AuthResponse) {
        let active_token = resp
            .access_token
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&resp.token);
        let _ = self.set_named(SECRET_USER_SESSION, active_token);
        let _ = self.set_named(SECRET_USER_USERNAME, &resp.user.username);
        let _ = self.set_named(SECRET_USER_ID, &resp.user.id);
        if let Some(ref refresh) = resp.refresh_token {
            if !refresh.trim().is_empty() {
                let _ = self.set_named(SECRET_USER_REFRESH, refresh.trim());
            }
        }
        if let Some(exp) = resp.access_expires_at_ms {
            let _ = self.set_named(SECRET_USER_ACCESS_EXP, &exp.to_string());
        } else {
            let _ = self.remove_named(SECRET_USER_ACCESS_EXP);
        }
    }

    /// Полностью очищает локальные токены пользовательской сессии (при logout / отзыве).
    pub fn clear_user_auth_tokens(&self) {
        let _ = self.remove_named(SECRET_USER_SESSION);
        let _ = self.remove_named(SECRET_USER_REFRESH);
        let _ = self.remove_named(SECRET_USER_ACCESS_EXP);
        let _ = self.remove_named(SECRET_USER_USERNAME);
        let _ = self.remove_named(SECRET_USER_ID);
        let _ = self.remove(SecretKey::SessionToken);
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
        let _ = self.set_named(SECRET_DEVICE_TOKEN, token.trim());
        let _ = self.set_named(SECRET_DEVICE_TOKEN_EXP, &expires_at_ms.to_string());
    }

    pub fn clear_device_token(&self) {
        let _ = self.remove_named(SECRET_DEVICE_TOKEN);
        let _ = self.remove_named(SECRET_DEVICE_TOKEN_EXP);
    }

    /// Динамический ключ по имени — для токенов сессий, устройств и сторонних серверов.
    ///
    /// При успешной записи в системный keyring (Windows Credential Manager)
    /// файловая копия удаляется, чтобы не хранить секреты в открытом файле.
    /// Если системный keyring недоступен, данные сохраняются в DPAPI-зашифрованный fallback-файл.
    pub fn set_named(&self, name: &str, value: &str) -> Result<SecretBackend> {
        #[cfg(feature = "desktop-client")]
        if self.system_enabled {
            if let Ok(entry) = Entry::new(SERVICE_NAME, name) {
                if entry.set_password(value).is_ok() {
                    let _ = self.remove_named_file_value(name);
                    return Ok(SecretBackend::System);
                }
                // Удаляем устаревшую запись в keyring при откате на файловый DPAPI-бэкенд
                let _ = entry.delete_credential();
            }
        }
        self.set_named_file_value(name, value)?;
        Ok(SecretBackend::File)
    }

    pub fn get_named(&self, name: &str) -> Result<Option<String>> {
        #[cfg(feature = "desktop-client")]
        if self.system_enabled {
            if let Ok(value) = Entry::new(SERVICE_NAME, name).and_then(|entry| entry.get_password())
                && !value.is_empty()
            {
                return Ok(Some(value));
            }
        }
        let _guard = secret_file_lock().lock().unwrap_or_else(|p| p.into_inner());
        let file = self.load_file_unlocked()?;
        if let Some(val) = file.values.get(name).filter(|v| !v.trim().is_empty()) {
            return Ok(Some(val.clone()));
        }
        Ok(None)
    }

    pub fn remove_named(&self, name: &str) -> Result<()> {
        #[cfg(feature = "desktop-client")]
        if self.system_enabled {
            if let Ok(entry) = Entry::new(SERVICE_NAME, name) {
                let _ = entry.delete_credential();
            }
        }
        self.remove_named_file_value(name)
    }

    fn set_named_file_value(&self, name: &str, value: &str) -> Result<()> {
        let _guard = secret_file_lock().lock().unwrap_or_else(|p| p.into_inner());
        let mut file = self.load_file_unlocked()?;
        file.values.insert(name.to_string(), value.to_string());
        self.save_file_unlocked(&file)
    }

    fn remove_named_file_value(&self, name: &str) -> Result<()> {
        let _guard = secret_file_lock().lock().unwrap_or_else(|p| p.into_inner());
        if !self.fallback_file.exists() {
            return Ok(());
        }
        let mut file = self.load_file_unlocked()?;
        if file.values.remove(name).is_some() {
            self.save_file_unlocked(&file)?;
        }
        Ok(())
    }

    fn load_file(&self) -> Result<SecretFile> {
        let _guard = secret_file_lock().lock().unwrap_or_else(|p| p.into_inner());
        self.load_file_unlocked()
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

    fn set_file_value(&self, key: SecretKey, value: &str) -> Result<()> {
        let _guard = secret_file_lock().lock().unwrap_or_else(|p| p.into_inner());
        let mut file = self.load_file_unlocked()?;
        file.values
            .insert(key.name().to_string(), value.to_string());
        self.save_file_unlocked(&file)
    }

    fn remove_file_value(&self, key: SecretKey) -> Result<()> {
        let _guard = secret_file_lock().lock().unwrap_or_else(|p| p.into_inner());
        if !self.fallback_file.exists() {
            return Ok(());
        }
        let mut file = self.load_file_unlocked()?;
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

    use anyhow::{Result, bail};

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
        use zeroize::Zeroize;
        let mut input = plaintext.to_vec();
        let in_blob = DataBlob {
            cb_data: u32::try_from(input.len()).unwrap_or(u32::MAX),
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
            bail!("CryptProtectData failed");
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
        let in_blob = DataBlob {
            cb_data: u32::try_from(input.len()).unwrap_or(u32::MAX),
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
            bail!("CryptUnprotectData failed");
        }
        let out = unsafe {
            let slice =
                std::slice::from_raw_parts_mut(out_blob.pb_data, out_blob.cb_data as usize);
            let vec = slice.to_vec();
            std::ptr::write_bytes(out_blob.pb_data, 0, out_blob.cb_data as usize);
            LocalFree(out_blob.pb_data as *mut std::ffi::c_void);
            vec
        };
        Ok(out)
    }
}

#[cfg(windows)]
pub(crate) fn replace_file_atomic(
    src: &std::path::Path,
    dst: &std::path::Path,
) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
    const MOVEFILE_WRITE_THROUGH: u32 = 0x8;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileExW(
            lp_existing_file_name: *const u16,
            lp_new_file_name: *const u16,
            dw_flags: u32,
        ) -> i32;
    }
    let mut src_w: Vec<u16> = src.as_os_str().encode_wide().collect();
    src_w.push(0);
    let mut dst_w: Vec<u16> = dst.as_os_str().encode_wide().collect();
    dst_w.push(0);
    let ok = unsafe {
        MoveFileExW(
            src_w.as_ptr(),
            dst_w.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok != 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(not(windows))]
pub(crate) fn replace_file_atomic(
    src: &std::path::Path,
    dst: &std::path::Path,
) -> std::io::Result<()> {
    fs::rename(src, dst)
}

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
        let (id1, seed1, pk1) = store.ensure_device_keypair();
        let (id2, seed2, pk2) = store.ensure_device_keypair();
        assert_eq!(id1, id2);
        assert_eq!(seed1, seed2);
        assert_eq!(pk1, pk2);
        assert_eq!(pk1.len(), 64);

        let (_, _, sig) = store.sign_device_message(b"hello-vessel");
        assert_eq!(sig.len(), 128);
    }
}
