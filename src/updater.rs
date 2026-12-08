//! Безопасный (fail-closed) механизм проверки и загрузки обновлений Vessel.
//!
//! Гарантии безопасности:
//! 1. Разрешены только HTTPS-адреса официального репозитория `shprotik1337/vessel`
//!    (и редиректы строго на CDN GitHub `*.githubusercontent.com` / `github.com`).
//! 2. Проверка Ed25519 (`SHA256SUMS.txt` + `SHA256SUMS.txt.sig`) работает **fail-closed**:
//!    отсутствие манифеста, подписи, несовпадение подписи, отсутствие файла установщика
//!    в манифесте или несовпадение версии с тегом релиза жестко блокируют обновление.
//! 3. Скачанный `.exe` пишется в изолированный временный каталог, на лету хешируется SHA-256,
//!    проверяется на совпадение с подписанным хешем и заголовок PE (`MZ`) до переименования и запуска.

use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use url::Url;

pub const GITHUB_REPO: &str = "shprotik1337/vessel";
const GITHUB_API_LATEST: &str = "https://api.github.com/repos/shprotik1337/vessel/releases/latest";
const RELEASE_HTML_PATH_PREFIX: &str = "/shprotik1337/vessel/releases/";
const RELEASE_DOWNLOAD_PATH_PREFIX: &str = "/shprotik1337/vessel/releases/download/";
const MAX_RELEASE_JSON_BYTES: usize = 512 * 1024;
const MAX_MANIFEST_BYTES: usize = 64 * 1024;
const MAX_SIGNATURE_BYTES: usize = 4 * 1024;
const MAX_INSTALLER_BYTES: u64 = 250 * 1024 * 1024;
const MAX_REDIRECTS: usize = 5;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VerifiedUpdateInfo {
    pub has_update: bool,
    pub current_version: String,
    pub latest_version: String,
    pub release_name: String,
    pub release_notes: String,
    pub release_url: String,
    pub published_at: String,
    pub download_url: String,
    pub installer_name: String,
    pub installer_size: u64,
    pub signature_verified: bool,
    pub installer_sha256: String,
}

#[derive(Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    name: Option<String>,
    body: Option<String>,
    html_url: String,
    published_at: Option<String>,
    draft: Option<bool>,
    prerelease: Option<bool>,
    assets: Vec<GitHubAsset>,
}

/// Строго разбирает 3-компонентную версию `MAJOR.MINOR.PATCH` (опционально с префиксом `v`/`V`).
/// Отклоняет одиночные сегменты вроде `v64`, суффиксы, нечисловые символы и ведущие `+`.
pub fn parse_semver(ver: &str) -> Option<(u64, u64, u64)> {
    let trimmed = ver.trim();
    let body = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let mut parts = body.split('.');
    let major_s = parts.next()?;
    let minor_s = parts.next()?;
    let patch_s = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    let parse_part = |s: &str| -> Option<u64> {
        if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        s.parse::<u64>().ok()
    };
    Some((parse_part(major_s)?, parse_part(minor_s)?, parse_part(patch_s)?))
}

pub fn normalize_version(ver: &str) -> String {
    match parse_semver(ver) {
        Some((major, minor, patch)) => format!("{major}.{minor}.{patch}"),
        None => String::new(),
    }
}

pub fn compare_semver(a: &str, b: &str) -> i32 {
    let (Some(pa), Some(pb)) = (parse_semver(a), parse_semver(b)) else {
        return -1;
    };
    match pa.cmp(&pb) {
        std::cmp::Ordering::Greater => 1,
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
    }
}

pub fn is_safe_installer_filename(name: &str) -> bool {
    if name.is_empty()
        || name != name.trim()
        || name.len() > 128
        || name.ends_with('.')
        || name.chars().any(|c| c.is_control())
    {
        return false;
    }
    name.to_ascii_lowercase().ends_with(".exe")
        && !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|', '\0'])
        && !name.contains("..")
        && !crate::provider::download::is_windows_reserved_device_name(name)
}

fn is_allowed_github_repo_url(raw: &str, required_path_prefix: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains("..") || trimmed.contains('\\') {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("%2e") || lower.contains("%5c") {
        return false;
    }
    let Ok(parsed) = Url::parse(trimmed) else {
        return false;
    };
    if parsed.scheme() != "https"
        || parsed.host_str() != Some("github.com")
        || parsed.port().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return false;
    }
    if parsed
        .path_segments()
        .is_none_or(|mut segs| segs.any(|s| s == ".." || s.contains("..")))
    {
        return false;
    }
    parsed.path().starts_with(required_path_prefix)
}

