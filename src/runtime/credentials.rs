use crate::{
    credentials::{CredentialKind, CredentialState},
    model::ProviderKind,
    secrets::{SecretKey, SecretStore},
};

use super::Runtime;

impl Runtime {
    pub fn credential_state(&self) -> anyhow::Result<CredentialState> {
        CredentialState::load(&self.secrets)
    }

    pub fn secrets(&self) -> &SecretStore {
        &self.secrets
    }

    pub fn remove_credential(&mut self, key: SecretKey) -> anyhow::Result<()> {
        let active_user_id = self
            .secrets
            .get_named(crate::secrets::SECRET_USER_ID)
            .ok()
            .flatten()
            .filter(|v| !v.trim().is_empty());

        let remove_key = |k: SecretKey| {
            if let Err(err) = self.secrets.remove(k) {
                crate::dlog!("[credentials] failed to remove {}: {err}", k.name());
            }
            if let Some(ref uid) = active_user_id {
                let ns = crate::vault_sync::account_secret_key(uid, k.name());
                if let Err(err) = self.secrets.remove_named(&ns) {
                    crate::dlog!("[credentials] failed to remove {ns}: {err}");
                }
            }
        };

        self.secrets.remove(key)?;
        if let Some(ref uid) = active_user_id {
            let ns = crate::vault_sync::account_secret_key(uid, key.name());
            if let Err(err) = self.secrets.remove_named(&ns) {
                crate::dlog!("[credentials] failed to remove {ns}: {err}");
            }
        }
        if key == SecretKey::SoundCloudClientIdOverride
            || key == SecretKey::SoundCloudClientId
            || key == SecretKey::SoundCloudOAuthToken
        {
            remove_key(SecretKey::SoundCloudClientIdOverride);
            remove_key(SecretKey::SoundCloudClientId);
            remove_key(SecretKey::SoundCloudOAuthToken);
        } else if key == SecretKey::SpotifySpDc || key == SecretKey::SpotifyOAuthRefreshToken {
            remove_key(SecretKey::SpotifySpDc);
            remove_key(SecretKey::SpotifyOAuthRefreshToken);
        } else if key == SecretKey::YouTubeCookie || key == SecretKey::YouTubeOAuthRefresh {
            remove_key(SecretKey::YouTubeCookie);
            remove_key(SecretKey::YouTubeOAuthRefresh);
        }
        match key {
            SecretKey::SoundCloudClientIdOverride
            | SecretKey::SoundCloudClientId
            | SecretKey::SoundCloudOAuthToken => {
                // Если доступен гостевой (публичный) доступ через сервер, оставляем сервис активным
                self.config.soundcloud_enabled =
                    self.is_guest_provider(ProviderKind::SoundCloud);
            }
            SecretKey::YandexToken => {
                self.config.yandex_enabled = self.is_guest_provider(ProviderKind::YandexMusic);
            }
            SecretKey::DeezerArl => {
                self.config.deezer_enabled = self.is_guest_provider(ProviderKind::Deezer);
            }
            SecretKey::SpotifySpDc | SecretKey::SpotifyOAuthRefreshToken => {
                self.config.spotify_enabled = false;
            }
            SecretKey::YouTubeCookie | SecretKey::YouTubeOAuthRefresh => {}
            _ => {}
        }
        self.reload_providers();
        Ok(())
    }

    pub fn save_credential(&mut self, kind: CredentialKind, value: &str) -> Result<(), String> {
        let value = value.trim();
        if value.is_empty() {
            return Err("ключ пустой".to_string());
        }
        self.secrets
            .set(kind.secret_key(), value)
            .map_err(|error| error.to_string())?;
        match kind {
            CredentialKind::SoundCloudClientId | CredentialKind::SoundCloudOAuthToken => {
                self.config.soundcloud_enabled = true;
                self.config.soundcloud_client_id_override = None;
            }
            CredentialKind::YandexToken => self.config.yandex_enabled = true,
            CredentialKind::DeezerArl => self.config.deezer_enabled = true,
            CredentialKind::SpotifySpDc => self.config.spotify_enabled = true,
            CredentialKind::SpotifyOAuthRefreshToken => {
                self.config.spotify_enabled = true;
            }
            CredentialKind::YouTubeCookie | CredentialKind::YouTubeOAuthRefresh => {
                self.config.youtube_music_enabled = true;
            }
        }
        self.reload_providers();
        Ok(())
    }

