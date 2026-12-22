use super::super::HashAlgorithm;
use super::*;

/// `active()` must succeed for a fresh process and return the
/// permissive default (which permits MD5).
#[test]
fn lazy_default_is_rust_crypto() {
    let p = active();
    assert_eq!(p.name(), "rust-crypto");
    assert!(p.is_legacy_allowed());
    // Sanity: MD5 hasher works under default provider (when legacy-crypto is on).
    {
        let mut h = p.hasher(HashAlgorithm::Md5).unwrap();
        h.update(b"abc");
        let out = h.finalize();
        assert_eq!(out.len(), 16);
    }
}

/// Once active() has lazily installed the default,
/// `set_provider` rejects any further attempt — proves the
/// "set-at-most-once" invariant for downstream callers that rely
/// on it.
#[test]
fn set_provider_after_lazy_init_fails() {
    let _ = active();
    let attempt = set_provider(Arc::new(RustCryptoProvider::new()));
    assert!(matches!(attempt, Err(SetProviderError::AlreadySet)));
}
