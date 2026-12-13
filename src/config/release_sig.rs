/// Публичный Ed25519-ключ подписи официальных релизов (`SHA256SUMS.txt.sig`).
/// Приватный ключ хранится только в GitHub Actions Secrets (`VESSEL_RELEASE_SIGNING_KEY`).
pub const RELEASE_SIGNING_PUBLIC_KEY_HEX: &str =
    match option_env!("VESSEL_RELEASE_SIGNING_PUBLIC_KEY") {
        Some(pk) => pk,
        None => "2be325520c38f904770c87ca0cb5fefbb33fa789bf9fd4449e3920bb3c4990c3",
    };

/// Проверяет SHA-256 файла по ожидаемому hex-дайджесту (защита от подмены встроенных бинарников, например ffmpeg.exe).
pub fn verify_file_sha256(path: &std::path::Path, expected_hex: &str) -> bool {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buf[..n]),
            Err(_) => return false,
        }
    }
    let actual = hex::encode(hasher.finalize());
    actual.eq_ignore_ascii_case(expected_hex.trim())
}

/// Проверяет Ed25519-подпись манифеста релиза (`SHA256SUMS.txt` + `SHA256SUMS.txt.sig`).
pub fn verify_release_manifest_signature(manifest: &[u8], signature_hex: &str) -> bool {
    verify_ed25519_with_hex_key(RELEASE_SIGNING_PUBLIC_KEY_HEX, manifest, signature_hex)
}

pub fn verify_ed25519_with_hex_key(
    public_key_hex: &str,
    message: &[u8],
    signature_hex: &str,
) -> bool {
    use ed25519_dalek::{Signature, Verifier, VerifyingKey};
    let Ok(pk_vec) = hex::decode(public_key_hex.trim()) else {
        return false;
    };
    let Ok(pk_arr): Result<[u8; 32], _> = pk_vec.try_into() else {
        return false;
    };
    let Ok(sig_vec) = hex::decode(signature_hex.trim()) else {
        return false;
    };
    let Ok(sig_arr): Result<[u8; 64], _> = sig_vec.try_into() else {
        return false;
    };
    let Ok(vk) = VerifyingKey::from_bytes(&pk_arr) else {
        return false;
    };
    let sig = Signature::from_bytes(&sig_arr);
    vk.verify(message, &sig).is_ok()
}