pub fn is_allowed_release_page_url(raw: &str) -> bool {
    is_allowed_github_repo_url(raw, RELEASE_HTML_PATH_PREFIX)
}

pub fn is_allowed_release_asset_url(raw: &str) -> bool {
    is_allowed_github_repo_url(raw, RELEASE_DOWNLOAD_PATH_PREFIX)
}

fn is_allowed_github_redirect_url(url: &Url) -> bool {
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let h = host.to_ascii_lowercase();
    h == "github.com"
        || h == "objects.githubusercontent.com"
        || h == "release-assets.githubusercontent.com"
        || h.ends_with(".githubusercontent.com")
}

fn build_no_redirect_client(timeout: Duration) -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .dns_resolver(std::sync::Arc::new(
            crate::config::PublicOnlyDnsResolver::strict(),
        ))
        .connect_timeout(Duration::from_secs(12))
        .timeout(timeout)
        .user_agent(format!("Vessel-Desktop-Updater/{}", crate::APP_VERSION))
        .build()
        .context("не удалось инициализировать HTTPS-клиент обновлений")
}

async fn get_following_github_redirects(
    client: &reqwest::Client,
    initial_url: &str,
) -> Result<reqwest::Response> {
    let mut current = Url::parse(initial_url).context("некорректный URL релиза")?;
    ensure!(
        is_allowed_github_redirect_url(&current),
        "недопустимый домен загрузки обновления"
    );

    for _ in 0..=MAX_REDIRECTS {
        let resp = client
            .get(current.clone())
            .send()
            .await
            .context("ошибка соединения с GitHub Releases")?;
        if resp.status().is_redirection() {
            let loc = resp
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .context("пустой заголовок редиректа GitHub")?;
            let next = current
                .join(loc)
                .context("некорректный адрес редиректа GitHub")?;
            ensure!(
                is_allowed_github_redirect_url(&next),
                "редирект обновления уводит на недоверенный хост"
            );
            current = next;
            continue;
        }
        return Ok(resp);
    }
    bail!("превышено число редиректов при обращении к GitHub Releases")
}

fn pick_windows_installer(assets: &[GitHubAsset]) -> Option<&GitHubAsset> {
    assets
        .iter()
        .find(|a| {
            let n = a.name.to_ascii_lowercase();
            n.ends_with("-setup.exe") && (n.contains("x64") || n.contains("x86_64"))
        })
        .or_else(|| {
            assets
                .iter()
                .find(|a| a.name.to_ascii_lowercase().ends_with("-setup.exe"))
        })
        .or_else(|| {
            assets
                .iter()
                .find(|a| a.name.to_ascii_lowercase().ends_with(".exe"))
        })
}

/// Парсит и криптографически проверяет манифест `SHA256SUMS.txt` и его подпись `SHA256SUMS.txt.sig`.
/// Возвращает ожидаемый 64-символьный hex SHA-256 для `installer_name`.
pub fn verify_manifest_and_extract_hash(
    manifest_bytes: &[u8],
    signature_hex: &str,
    expected_tag: &str,
    expected_version: &str,
    installer_name: &str,
) -> Result<String> {
    verify_manifest_with_key_and_extract_hash(
        crate::config::RELEASE_SIGNING_PUBLIC_KEY_HEX,
        manifest_bytes,
        signature_hex,
        expected_tag,
        expected_version,
        installer_name,
    )
}

