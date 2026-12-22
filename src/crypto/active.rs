//! Active provider registry — the single global [`CryptoProvider`]
//! every PDF operation routes through.
//!
//! There's exactly one active provider at a time. It's set at most
//! once (via [`set_provider`]); subsequent calls return
//! [`SetProviderError::AlreadySet`]. After a provider is in use, swapping
//! mid-process would be a soundness hazard for in-flight crypto state
//! (e.g., the FIPS module's per-process self-test).
//!
//! Default behaviour: if no provider has been registered when
//! [`active`] is first called, [`RustCryptoProvider`] (the
//! permissive Rust-only default) is installed lazily. FIPS
//! deployments call [`set_provider`] at process startup before any
//! PDF operation.
//!
//! [`set_provider`]: self::set_provider
//! [`active`]: self::active
//! [`RustCryptoProvider`]: super::RustCryptoProvider

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use super::policy::{AlgorithmId, SecurityPolicy};
use super::provider::CryptoProvider;
use super::rust_provider::RustCryptoProvider;

static ACTIVE: OnceLock<Arc<dyn CryptoProvider>> = OnceLock::new();

/// Returns the active provider, lazily initializing
/// [`RustCryptoProvider`] on first call if none was registered.
pub fn active() -> &'static Arc<dyn CryptoProvider> {
    ACTIVE.get_or_init(|| Arc::new(RustCryptoProvider::new()))
}

static ACTIVE_POLICY: OnceLock<SecurityPolicy> = OnceLock::new();

/// Returns the active [`SecurityPolicy`], lazily initialising
/// [`SecurityPolicy::compat`] (behaviour-preserving) on first call if
/// none was registered.
pub fn active_policy() -> &'static SecurityPolicy {
    ACTIVE_POLICY.get_or_init(SecurityPolicy::compat)
}

/// Process-wide crypto inventory: bit `AlgorithmId::index()` is set
/// the first time that algorithm is exercised at an enforcement
/// boundary. This is the minimal "what crypto did this run use?"
/// report regulated buyers ask for (CBOM-adjacent).
///
/// It is a **content-keyed** atomic bitset, *not* a pointer-keyed
/// global cache — explicitly the allowed shape per the shared
/// foundation §6.2 (no data race). 17 ids fit in 64 bits
/// with head-room.
static INVENTORY: AtomicU64 = AtomicU64::new(0);

/// Record that `alg` was exercised this process (idempotent, lock-free).
pub fn record_algorithm_use(alg: AlgorithmId) {
    INVENTORY.fetch_or(1u64 << alg.index(), Ordering::Relaxed);
}

#[cfg(test)]
#[path = "_tests/active__tests.rs"]
mod tests;
