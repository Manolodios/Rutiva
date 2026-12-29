//! Authenticated application-level encryption at rest (AES-256-GCM).
//!
//! Each tenant (`company_id`) and data purpose (`"pod"`, `"route_notes"`,
//! `"rejection_notes"`, etc.) uses a distinct 256-bit subkey derived from
//! `DATA_ENCRYPTION_KEY` (falling back to `SECRET_KEY` when unset) and binds
//! `company_id + purpose` as Additional Authenticated Data (AAD).
//!
//! Ciphertexts carry an explicit versioned header/prefix so legacy plaintext
//! records already stored in PostgreSQL/SQLite remain readable transparently
//! while all newly written data is encrypted and authenticated.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rand::RngCore;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::core::config::Settings;

/// Binary envelope prefix for encrypted blobs (`pod_files.data`):
/// `RTVE` + version byte `0x01`, followed by 12-byte nonce + ciphertext + 16-byte GCM tag.
const BINARY_MAGIC: &[u8; 5] = b"RTVE\x01";
const NONCE_LEN: usize = 12;

/// Text prefix for encrypted string columns (`routes.notes`, `delivery_logs.rejection_notes`).
const TEXT_PREFIX: &str = "enc:v1:";

#[derive(Debug, thiserror::Error)]
pub enum CryptoError {
    #[error("No se pudo cifrar el dato.")]
    EncryptFailed,
    #[error("No se pudo descifrar o autenticar el dato.")]
    DecryptFailed,
}

fn master_key(settings: &Settings) -> [u8; 32] {
    let mut hasher = Sha256::new();
    let configured = settings.data_encryption_key.trim();
    if !configured.is_empty() {
        hasher.update(b"rutiva:master:v1:");
        hasher.update(configured.as_bytes());
    } else {
        hasher.update(b"rutiva:master-fallback:v1:");
        hasher.update(settings.secret_key.as_bytes());
    }
    hasher.finalize().into()
}

fn tenant_cipher(settings: &Settings, company_id: Uuid, purpose: &str) -> (Aes256Gcm, String) {
    let master = master_key(settings);
    let mut hasher = Sha256::new();
    hasher.update(b"rutiva:subkey:v1:");
    hasher.update(master);
    hasher.update(company_id.as_bytes());
    hasher.update(b":");
    hasher.update(purpose.as_bytes());
    let subkey: [u8; 32] = hasher.finalize().into();

    let cipher = Aes256Gcm::new_from_slice(&subkey).expect("32-byte AES-256 key");
    let aad = format!("rutiva:v1:{company_id}:{purpose}");
    (cipher, aad)
}

/// Encrypt arbitrary binary data (e.g., PoD photos and signatures) with AES-256-GCM.
pub fn encrypt_bytes(
    settings: &Settings,
    company_id: Uuid,
    purpose: &str,
    plaintext: &[u8],
) -> Result<Vec<u8>, CryptoError> {
    let (cipher, aad) = tenant_cipher(settings, company_id, purpose);
    let mut nonce_bytes = [0u8; NONCE_LEN];
    rand::rng().fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);

    let ciphertext = cipher
        .encrypt(
            nonce,
            Payload {
                msg: plaintext,
                aad: aad.as_bytes(),
            },
        )
        .map_err(|_| CryptoError::EncryptFailed)?;

    let mut out = Vec::with_capacity(BINARY_MAGIC.len() + NONCE_LEN + ciphertext.len());
    out.extend_from_slice(BINARY_MAGIC);
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

/// Decrypt binary data if it carries the `RTVE\x01` envelope; otherwise return legacy bytes as-is.
pub fn decrypt_bytes(
    settings: &Settings,
    company_id: Uuid,
    purpose: &str,
    stored: &[u8],
) -> Result<Vec<u8>, CryptoError> {
    if !stored.starts_with(BINARY_MAGIC) {
        return Ok(stored.to_vec());
    }
    if stored.len() <= BINARY_MAGIC.len() + NONCE_LEN {
        return Err(CryptoError::DecryptFailed);
    }
    let (cipher, aad) = tenant_cipher(settings, company_id, purpose);
    let nonce_start = BINARY_MAGIC.len();
    let ct_start = nonce_start + NONCE_LEN;
    let nonce = Nonce::from_slice(&stored[nonce_start..ct_start]);
    let ciphertext = &stored[ct_start..];

    cipher
        .decrypt(
            nonce,
            Payload {
                msg: ciphertext,
                aad: aad.as_bytes(),
            },
        )
        .map_err(|_| CryptoError::DecryptFailed)
}

/// Encrypt a UTF-8 string into `"enc:v1:<base64url(nonce || ciphertext || tag)>"`.
pub fn encrypt_text(
    settings: &Settings,
    company_id: Uuid,
    purpose: &str,
    plaintext: &str,
) -> Result<String, CryptoError> {
    let (cipher, aad) = tenant_cipher(settings, company_id, purpose);
    let mut nonce_bytes = [0u8; NONCE_LEN];
    rand::rng().fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);

    let ciphertext = cipher
        .encrypt(
            nonce,
            Payload {
                msg: plaintext.as_bytes(),
                aad: aad.as_bytes(),
            },
        )
        .map_err(|_| CryptoError::EncryptFailed)?;

    let mut raw = Vec::with_capacity(NONCE_LEN + ciphertext.len());
    raw.extend_from_slice(&nonce_bytes);
    raw.extend_from_slice(&ciphertext);

    Ok(format!("{TEXT_PREFIX}{}", URL_SAFE_NO_PAD.encode(&raw)))
}