fn verify_manifest_with_key_and_extract_hash(
    public_key_hex: &str,
    manifest_bytes: &[u8],
    signature_hex: &str,
    expected_tag: &str,
    expected_version: &str,
    installer_name: &str,
) -> Result<String> {
    ensure!(
        !manifest_bytes.is_empty() && manifest_bytes.len() <= MAX_MANIFEST_BYTES,
        "некорректный размер SHA256SUMS.txt"
    );
    ensure!(
        is_safe_installer_filename(installer_name),
        "недопустимое имя файла установщика"
    );
    let expected_tag_ver = parse_semver(expected_tag)
        .context("некорректный semver тега релиза")?;
    let expected_ver_tuple = parse_semver(expected_version)
        .context("некорректный semver ожидаемой версии релиза")?;
    ensure!(
        expected_tag_ver == expected_ver_tuple,
        "ожидаемый тег ({expected_tag}) не совпадает с версией ({expected_version})"
    );
    let sig_trimmed = signature_hex.trim();
    ensure!(
        sig_trimmed.len() == 128 && sig_trimmed.chars().all(|c| c.is_ascii_hexdigit()),
        "некорректный формат Ed25519-подписи релиза"
    );
    ensure!(
        crate::config::verify_ed25519_with_hex_key(public_key_hex, manifest_bytes, sig_trimmed),
        "Ed25519-подпись SHA256SUMS.txt не прошла проверку!"
    );

    let manifest_text =
        std::str::from_utf8(manifest_bytes).context("SHA256SUMS.txt содержит невалидный UTF-8")?;

    // Fail-closed: требуем обязательный подписанный заголовок `# vessel-release: vX.Y.Z`
    // (защита от replay старого манифеста и коллизий подстрок вроде `64` в `x64`).
    let mut saw_release_tag_comment = false;
    let mut matched_hash: Option<String> = None;

    for raw_line in manifest_text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(tag_val) = line.strip_prefix("# vessel-release:") {
            ensure!(
                !saw_release_tag_comment,
                "дублирующийся заголовок # vessel-release в SHA256SUMS.txt"
            );
            saw_release_tag_comment = true;
            let manifest_tag = tag_val.trim();
            let manifest_ver = parse_semver(manifest_tag).ok_or_else(|| {
                anyhow::anyhow!("некорректная версия в заголовке # vessel-release: {manifest_tag}")
            })?;
            ensure!(
                manifest_ver == expected_tag_ver,
                "версия в подписанном манифесте ({manifest_tag}) не совпадает с релизом ({expected_tag})"
            );
            continue;
        }
        if line.starts_with('#') {
            continue;
        }

        // Формат sha256sum: `<64-hex>  <filename>` или `<64-hex> *<filename>`
        let mut parts = line.splitn(2, char::is_whitespace);
        let Some(hash_part) = parts.next() else {
            continue;
        };
        let Some(rest) = parts.next() else {
            continue;
        };
        let file_part = rest.trim().trim_start_matches('*').trim();
        if hash_part.len() == 64
            && hash_part.chars().all(|c| c.is_ascii_hexdigit())
            && file_part == installer_name
        {
            matched_hash = Some(hash_part.to_ascii_lowercase());
        }
    }

    ensure!(
        saw_release_tag_comment,
        "в подписанном SHA256SUMS.txt отсутствует обязательный заголовок # vessel-release"
    );

    let sha256 = matched_hash.ok_or_else(|| {
        anyhow::anyhow!(
            "файл установщика «{installer_name}» отсутствует в подписанном SHA256SUMS.txt"
        )
    })?;

    Ok(sha256)
}

