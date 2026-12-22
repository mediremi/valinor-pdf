//! Process-level cross-document font cache.
//!
//! When processing multiple PDFs in sequence or parallel, the same font programs
//! (e.g., Helvetica, Times-Roman, Arial) appear repeatedly across documents.
//! This module provides a global LRU cache keyed by font identity hash so that
//! already-parsed `FontInfo` instances can be reused across documents without
//! re-parsing.
//!
//! The cache is safe for concurrent access from multiple threads and uses an
//! LRU eviction policy to bound memory usage.
//!
//! # Usage
//!
//! The cache is integrated automatically into `PdfDocument::load_fonts()`.
//! For explicit memory management, call `clear_global_font_cache` between
//! batches or when reclaiming memory.
//!
//! ```no_run
//! use crate::fonts::global_cache::{clear_global_font_cache, global_font_cache_stats};
//!
//! // Process many PDFs... fonts are cached automatically
//!
//! // Check cache statistics
//! let (size, capacity) = global_font_cache_stats();
//! println!("Global font cache: {}/{} entries", size, capacity);
//!
//! // Clear when done to free memory
//! clear_global_font_cache();
//! ```

use super::FontInfo;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, OnceLock, RwLock};

/// Default maximum number of entries in the global font cache.
/// 1024 fonts covers typical batch processing workloads (most documents use
/// 5-15 fonts, so this handles ~70-200 unique documents before eviction).
const DEFAULT_MAX_ENTRIES: usize = 1024;

/// Default budget for the bytes the cache retains, 256 MiB.
///
/// Every cached font keeps its embedded program alive, and a CJK program
/// runs to tens of megabytes, so an entry count alone is size-blind: a
/// process that had met heavy documents held their fonts for the rest of
/// its life and reached 4.15 GB resident after 250 documents while no single
/// document peaked above 51 MB. The budget is the bound the
/// cache was always meant to be; the entry count stays as a second one.
const DEFAULT_MAX_BYTES: usize = 256 * 1024 * 1024;

/// The SHA-256 digest of a font's resolved object graph: its full identity.
///
/// A 64-bit cache key alone cannot tell two fonts apart once their keys
/// collide, and with a public, unkeyed hash a collision can be produced on
/// purpose. The digest is stored with each cached font and must match on a
/// hit, so a cached font is only ever served for a font with the same content.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FontDigest(pub(crate) [u8; 32]);

impl FontDigest {
    /// The 64-bit cache key: the digest's first eight bytes, big-endian.
    pub(crate) fn key(&self) -> u64 {
        let mut head = [0u8; 8];
        head.copy_from_slice(&self.0[..8]);
        u64::from_be_bytes(head)
    }
}

/// A SHA-256 accumulator that produces a [`FontDigest`].
///
/// The font identity walk feeds it explicit bytes through [`Self::update`]
/// and [`Self::update_len_prefixed`]. It also implements
/// [`std::hash::Hasher`]; every integer write is overridden to feed fixed
/// little-endian bytes (`usize`/`isize` as 64-bit), so a digest never
/// depends on the platform's endianness or pointer width. A `str` written
/// through `Hash` goes through the standard library's unstable `write_str`
/// default; feed strings with [`Self::update_len_prefixed`] instead.
#[derive(Default)]
pub(crate) struct FontDigestHasher(sha2::Sha256);

impl FontDigestHasher {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Feed `bytes` as they are.
    pub(crate) fn update(&mut self, bytes: &[u8]) {
        use sha2::Digest;
        self.0.update(bytes);
    }

    /// Feed `bytes` behind their length as a little-endian `u64`, so two
    /// adjacent fields can never run together.
    pub(crate) fn update_len_prefixed(&mut self, bytes: &[u8]) {
        self.update(&(bytes.len() as u64).to_le_bytes());
        self.update(bytes);
    }

    /// The digest of everything written so far.
    pub(crate) fn digest(self) -> FontDigest {
        use sha2::Digest;
        let out = self.0.finalize();
        let mut bytes = [0u8; 32];
        bytes.copy_from_slice(&out[..]);
        FontDigest(bytes)
    }
}

impl std::hash::Hasher for FontDigestHasher {
    fn write(&mut self, bytes: &[u8]) {
        use sha2::Digest;
        self.0.update(bytes);
    }

    fn write_u8(&mut self, i: u8) {
        self.update(&[i]);
    }

    fn write_u16(&mut self, i: u16) {
        self.update(&i.to_le_bytes());
    }

    fn write_u32(&mut self, i: u32) {
        self.update(&i.to_le_bytes());
    }

    fn write_u64(&mut self, i: u64) {
        self.update(&i.to_le_bytes());
    }

    fn write_u128(&mut self, i: u128) {
        self.update(&i.to_le_bytes());
    }

    fn write_usize(&mut self, i: usize) {
        self.write_u64(i as u64);
    }

    fn write_i8(&mut self, i: i8) {
        self.update(&i.to_le_bytes());
    }