/// Decrypt a string if it carries `"enc:v1:"`; otherwise return legacy plaintext as-is.
pub fn decrypt_text(
    settings: &Settings,
    company_id: Uuid,
    purpose: &str,
    stored: &str,
) -> Result<String, CryptoError> {
    let Some(encoded) = stored.strip_prefix(TEXT_PREFIX) else {
        return Ok(stored.to_string());
    };
    let raw = URL_SAFE_NO_PAD
        .decode(encoded)
        .map_err(|_| CryptoError::DecryptFailed)?;
    if raw.len() <= NONCE_LEN {
        return Err(CryptoError::DecryptFailed);
    }
    let (cipher, aad) = tenant_cipher(settings, company_id, purpose);
    let nonce = Nonce::from_slice(&raw[..NONCE_LEN]);
    let ciphertext = &raw[NONCE_LEN..];

    let plaintext = cipher
        .decrypt(
            nonce,
            Payload {
                msg: ciphertext,
                aad: aad.as_bytes(),
            },
        )
        .map_err(|_| CryptoError::DecryptFailed)?;

    String::from_utf8(plaintext).map_err(|_| CryptoError::DecryptFailed)
}

/// Helper for optional text columns: encrypts `Some(non_empty)` and preserves `None`.
pub fn encrypt_opt_text(
    settings: &Settings,
    company_id: Uuid,
    purpose: &str,
    value: Option<&str>,
) -> Result<Option<String>, CryptoError> {
    match value {
        Some(text) if !text.is_empty() => Ok(Some(encrypt_text(settings, company_id, purpose, text)?)),
        _ => Ok(None),
    }
}

/// Helper for optional text columns: decrypts `Some(...)`, logging and falling back safely on error.
pub fn decrypt_opt_text(
    settings: &Settings,
    company_id: Uuid,
    purpose: &str,
    stored: Option<String>,
) -> Option<String> {
    stored.map(|value| match decrypt_text(settings, company_id, purpose, &value) {
        Ok(plain) => plain,
        Err(err) => {
            tracing::error!(
                company_id = %company_id,
                purpose = purpose,
                "Failed to decrypt sensitive text field: {err}"
            );
            String::new()
        }
    })
}

/// Returns true if a binary payload is already wrapped in our AES-256-GCM envelope.
pub fn is_encrypted_bytes(data: &[u8]) -> bool {
    data.starts_with(BINARY_MAGIC)
}

/// Returns true if a text value is already wrapped in our `"enc:v1:"` envelope.
pub fn is_encrypted_text(text: &str) -> bool {
    text.starts_with(TEXT_PREFIX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_settings(key: &str) -> Settings {
        Settings {
            data_encryption_key: key.to_string(),
            ..Settings::default()
        }
    }

    #[test]
    fn bytes_roundtrip_and_tenant_isolation() {
        let settings = test_settings("super-strong-data-encryption-key-2026");
        let company_a = Uuid::new_v4();
        let company_b = Uuid::new_v4();
        let sample = b"\x89PNG\r\n\x1a\nfake-signature-bytes";

        let enc = encrypt_bytes(&settings, company_a, "pod", sample).unwrap();
        assert!(is_encrypted_bytes(&enc));
        assert_ne!(&enc, sample);

        // Same company & purpose decrypts cleanly
        let dec = decrypt_bytes(&settings, company_a, "pod", &enc).unwrap();
        assert_eq!(dec, sample);

        // Different company fails authentication
        assert!(decrypt_bytes(&settings, company_b, "pod", &enc).is_err());

        // Different purpose fails authentication
        assert!(decrypt_bytes(&settings, company_a, "other", &enc).is_err());

        // Tampered ciphertext fails authentication
        let mut tampered = enc.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 0xFF;
        assert!(decrypt_bytes(&settings, company_a, "pod", &tampered).is_err());

        // Legacy unencrypted bytes pass through transparently
        let legacy = decrypt_bytes(&settings, company_a, "pod", sample).unwrap();
        assert_eq!(legacy, sample);
    }

    #[test]
    fn text_roundtrip_and_legacy_passthrough() {
        let settings = test_settings("another-strong-key-for-text");
        let company_a = Uuid::new_v4();
        let company_b = Uuid::new_v4();

        let enc = encrypt_text(&settings, company_a, "route_notes", "Entregar antes de las 11am en Cabimas").unwrap();
        assert!(is_encrypted_text(&enc));
        assert!(!enc.contains("Cabimas"));

        let dec = decrypt_text(&settings, company_a, "route_notes", &enc).unwrap();
        assert_eq!(dec, "Entregar antes de las 11am en Cabimas");

        // Wrong tenant cannot decrypt
        assert!(decrypt_text(&settings, company_b, "route_notes", &enc).is_err());

        // Wrong key cannot decrypt
        let other_settings = test_settings("different-master-key");
        assert!(decrypt_text(&other_settings, company_a, "route_notes", &enc).is_err());

        // Legacy plaintext passes through transparently
        let legacy = decrypt_text(&settings, company_a, "route_notes", "Nota antigua sin cifrar").unwrap();
        assert_eq!(legacy, "Nota antigua sin cifrar");
    }
}
