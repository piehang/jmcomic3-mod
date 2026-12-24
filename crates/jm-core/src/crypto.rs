//! JMComic3 v2.1.12 request signing and AES-256-ECB response/host decryption.
//!
//! Extracted faithfully from `jmcomic3-mod/assets/public/static/js/main.4bc249e2.js`.

use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, KeyInit};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use md5::{Digest, Md5};
use serde_json::Value;
use thiserror::Error;

pub const APP_VERSION: &str = "2.1.12";
pub const TOKEN_SECRET: &str = "185Hcomic3PAPP7R";
pub const DECRYPT_SECRETS: [&str; 2] = ["185Hcomic3PAPP7R", "18comicAPPContent"];
pub const HOST_KEY_SEED: &str = "diosfjckwpqpdfjkvnqQjsik";

#[derive(Debug, Error)]
pub enum CryptoError {
    #[error("base64 decode failed: {0}")]
    Base64(#[from] base64::DecodeError),
    #[error("invalid AES-256 key length: expected 32, got {0}")]
    InvalidKeyLength(usize),
    #[error("AES-256-ECB decryption/unpadding failed")]
    DecryptFailed,
    #[error("decrypted bytes are not valid UTF-8: {0}")]
    Utf8(#[from] std::string::FromUtf8Error),
    #[error("decrypted payload is not valid JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("unable to decrypt API data with any known v2.1.12 secret")]
    AllSecretsFailed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthHeaders {
    pub timestamp: i64,
    pub tokenparam: String,
    pub token: String,
}

/// Computes lowercase hex MD5 digest (32 ASCII characters).
pub fn md5_hex(input: &str) -> String {
    let mut hasher = Md5::new();
    hasher.update(input.as_bytes());
    hex::encode(hasher.finalize())
}

/// Builds JMComic3 v2.1.12 `Tokenparam` and `Token` headers for a UTC unix timestamp.
pub fn build_auth_headers(timestamp: i64) -> AuthHeaders {
    let tokenparam = format!("{timestamp},{APP_VERSION}");
    let token = md5_hex(&format!("{timestamp}{TOKEN_SECRET}"));
    AuthHeaders {
        timestamp,
        tokenparam,
        token,
    }
}

/// Decrypts a Base64-encoded AES-256-ECB (PKCS7 padded) ciphertext using a 32-byte UTF-8 key.
pub fn aes256_ecb_decrypt_base64(ciphertext_b64: &str, key_utf8: &str) -> Result<String, CryptoError> {
    let key_bytes = key_utf8.as_bytes();
    if key_bytes.len() != 32 {
        return Err(CryptoError::InvalidKeyLength(key_bytes.len()));
    }
    let cleaned: String = ciphertext_b64
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let mut buf = BASE64.decode(cleaned)?;
    type Aes256EcbDec = ecb::Decryptor<aes::Aes256>;
    let decryptor = Aes256EcbDec::new_from_slice(key_bytes)
        .map_err(|_| CryptoError::InvalidKeyLength(key_bytes.len()))?;
    let plain = decryptor
        .decrypt_padded_mut::<Pkcs7>(&mut buf)
        .map_err(|_| CryptoError::DecryptFailed)?;
    let text = String::from_utf8(plain.to_vec())?;
    Ok(text)
}

/// Decrypts the `newsvr-2025.txt` or `REACT_APP_HOST_BACKUP_CODE` host discovery payload.
pub fn decrypt_host_payload(ciphertext_b64: &str) -> Result<Value, CryptoError> {
    let key = md5_hex(HOST_KEY_SEED);
    let json_text = aes256_ecb_decrypt_base64(ciphertext_b64, &key)?;
    let value: Value = serde_json::from_str(&json_text)?;
    Ok(value)
}

/// Decrypts an encrypted `data` field returned by a JMComic3 API endpoint.
///
/// Mirrors `main.4bc249e2.js` module `4999`: tries each secret in `DECRYPT_SECRETS`
/// with key `md5("{timestamp}{secret}")` (or `md5(secret)` for static ad endpoints).
pub fn decrypt_api_data(
    ciphertext_b64: &str,
    timestamp: i64,
    endpoint_hint: &str,
) -> Result<Value, CryptoError> {
    let static_key =
        endpoint_hint.contains("ad_content_all") || endpoint_hint.contains("advertise_all");
    for secret in DECRYPT_SECRETS {
        let key = if static_key {
            md5_hex(secret)
        } else {
            md5_hex(&format!("{timestamp}{secret}"))
        };
        if let Ok(plain) = aes256_ecb_decrypt_base64(ciphertext_b64, &key) {
            if let Ok(val) = serde_json::from_str::<Value>(&plain) {
                return Ok(val);
            }
        }
    }
    Err(CryptoError::AllSecretsFailed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::HOST_BACKUP_CIPHERTEXT;

    #[test]
    fn builds_exact_v2_1_12_headers() {
        let h = build_auth_headers(1700000000);
        assert_eq!(h.tokenparam, "1700000000,2.1.12");
        assert_eq!(h.token, md5_hex("1700000000185Hcomic3PAPP7R"));
        assert_eq!(h.token.len(), 32);
    }

    #[test]
    fn decrypts_embedded_backup_host_code() {
        let val = decrypt_host_payload(HOST_BACKUP_CIPHERTEXT).expect("backup host decrypt");
        let servers = val["Server"].as_array().expect("Server array");
        assert!(!servers.is_empty());
        assert_eq!(servers[0].as_str(), Some("www.cdnaspa.vip"));
    }
}