    fn write_i16(&mut self, i: i16) {
        self.update(&i.to_le_bytes());
    }

    fn write_i32(&mut self, i: i32) {
        self.update(&i.to_le_bytes());
    }

    fn write_i64(&mut self, i: i64) {
        self.update(&i.to_le_bytes());
    }

    fn write_i128(&mut self, i: i128) {
        self.update(&i.to_le_bytes());
    }

    fn write_isize(&mut self, i: isize) {
        self.write_i64(i as i64);
    }

    fn finish(&self) -> u64 {
        FontDigestHasher(self.0.clone()).digest().key()
    }
}

/// A cached font and the digest it was stored under, if any.
struct CachedFont {
    /// `None` for an entry stored through the public, key-only
    /// [`global_font_cache_insert`]; such an entry never satisfies a
    /// digest-checked lookup.
    digest: Option<FontDigest>,
    font: Arc<FontInfo>,
}

/// A bounded font cache with FIFO eviction.
///
/// Lookups are read-only (`&self`) so the cache can live behind an `RwLock`
/// and serve concurrent readers without contention — font loading is read-heavy
/// (one insert per unique font, many hits). Eviction is first-in-first-out
/// rather than LRU; the cache is correctness-neutral (a miss just re-parses the
/// same font to the same result), so the policy only affects memory/perf.
struct FifoFontCache {
    entries: HashMap<u64, CachedFont>,
    /// Keys in insertion order, for FIFO eviction.
    order: VecDeque<u64>,
    max_entries: usize,
    /// Bytes the cached fonts retain, by [`FontInfo::retained_bytes`].
    bytes: usize,
    max_bytes: usize,
}

impl FifoFontCache {
    fn new(max_entries: usize, max_bytes: usize) -> Self {
        Self {
            entries: HashMap::with_capacity(max_entries.min(512)),
            order: VecDeque::new(),
            max_entries,
            bytes: 0,
            max_bytes,
        }
    }

    /// The font under `key` only when it was stored with `digest`; an entry
    /// under the same key with another digest (or none) is a miss.
    fn get_checked(&self, key: u64, digest: &FontDigest) -> Option<Arc<FontInfo>> {
        self.entries
            .get(&key)
            .filter(|e| e.digest.as_ref() == Some(digest))
            .map(|e| Arc::clone(&e.font))
    }

    fn insert_checked(&mut self, key: u64, digest: FontDigest, font: Arc<FontInfo>) {
        self.insert_entry(key, Some(digest), font);
    }

    fn insert_entry(&mut self, key: u64, digest: Option<FontDigest>, font: Arc<FontInfo>) {
        // A present key is replaced in place, keeping its FIFO position; a new
        // key gets an `order` entry and may evict the oldest while either
        // bound is exceeded.
        let size = font.retained_bytes();
        if let Some(previous) = self.entries.insert(key, CachedFont { digest, font }) {
            self.bytes = self.bytes - previous.font.retained_bytes() + size;
            self.evict_to_bounds();
            return;
        }
        self.bytes += size;
        self.order.push_back(key);
        self.evict_to_bounds();
    }

    /// Drop the oldest entries until both the entry and the byte bound hold.
    fn evict_to_bounds(&mut self) {
        while self.entries.len() > self.max_entries || self.bytes > self.max_bytes {
            match self.order.pop_front() {
                Some(old) => {
                    if let Some(entry) = self.entries.remove(&old) {
                        self.bytes = self.bytes.saturating_sub(entry.font.retained_bytes());
                    }
                },
                None => break,
            }
        }
    }
}

/// Global singleton font cache, initialized on first access.
static GLOBAL_FONT_CACHE: OnceLock<RwLock<FifoFontCache>> = OnceLock::new();

/// Get or initialize the global font cache.
fn cache() -> &'static RwLock<FifoFontCache> {
    GLOBAL_FONT_CACHE
        .get_or_init(|| RwLock::new(FifoFontCache::new(DEFAULT_MAX_ENTRIES, DEFAULT_MAX_BYTES)))
}

/// Look up a font whose full identity is `digest`: a hit requires the entry
/// under `digest.key()` to have been stored with the same digest, so two
/// different fonts whose 64-bit keys collide never share an entry.
pub(crate) fn global_font_cache_get_checked(digest: &FontDigest) -> Option<Arc<FontInfo>> {
    cache().read().ok()?.get_checked(digest.key(), digest)
}

/// Insert a parsed font under `digest.key()`, recording `digest` so that only
/// a lookup for the same font content can hit it. A previous entry under the
/// same key is replaced.
pub(crate) fn global_font_cache_insert_checked(digest: FontDigest, font: Arc<FontInfo>) {
    if let Ok(mut guard) = cache().write() {
        guard.insert_checked(digest.key(), digest, font);
    }
}

#[cfg(test)]
#[path = "_tests/global_cache__tests.rs"]
mod tests;
