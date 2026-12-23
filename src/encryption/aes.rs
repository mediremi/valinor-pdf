//! AES encryption/decryption for PDF.
//!
//! AES (Advanced Encryption Standard) is used in PDF 1.6+ for stronger encryption.
//! PDFs use AES in CBC (Cipher Block Chaining) mode with PKCS#7 padding.
//!
//! Supported algorithms:
//! - AES-128: 16-byte key (PDF 1.6+, V=4, R=4)
//! - AES-256: 32-byte key (PDF 2.0, V=5, R=5/6)
//!
//! PDF Spec: Section 7.6.2 - General Encryption Algorithm
//!
//! All functions in this module delegate to
//! [`crate::crypto::active`]'s [`SymmetricCipher`] implementation
//! so the FIPS-validated `AwsLcProvider` (Phase 6) can swap in for
//! the default `RustCryptoProvider` without touching any caller.
//! An earlier report.
//!
//! [`SymmetricCipher`]: crate::crypto::SymmetricCipher

use crate::crypto::{active, AesKeySize};

fn map_err(e: crate::crypto::Error) -> &'static str {
    // Preserve the actionable distinction between provider variants
    // even though the existing public API surface only carries
    // `&'static str`. The richer variants in `crypto::Error` already
    // hold `&'static str` payloads, so we forward those without
    // allocating; only the structured `AlgorithmNotPermitted` and
    // unknown-future variants get folded to a generic message.
    match e {
        crate::crypto::Error::InvalidInput(s) => s,
        crate::crypto::Error::Verification(s) => s,
        crate::crypto::Error::Backend(s) => s,
        crate::crypto::Error::AlgorithmNotPermitted { .. } => {
            "AES algorithm rejected by active CryptoProvider's policy"
        },
    }
}

/// Encrypt data using AES-128 in CBC mode WITHOUT padding.
///
/// Used by Algorithm 2.B (R=6) which handles its own data alignment.
/// Data length must be a multiple of 16.
pub fn aes128_encrypt_no_padding(
    key: &[u8],
    iv: &[u8],
    data: &[u8],
) -> Result<Vec<u8>, &'static str> {
    if data.is_empty() {
        return Ok(Vec::new());
    }
    active()
        .symmetric()
        .aes_cbc_encrypt(AesKeySize::Aes128, key, iv, data)
        .map_err(map_err)
}

/// Decrypt data using AES-256 in CBC mode WITHOUT padding.
///
/// Used for R=6 file encryption key unwrapping (UE/OE decryption).
/// Data length must be a multiple of 16.
pub fn aes256_decrypt_no_padding(
    key: &[u8],
    iv: &[u8],
    data: &[u8],
) -> Result<Vec<u8>, &'static str> {
    if data.is_empty() {
        return Ok(Vec::new());
    }
    active()
        .symmetric()
        .aes_cbc_decrypt(AesKeySize::Aes256, key, iv, data)
        .map_err(map_err)
}

/// Decrypts a string's or a stream's data, which starts with its
/// initialization vector (§7.6.2), with a key of 16 bytes or 32.
///
/// What a file has can be a little longer or shorter than what was encrypted,
/// as when a line end is counted in a stream's length. So bytes after the last
/// whole block are left out, padding that isn't right is kept as data, and
/// what's too short to have a block is empty.
pub fn decrypt(key: &[u8], data: &[u8]) -> Result<Vec<u8>, &'static str> {
    let size = match key.len() {
        16 => AesKeySize::Aes128,
        _ => AesKeySize::Aes256,
    };
    let Some((iv, blocks)) = data.split_at_checked(16) else {
        return Ok(Vec::new());
    };
    let blocks = &blocks[..blocks.len() - blocks.len() % 16];
    if blocks.is_empty() {
        return Ok(Vec::new());
    }
    let mut plain = active()
        .symmetric()
        .aes_cbc_decrypt(size, key, iv, blocks)
        .map_err(map_err)?;
    let added = plain.last().map_or(0, |last| usize::from(*last));
    let is_padding = |end: &[u8]| end.iter().all(|byte| usize::from(*byte) == added);
    if (1..=16).contains(&added) && is_padding(&plain[plain.len() - added..]) {
        plain.truncate(plain.len() - added);
    }
    Ok(plain)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_has_no_block_is_empty() {
        for data in [&[][..], &[7; 5], &[7; 16], &[7; 31]] {
            assert_eq!(decrypt(&[1; 16], data), Ok(Vec::new()), "{data:?}");
            assert_eq!(decrypt(&[1; 32], data), Ok(Vec::new()), "{data:?}");
        }
    }
}
