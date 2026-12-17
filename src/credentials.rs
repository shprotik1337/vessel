use anyhow::Result;

use crate::secrets::{SecretKey, SecretStore};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CredentialKind {
    SoundCloudClientId,
    SoundCloudOAuthToken,
    YandexToken,
    DeezerArl,
    SpotifySpDc,
    SpotifyOAuthRefreshToken,
    YouTubeCookie,
    YouTubeOAuthRefresh,
}

impl CredentialKind {
    pub const ALL: [Self; 8] = [
        Self::SoundCloudClientId,
        Self::SoundCloudOAuthToken,
        Self::YandexToken,
        Self::DeezerArl,
        Self::SpotifySpDc,
        Self::SpotifyOAuthRefreshToken,
        Self::YouTubeCookie,
        Self::YouTubeOAuthRefresh,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::SoundCloudClientId => "SoundCloud client_id",
            Self::SoundCloudOAuthToken => "SoundCloud OAuth токен",
            Self::YandexToken => "Yandex OAuth токен",
            Self::DeezerArl => "Deezer ARL cookie",
            Self::SpotifySpDc => "Spotify sp_dc",
            Self::SpotifyOAuthRefreshToken => "Spotify OAuth refresh_token",
            Self::YouTubeCookie => "YouTube cookie",
            Self::YouTubeOAuthRefresh => "YouTube OAuth refresh_token",
        }
    }

    pub const fn secret_key(self) -> SecretKey {
        match self {
            Self::SoundCloudClientId => SecretKey::SoundCloudClientIdOverride,
            Self::SoundCloudOAuthToken => SecretKey::SoundCloudOAuthToken,
            Self::YandexToken => SecretKey::YandexToken,
            Self::DeezerArl => SecretKey::DeezerArl,
            Self::SpotifySpDc => SecretKey::SpotifySpDc,
            Self::SpotifyOAuthRefreshToken => SecretKey::SpotifyOAuthRefreshToken,
            Self::YouTubeCookie => SecretKey::YouTubeCookie,
            Self::YouTubeOAuthRefresh => SecretKey::YouTubeOAuthRefresh,
        }
    }

    pub const fn hint(self) -> &'static str {
        match self {
            Self::SoundCloudClientId => {
                "После входа ключ приходит сам, здесь можно вставить собственный client_id"
            }
            Self::SoundCloudOAuthToken => {
                "Получается автоматически при входе в аккаунт через браузер"
            }
            Self::YandexToken => {
                "Вставь OAuth из расширения yandex-music-token, токен останется только локально"
            }
            Self::DeezerArl => {
                "Вставь значение cookie arl или строку arl=...; cookie останется только локально"
            }
            Self::SpotifySpDc => {
                "Вставь значение cookie sp_dc из браузера; токен останется только локально"
            }
            Self::SpotifyOAuthRefreshToken => "Получается автоматически при входе через браузер",
            Self::YouTubeCookie => {
                "Вставь cookie из браузера (SID, SSID, HSID, LOGIN_INFO и др.); даёт полные треки"
            }
            Self::YouTubeOAuthRefresh => "Получается автоматически при входе через браузер",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CredentialState {
    pub soundcloud: bool,
    pub yandex: bool,
    pub deezer: bool,
    pub spotify: bool,
    pub youtube: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CredentialEditor {
    pub kind: CredentialKind,
    pub value: String,
    pub saving: bool,
}

impl CredentialEditor {
    pub fn new(kind: CredentialKind) -> Self {
        Self {
            kind,
            value: String::new(),
            saving: false,
        }
    }

    pub fn input(&mut self, value: char) {
        if !self.saving && !value.is_control() && self.value.chars().count() < 512 {
            self.value.push(value);
        }
    }

    pub fn backspace(&mut self) {
        if !self.saving {
            self.value.pop();
        }
    }
}

impl CredentialState {
    pub fn load(secrets: &SecretStore) -> Result<Self> {
        Ok(Self {
            soundcloud: has_value(secrets, SecretKey::SoundCloudClientIdOverride)?
                || has_value(secrets, SecretKey::SoundCloudOAuthToken)?,
            yandex: has_value(secrets, SecretKey::YandexToken)?,
            deezer: has_value(secrets, SecretKey::DeezerArl)?,
            spotify: has_value(secrets, SecretKey::SpotifySpDc)?,
            youtube: has_value(secrets, SecretKey::YouTubeCookie)?
                || has_value(secrets, SecretKey::YouTubeOAuthRefresh)?,
        })
    }

    pub const fn is_configured(self, kind: CredentialKind) -> bool {
        match kind {
            CredentialKind::SoundCloudClientId | CredentialKind::SoundCloudOAuthToken => {
                self.soundcloud
            }
            CredentialKind::YandexToken => self.yandex,
            CredentialKind::DeezerArl => self.deezer,
            CredentialKind::SpotifySpDc | CredentialKind::SpotifyOAuthRefreshToken => self.spotify,
            CredentialKind::YouTubeCookie | CredentialKind::YouTubeOAuthRefresh => self.youtube,
        }
    }

    pub fn set_configured(&mut self, kind: CredentialKind, configured: bool) {
        match kind {
            CredentialKind::SoundCloudClientId | CredentialKind::SoundCloudOAuthToken => {
                self.soundcloud = configured;
            }
            CredentialKind::YandexToken => self.yandex = configured,
            CredentialKind::DeezerArl => self.deezer = configured,
            CredentialKind::SpotifySpDc | CredentialKind::SpotifyOAuthRefreshToken => {
                self.spotify = configured
            }
            CredentialKind::YouTubeCookie | CredentialKind::YouTubeOAuthRefresh => {
                self.youtube = configured
            }
        }
    }
}

fn has_value(secrets: &SecretStore, key: SecretKey) -> Result<bool> {
    Ok(secrets
        .get(key)?
        .is_some_and(|value| !value.trim().is_empty()))
}

pub(crate) fn load_secret(
    secrets: &SecretStore,
    key: SecretKey,
    notices: &mut Vec<String>,
) -> Option<String> {
    match secrets.get(key) {
        Ok(value) => value,
        Err(error) => {
            notices.push(format!("Не удалось прочитать локальный ключ: {error}"));
            None
        }
    }
}

/// Собирает учётные данные пользователя из SecretStore клиента — их клиент
/// передаёт Vessel Server заголовком, чтобы сервер работал под аккаунтом
/// пользователя, а не под своими сохранёнными аккаунтами.
/// Чисто локальные refresh-токены Spotify никогда не передаются на удалённый сервер.
pub fn collect_credentials(secrets: &SecretStore) -> crate::protocol::UserCredentials {
    crate::protocol::UserCredentials {
        soundcloud_client_id: load_secret(
            secrets,
            SecretKey::SoundCloudClientIdOverride,
            &mut Vec::new(),
        )
        .filter(|value| !value.trim().is_empty()),
        soundcloud_oauth_token: load_secret(
            secrets,
            SecretKey::SoundCloudOAuthToken,
            &mut Vec::new(),
        )
        .filter(|value| !value.trim().is_empty()),
        yandex_token: load_secret(secrets, SecretKey::YandexToken, &mut Vec::new())
            .filter(|value| !value.trim().is_empty()),
        deezer_arl: load_secret(secrets, SecretKey::DeezerArl, &mut Vec::new())
            .filter(|value| !value.trim().is_empty()),
        spotify_sp_dc: load_secret(secrets, SecretKey::SpotifySpDc, &mut Vec::new())
            .filter(|value| !value.trim().is_empty()),
        spotify_oauth_refresh: None,
        youtube_cookie: load_secret(secrets, SecretKey::YouTubeCookie, &mut Vec::new())
            .filter(|value| !value.trim().is_empty()),
        youtube_oauth_refresh: load_secret(
            secrets,
            SecretKey::YouTubeOAuthRefresh,
            &mut Vec::new(),
        )
        .filter(|value| !value.trim().is_empty()),
        vk_token: None,
    }
}

/// Собирает учётные данные с учётом целевого URL сервера:
/// высокочувствительные локальные секреты (`youtube_cookie`, `youtube_oauth_refresh`)
/// передаются ТОЛЬКО на скомпилированный официальный сервер (`is_official_server_url`),
/// и никогда не утекают на произвольные/dev URL из `config.toml`.
pub fn collect_credentials_for_target(
    secrets: &SecretStore,
    target_base: &str,
) -> crate::protocol::UserCredentials {
    let mut creds = collect_credentials(secrets);
    if !crate::config::is_official_server_url(target_base) {
        creds.youtube_cookie = None;
        creds.youtube_oauth_refresh = None;
        creds.spotify_oauth_refresh = None;
    }
    creds
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_only_marks_non_empty_secrets_as_ready() {
        let temp = tempfile::tempdir().unwrap();
        let secrets = SecretStore::file_only(temp.path().join("secrets.json"));
        secrets
            .set(SecretKey::SoundCloudClientIdOverride, "client-id")
            .unwrap();

        let state = CredentialState::load(&secrets).unwrap();

        assert!(state.soundcloud);
        assert!(!state.yandex);
    }

    #[test]
    fn state_ignores_orphan_refresh_and_legacy_client_id() {
        let temp = tempfile::tempdir().unwrap();
        let secrets = SecretStore::file_only(temp.path().join("secrets.json"));
        secrets
            .set(SecretKey::SpotifyOAuthRefreshToken, "orphan-refresh")
            .unwrap();
        secrets
            .set(SecretKey::SoundCloudClientId, "passive-client-id")
            .unwrap();

        let state = CredentialState::load(&secrets).unwrap();

        assert!(!state.spotify);
        assert!(!state.soundcloud);
    }

    #[test]
    fn editor_hides_from_control_characters_and_runaway_paste() {
        let mut editor = CredentialEditor::new(CredentialKind::YandexToken);
        editor.input('\n');
        for _ in 0..600 {
            editor.input('x');
        }

        assert_eq!(editor.value.len(), 512);
        editor.backspace();
        assert_eq!(editor.value.len(), 511);
    }
}