/// Fail-closed проверка наличия нового подписанного обновления на GitHub Releases.
pub async fn check_for_verified_update(current_version: &str) -> Result<Option<VerifiedUpdateInfo>> {
    let current_tuple = parse_semver(current_version)
        .context("некорректная текущая версия приложения")?;
    let clean_current = format!("{}.{}.{}", current_tuple.0, current_tuple.1, current_tuple.2);

    let client = build_no_redirect_client(Duration::from_secs(20))?;
    let resp = client
        .get(GITHUB_API_LATEST)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .await
        .context("не удалось запросить последний релиз с GitHub API")?;

    if !resp.status().is_success() {
        bail!("GitHub Releases API вернул статус {}", resp.status());
    }

    let release_bytes = crate::provider::download::read_response_bytes_capped(
        resp,
        MAX_RELEASE_JSON_BYTES,
    )
    .await
    .context("ответ GitHub Releases API превышает допустимый размер или повреждён")?;
    let data: GitHubRelease = serde_json::from_slice(&release_bytes)
        .context("некорректный JSON ответа GitHub Releases")?;

    if data.draft.unwrap_or(false) || data.prerelease.unwrap_or(false) {
        return Ok(None);
    }

    let latest_tuple = parse_semver(&data.tag_name)
        .ok_or_else(|| anyhow::anyhow!("некорректный тег версии в GitHub Release: {}", data.tag_name))?;
    let latest_version = format!("{}.{}.{}", latest_tuple.0, latest_tuple.1, latest_tuple.2);

    let has_update = latest_tuple > current_tuple;
    if !has_update {
        return Ok(Some(VerifiedUpdateInfo {
            has_update: false,
            current_version: clean_current,
            latest_version: latest_version.clone(),
            release_name: data
                .name
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("Vessel {latest_version}")),
            release_notes: data.body.unwrap_or_default(),
            release_url: if is_allowed_release_page_url(&data.html_url) {
                data.html_url
            } else {
                format!("https://github.com/{GITHUB_REPO}/releases")
            },
            published_at: data.published_at.unwrap_or_default(),
            download_url: String::new(),
            installer_name: String::new(),
            installer_size: 0,
            signature_verified: false,
            installer_sha256: String::new(),
        }));
    }

    ensure!(
        is_allowed_release_page_url(&data.html_url),
        "недоверенный html_url релиза"
    );

    let installer = pick_windows_installer(&data.assets)
        .context("в релизе отсутствует Windows-установщик (.exe) — обновление отклонено")?;
    ensure!(
        is_safe_installer_filename(&installer.name),
        "небезопасное имя файла установщика"
    );
    ensure!(
        is_allowed_release_asset_url(&installer.browser_download_url),
        "недоверенный URL загрузки установщика"
    );
    ensure!(
        installer.size > 1024 && installer.size <= MAX_INSTALLER_BYTES,
        "недопустимый размер установщика"
    );

    // FAIL-CLOSED: требуем обязательного наличия SHA256SUMS.txt и SHA256SUMS.txt.sig
    let sums_asset = data
        .assets
        .iter()
        .find(|a| a.name == "SHA256SUMS.txt")
        .context("в релизе отсутствует SHA256SUMS.txt — неподписанное обновление заблокировано")?;
    let sig_asset = data
        .assets
        .iter()
        .find(|a| a.name == "SHA256SUMS.txt.sig")
        .context("в релизе отсутствует SHA256SUMS.txt.sig — неподписанное обновление заблокировано")?;

    ensure!(
        is_allowed_release_asset_url(&sums_asset.browser_download_url)
            && is_allowed_release_asset_url(&sig_asset.browser_download_url),
        "недоверенный URL манифеста подписи"
    );

    let sums_resp = get_following_github_redirects(&client, &sums_asset.browser_download_url).await?;
    ensure!(
        sums_resp.status().is_success(),
        "не удалось загрузить SHA256SUMS.txt ({})",
        sums_resp.status()
    );
    let manifest_bytes = crate::provider::download::read_response_bytes_capped(
        sums_resp,
        MAX_MANIFEST_BYTES,
    )
    .await
    .context("SHA256SUMS.txt превышает допустимый размер или повреждён")?;

    let sig_resp = get_following_github_redirects(&client, &sig_asset.browser_download_url).await?;
    ensure!(
        sig_resp.status().is_success(),
        "не удалось загрузить SHA256SUMS.txt.sig ({})",
        sig_resp.status()
    );
    let sig_bytes = crate::provider::download::read_response_bytes_capped(
        sig_resp,
        MAX_SIGNATURE_BYTES,
    )
    .await
    .context("SHA256SUMS.txt.sig превышает допустимый размер или повреждён")?;
    let sig_text = std::str::from_utf8(&sig_bytes).context("некорректная кодировка .sig")?;

    let installer_sha256 = verify_manifest_and_extract_hash(
        &manifest_bytes,
        sig_text,
        &data.tag_name,
        &latest_version,
        &installer.name,
    )?;

    Ok(Some(VerifiedUpdateInfo {
        has_update: true,
        current_version: clean_current,
        latest_version: latest_version.clone(),
        release_name: data
            .name
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("Vessel {latest_version}")),
        release_notes: data.body.unwrap_or_default(),
        release_url: data.html_url,
        published_at: data.published_at.unwrap_or_default(),
        download_url: installer.browser_download_url.clone(),
        installer_name: installer.name.clone(),
        installer_size: installer.size,
        signature_verified: true,
        installer_sha256,
    }))
}

fn feed_head_magic(head_magic: &mut [u8; 2], head_filled: &mut usize, chunk: &[u8]) {
    if *head_filled < 2 {
        let take = (2 - *head_filled).min(chunk.len());
        head_magic[*head_filled..*head_filled + take].copy_from_slice(&chunk[..take]);
        *head_filled += take;
    }
}

