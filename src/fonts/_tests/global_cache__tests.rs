use super::*;

// ---- Unit tests for FifoFontCache (no global state, safe for parallel execution) ----

#[test]
fn test_font_digest_hasher_is_sha256_of_the_bytes_written() {
    use std::hash::Hasher;
    let mut h = FontDigestHasher::new();
    h.write(b"abc");
    let d = h.digest();
    // SHA-256("abc"), FIPS 180-2 appendix B.1.
    assert_eq!(&d.0[..8], &[0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea]);
    assert_eq!(d.key(), 0xba78_16bf_8f01_cfea);
}

/// Integer writes are fixed-width little-endian, `usize` as 64 bits, so
/// the digest is the same on every platform. The expected bytes are
/// written out by hand, not produced by the hasher under test.
#[test]
fn test_font_digest_hasher_writes_integers_as_fixed_little_endian_bytes() {
    use std::hash::Hasher;
    let digest_of = |bytes: &[u8]| {
        let mut h = FontDigestHasher::new();
        h.update(bytes);
        h.digest()
    };
    let mut h = FontDigestHasher::new();
    h.write_u16(0x0102);
    h.write_u32(0x0304_0506);
    h.write_usize(7);
    h.write_i64(-2);
    assert_eq!(
        h.digest(),
        digest_of(&[
            0x02, 0x01, // u16
            0x06, 0x05, 0x04, 0x03, // u32
            7, 0, 0, 0, 0, 0, 0, 0, // usize, as u64
            0xFE, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, // i64 -2
        ])
    );
    let mut h = FontDigestHasher::new();
    h.update_len_prefixed(b"ab");
    assert_eq!(h.digest(), digest_of(&[2, 0, 0, 0, 0, 0, 0, 0, b'a', b'b']));
}

// ---- Integration test for global API (single test to avoid parallel interference) ----