    /// Включает/выключает провайдера по флагу конфига и сразу пересобирает реестр,
    /// чтобы переключение в Настройках действовало без перезапуска приложения.
    pub fn set_provider_enabled(&mut self, kind: ProviderKind, enabled: bool) {
        match kind {
            ProviderKind::SoundCloud => self.config.soundcloud_enabled = enabled,
            ProviderKind::YandexMusic => self.config.yandex_enabled = enabled,
            ProviderKind::Deezer => self.config.deezer_enabled = enabled,
            ProviderKind::Spotify => self.config.spotify_enabled = enabled,
            ProviderKind::YouTubeMusic => self.config.youtube_music_enabled = enabled,
            ProviderKind::Local => {}
        }
        self.reload_providers();
    }

    pub fn save_named_secret(&self, name: &str, value: &str) -> Result<(), anyhow::Error> {
        validate_public_named_secret_key(name)?;
        self.secrets.set_named(name, value).map(|_| ())
    }

    pub fn get_named_secret(&self, name: &str) -> anyhow::Result<Option<String>> {
        validate_public_named_secret_key(name)?;
        self.secrets.get_named(name)
    }

    pub fn remove_named_secret(&self, name: &str) -> Result<(), anyhow::Error> {
        validate_public_named_secret_key(name)?;
        self.secrets.remove_named(name).map(|_| ())
    }
}

fn validate_public_named_secret_key(name: &str) -> anyhow::Result<()> {
    if name.is_empty()
        || name.len() > 256
        || name != name.trim()
        || name.chars().any(|c| c.is_control())
    {
        anyhow::bail!("некорректное имя секрета");
    }
    let lower = name.to_ascii_lowercase();
    let is_reserved = SecretKey::ALL
        .iter()
        .any(|k| k.name().eq_ignore_ascii_case(&lower))
        || matches!(
            lower.as_str(),
            "vessel-user-session"
                | "vessel-user-refresh"
                | "vessel-user-access-exp"
                | "vessel-user-username"
                | "vessel-user-id"
                | "installation-private-key"
                | "installation-id"
                | "session-token"
                | "vessel-device-token"
                | "vessel-device-token-exp"
                | "musixmatch-user-token"
        )
        || lower.starts_with("vessel:account:");
    if is_reserved {
        anyhow::bail!("доступ к системному ключу «{name}» запрещён");
    }
    // Строгий белый список: через публичный Runtime API разрешены ТОЛЬКО токены сторонних серверов `vessel-server:<id>`.
    let Some(suffix) = name.strip_prefix("vessel-server:") else {
        anyhow::bail!(
            "доступ к ключу «{name}» запрещён: разрешены только ключи вида vessel-server:<id>"
        );
    };
    if suffix.is_empty()
        || suffix.len() > 128
        || !suffix
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        anyhow::bail!("некорректный идентификатор сервера в имени секрета");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfig;
    use crate::storage::Storage;

    #[test]
    fn h8_named_secret_allowlist_blocks_provider_and_system_secrets() {
        let temp = tempfile::tempdir().unwrap();
        let secrets = SecretStore::file_only(temp.path().join("secrets.json"));
        secrets
            .set(SecretKey::SpotifySpDc, "top-secret-sp-dc")
            .unwrap();
        let storage = Storage::new(temp.path().join("library.sqlite3"));
        storage.initialize().unwrap();
        let runtime = Runtime::new(&AppConfig::default(), &secrets, storage);

        // Provider secrets and system keys must be strictly blocked
        assert!(runtime.get_named_secret("spotify-sp-dc").is_err());
        assert!(runtime.get_named_secret("yandex-token").is_err());
        assert!(runtime.get_named_secret("deezer-arl").is_err());
        assert!(runtime.get_named_secret("youtube-cookie").is_err());
        assert!(runtime.get_named_secret("vessel-user-session").is_err());
        assert!(runtime.get_named_secret("vessel:account:u1:spotify-sp-dc").is_err());
        assert!(runtime.save_named_secret("spotify-sp-dc", "evil").is_err());
        assert!(runtime.remove_named_secret("spotify-sp-dc").is_err());

        // Malformed vessel-server keys rejected
        assert!(runtime.get_named_secret("vessel-server:").is_err());
        assert!(runtime.get_named_secret(" vessel-server:abc ").is_err());
        assert!(runtime.get_named_secret("vessel-server:../evil").is_err());
        assert!(runtime.get_named_secret("vessel-server:a\nb").is_err());

        // Valid vessel-server:<id> key works end-to-end
        runtime
            .save_named_secret("vessel-server:srv_01-ab", "server-token-123")
            .unwrap();
        assert_eq!(
            runtime
                .get_named_secret("vessel-server:srv_01-ab")
                .unwrap()
                .as_deref(),
            Some("server-token-123")
        );
        runtime
            .remove_named_secret("vessel-server:srv_01-ab")
            .unwrap();
        assert_eq!(
            runtime.get_named_secret("vessel-server:srv_01-ab").unwrap(),
            None
        );
    }
}
