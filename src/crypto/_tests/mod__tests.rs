use super::*;
use crate::crypto::provider::CryptoProvider;

/// Trait-object compile check: `CryptoProvider` must be usable
/// behind `Box<dyn CryptoProvider>` (so we can store the active
/// provider in a `OnceLock<Arc<dyn CryptoProvider>>` later).
#[test]
fn crypto_provider_is_object_safe() {
    fn _assert_object_safe(_: Box<dyn CryptoProvider>) {}
}

#[test]
fn aes_key_size_bytes() {
    assert_eq!(AesKeySize::Aes128.key_bytes(), 16);
    assert_eq!(AesKeySize::Aes256.key_bytes(), 32);
}
