use anyhow::{Context, Result, bail};
use yandex_music::YandexMusicClient;

pub(super) fn build_client(token: &str) -> Result<YandexMusicClient> {
    let token = normalizovat_token(token);
    if token.is_empty() {
        bail!("нужен OAuth-токен Yandex Music")
    }
    YandexMusicClient::builder(token)
        .build()
        .context("не удалось создать клиент Yandex Music")
}

pub fn extract_oauth_token(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some((_, after)) = trimmed.split_once("access_token=") {
        let token = after.split('&').next().unwrap_or(after).trim();
        if !token.is_empty() {
            return token;
        }
    }
    trimmed
        .strip_prefix("OAuth ")
        .or_else(|| trimmed.strip_prefix("oauth "))
        .unwrap_or(trimmed)
        .trim()
}

pub(super) fn normalizovat_token(raw: &str) -> &str {
    extract_oauth_token(raw)
}

#[cfg(test)]
mod tests {
    use super::normalizovat_token;

    #[test]
    fn oauth_prefix_is_not_stored_twice() {
        assert_eq!(normalizovat_token(" OAuth token-value "), "token-value");
        assert_eq!(normalizovat_token("token-value"), "token-value");
        assert_eq!(
            normalizovat_token("https://music.yandex.ru/#access_token=y0_abc123&token_type=bearer&expires_in=31536000"),
            "y0_abc123"
        );
    }
}