/// Скачивает установщик во временный изолированный каталог, проверяет SHA-256 и PE-заголовок (`MZ`).
/// При любом несовпадении немедленно удаляет временные файлы и возвращает ошибку.
pub async fn download_verified_installer<F>(
    download_url: &str,
    installer_name: &str,
    expected_sha256: &str,
    mut on_progress: F,
) -> Result<PathBuf>
where
    F: FnMut(u64, Option<u64>),
{
    ensure!(
        is_allowed_release_asset_url(download_url),
        "недоверенный URL установщика"
    );
    ensure!(
        is_safe_installer_filename(installer_name),
        "недопустимое имя файла установщика"
    );
    let expected = expected_sha256.trim().to_ascii_lowercase();
    ensure!(
        expected.len() == 64 && expected.chars().all(|c| c.is_ascii_hexdigit()),
        "некорректный ожидаемый SHA-256 установщика"
    );

    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .dns_resolver(std::sync::Arc::new(
            crate::config::PublicOnlyDnsResolver::strict(),
        ))
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(30))
        .user_agent(format!("Vessel-Desktop-Updater/{}", crate::APP_VERSION))
        .build()
        .context("не удалось создать HTTPS-клиент загрузки")?;

    let mut resp = get_following_github_redirects(&client, download_url).await?;
    ensure!(
        resp.status().is_success(),
        "сервер загрузки вернул HTTP {}",
        resp.status()
    );

    let total_opt = resp.content_length();
    if let Some(total) = total_opt {
        ensure!(
            total > 1024 && total <= MAX_INSTALLER_BYTES,
            "недопустимый размер загружаемого файла ({total} байт)"
        );
    }

    let staging_dir = std::env::temp_dir().join(format!(
        "vessel-update-{}",
        uuid::Uuid::new_v4().simple()
    ));
    tokio::fs::create_dir_all(&staging_dir)
        .await
        .context("не удалось создать временную папку обновления")?;

    let part_path = staging_dir.join(format!("{installer_name}.part"));
    let final_path = staging_dir.join(installer_name);

    let download_res: Result<()> = async {
        use tokio::io::AsyncWriteExt;
        let mut file = tokio::fs::File::create(&part_path)
            .await
            .context("не удалось создать временный файл установщика")?;
        let mut hasher = Sha256::new();
        let mut downloaded: u64 = 0;
        let mut head_magic = [0u8; 2];
        let mut head_filled = 0usize;

        on_progress(0, total_opt);

        while let Some(chunk) = resp
            .chunk()
            .await
            .context("обрыв соединения при скачивании обновления")?
        {
            if chunk.is_empty() {
                continue;
            }
            downloaded = downloaded
                .checked_add(chunk.len() as u64)
                .context("переполнение счётчика загрузки")?;
            ensure!(
                downloaded <= MAX_INSTALLER_BYTES,
                "превышен максимальный размер установщика"
            );

            feed_head_magic(&mut head_magic, &mut head_filled, &chunk);

            hasher.update(&chunk);
            file.write_all(&chunk)
                .await
                .context("ошибка записи файла обновления на диск")?;
            on_progress(downloaded, total_opt);
        }

        file.flush().await.context("ошибка сброса буфера файла")?;
        file.sync_all()
            .await
            .context("ошибка синхронизации файла на диске")?;
        drop(file);

        ensure!(
            downloaded > 1024 && head_filled == 2 && &head_magic == b"MZ",
            "скачанный файл не является корректным исполняемым файлом Windows (PE)"
        );

        let actual_hex = hex::encode(hasher.finalize());
        ensure!(
            actual_hex.eq_ignore_ascii_case(&expected),
            "контрольная сумма SHA-256 скачанного файла ({actual_hex}) НЕ совпадает с подписанным манифестом ({expected})!"
        );

        tokio::fs::rename(&part_path, &final_path)
            .await
            .context("не удалось финализировать проверенный файл установщика")?;
        Ok(())
    }
    .await;

    if let Err(err) = download_res {
        let _ = tokio::fs::remove_dir_all(&staging_dir).await;
        return Err(err);
    }

    Ok(final_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    #[test]
    fn semver_and_url_checks_work() {
        assert_eq!(compare_semver("1.8.2", "1.8.1"), 1);
        assert_eq!(compare_semver("v1.8.1", "1.8.1"), 0);
        assert_eq!(compare_semver("1.8.0", "1.8.1"), -1);
        assert!(is_allowed_release_asset_url(
            "https://github.com/shprotik1337/vessel/releases/download/v1.8.2/Vessel_1.8.2_x64-setup.exe"
        ));
        assert!(!is_allowed_release_asset_url(
            "https://evil.example/shprotik1337/vessel/releases/download/v1.8.2/Vessel.exe"
        ));
        assert!(!is_allowed_release_asset_url(
            "https://github.com/shprotik1337/vessel/releases/download/../../../evil/repo/releases/download/v1/malware.exe"
        ));
        assert!(!is_allowed_release_page_url(
            "https://github.com/shprotik1337/vessel/releases/../../evil/repo"
        ));
        assert!(!is_allowed_release_asset_url(
            "https://github.com:8443/shprotik1337/vessel/releases/download/v1.8.2/Vessel.exe"
        ));
        assert!(!is_allowed_release_asset_url(
            "https://github.com/shprotik1337/vessel/releases/download/v1.8.2/%2e%2e/Vessel.exe"
        ));
        assert!(!is_safe_installer_filename("..\\Vessel.exe"));
        assert!(is_safe_installer_filename("Vessel_1.8.2_x64-setup.exe"));
    }

    #[test]
    fn manifest_verification_rejects_unlisted_or_wrong_version() {
        let sk = SigningKey::from_bytes(&[7u8; 32]);
        let pk_hex = hex::encode(sk.verifying_key().to_bytes());
        let manifest = b"# vessel-release: v1.8.2\n0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  Vessel_1.8.2_x64-setup.exe\n";
        let sig_hex = hex::encode(sk.sign(manifest).to_bytes());
        assert!(crate::config::verify_ed25519_with_hex_key(
            &pk_hex, manifest, &sig_hex
        ));

        let extracted = verify_manifest_with_key_and_extract_hash(
            &pk_hex,
            manifest,
            &sig_hex,
            "v1.8.2",
            "1.8.2",
            "Vessel_1.8.2_x64-setup.exe",
        )
        .unwrap();
        assert_eq!(
            extracted,
            "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
        );

        // H6: v64 downgrade / rollback attack rejected at semver & manifest layers
        assert_eq!(parse_semver("v64"), None);
        assert_eq!(normalize_version("v64"), "");
        assert!(compare_semver("v64", "1.8.2") < 0);
        assert!(compare_semver("64", "1.8.2") < 0);
        assert!(compare_semver("v1.8", "1.8.2") < 0);
        assert!(compare_semver("v1.8.2.1", "1.8.2") < 0);
        assert!(compare_semver("v+1.8.3", "1.8.2") < 0);

        // H6: manifest without `# vessel-release:` fails closed even if filename contains `64` in `x64`
        let manifest_no_header = b"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  Vessel_1.8.2_x64-setup.exe\n";
        let sig_no_header = hex::encode(sk.sign(manifest_no_header).to_bytes());
        assert!(
            verify_manifest_with_key_and_extract_hash(
                &pk_hex,
                manifest_no_header,
                &sig_no_header,
                "v64",
                "64",
                "Vessel_1.8.2_x64-setup.exe",
            )
            .is_err()
        );
        assert!(
            verify_manifest_with_key_and_extract_hash(
                &pk_hex,
                manifest_no_header,
                &sig_no_header,
                "v1.8.2",
                "1.8.2",
                "Vessel_1.8.2_x64-setup.exe",
            )
            .is_err()
        );

        // H6: redirect port & unsafe installer filenames
        assert!(!is_allowed_github_redirect_url(
            &Url::parse("https://objects.githubusercontent.com:8443/asset.exe").unwrap()
        ));
        assert!(is_allowed_github_redirect_url(
            &Url::parse("https://objects.githubusercontent.com/asset.exe").unwrap()
        ));
        assert!(!is_safe_installer_filename(" Vessel_1.8.2_x64-setup.exe"));
        assert!(!is_safe_installer_filename("Vessel_1.8.2_x64-setup.exe "));
        assert!(!is_safe_installer_filename("CON.exe"));
        assert!(!is_safe_installer_filename("nul.exe"));
        assert!(!is_safe_installer_filename("COM1.exe"));
        assert!(!is_safe_installer_filename("LPT9.exe"));
        assert!(!is_safe_installer_filename("Vessel\n.exe"));
    }

    #[test]
    fn head_magic_handles_one_byte_chunk_boundaries() {
        let mut head_magic = [0u8; 2];
        let mut head_filled = 0usize;
        feed_head_magic(&mut head_magic, &mut head_filled, b"M");
        assert_eq!(head_filled, 1);
        feed_head_magic(&mut head_magic, &mut head_filled, b"Z\x90\x00");
        assert_eq!(head_filled, 2);
        assert_eq!(&head_magic, b"MZ");
        // Subsequent chunks must not corrupt magic
        feed_head_magic(&mut head_magic, &mut head_filled, b"XX");
        assert_eq!(head_filled, 2);
        assert_eq!(&head_magic, b"MZ");
    }
}
