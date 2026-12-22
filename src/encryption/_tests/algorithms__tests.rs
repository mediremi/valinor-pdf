use super::*;

#[test]
fn test_pad_password() {
    let password = b"test";
    let padded = pad_password(password);
    assert_eq!(padded.len(), 32);
    assert_eq!(&padded[..4], b"test");
    assert_eq!(&padded[4..], &PADDING[..28]);
}

#[test]
fn test_pad_password_long() {
    let password = b"this is a very long password that exceeds 32 bytes";
    let padded = pad_password(password);
    assert_eq!(padded.len(), 32);
    assert_eq!(&padded[..], &password[..32]);
}

#[test]
fn test_pad_password_exact() {
    let password = &[0u8; 32];
    let padded = pad_password(password);
    assert_eq!(padded.len(), 32);
    assert_eq!(&padded[..], password);
}

#[test]
fn test_constant_time_compare_equal() {
    let a = b"test1234test1234";
    let b = b"test1234test1234";
    assert!(constant_time_compare(a, b));
}

#[test]
fn test_constant_time_compare_not_equal() {
    let a = b"test1234test1234";
    let b = b"test1234test1235";
    assert!(!constant_time_compare(a, b));
}

#[test]
fn test_constant_time_compare_different_length() {
    let a = b"test";
    let b = b"testing";
    assert!(!constant_time_compare(a, b));
}

#[test]
fn test_compute_encryption_key() {
    let password = b"user";
    let owner_key = &[0u8; 32];
    let permissions = -1;
    let file_id = b"test_file_id";
    let revision = 2;
    let key_length = 5;

    let key = compute_encryption_key(
        password,
        owner_key,
        permissions,
        file_id,
        revision,
        key_length,
        true,
    )
    .unwrap();

    assert_eq!(key.len(), key_length);
}

#[test]
fn test_authenticate_user_password_short_user_key() {
    // /U value shorter than 16 bytes should return None, not panic
    let short_user_key = vec![0u8; 10];
    let owner_key = vec![0u8; 32];
    let result = authenticate_user_password(
        b"",
        &short_user_key,
        &owner_key,
        -1,
        b"file_id",
        2,
        5,
        true,
        None,
    );
    assert!(result.is_none());
}

#[test]
fn test_saslprep_ascii_passthrough() {
    // Plain ASCII should pass through unchanged
    let password = b"hello123";
    let result = saslprep_password(password);
    assert_eq!(result, b"hello123");
}

#[test]
fn test_saslprep_unicode_normalization() {
    // NFKC normalization: fullwidth 'A' (U+FF21) should map to 'A' (U+0041)
    let password = "\u{FF21}".as_bytes();
    let result = saslprep_password(password);
    assert_eq!(result, b"A");
}

#[test]
fn test_authenticate_user_r5_wrong_password() {
    let password = b"test";
    let validation_salt = [0x01u8; 8];
    let key_salt = [0x02u8; 8];

    let mut hasher = Sha256::new();
    hasher.update(password);
    hasher.update(validation_salt);
    let hash = hasher.finalize();

    let mut user_key = hash.to_vec();
    user_key.extend_from_slice(&validation_salt);
    user_key.extend_from_slice(&key_salt);

    let result =
        authenticate_user_password(b"wrong", &user_key, &[0u8; 48], -1, b"", 5, 32, true, None);
    assert!(result.is_none());
}

#[test]
fn test_authenticate_user_r5_short_u_value() {
    // U value shorter than 48 bytes should return None
    let result = authenticate_user_password(
        b"test", &[0u8; 40], // too short
        &[0u8; 48], -1, b"", 5, 32, true, None,
    );
    assert!(result.is_none());
}

#[test]
fn test_authenticate_owner_password_r5_wrong_password() {
    let password = b"ownerpass";
    let owner_validation_salt = [0x11u8; 8];
    let owner_key_salt = [0x22u8; 8];
    let user_key = [0xAAu8; 48];

    let mut hasher = Sha256::new();
    hasher.update(password.as_slice());
    hasher.update(owner_validation_salt);
    hasher.update(&user_key[..48]);
    let hash = hasher.finalize();

    let mut owner_key = hash.to_vec();
    owner_key.extend_from_slice(&owner_validation_salt);
    owner_key.extend_from_slice(&owner_key_salt);

    let result =
        authenticate_owner_password(b"wrong", &user_key, &owner_key, -1, b"", 5, 32, true, None)
            .unwrap();
    assert!(result.is_none());
}

// ====================================================================
// AES-256 R5 authenticates, then decrypts every stream to noise
// ====================================================================
//
// The R5 arms of both R>=5 password routines returned the *intermediate*
// key — SHA-256(password || key_salt) — as if it were the file encryption
// key, skipping the AES unwrap of `/UE` / `/OE` that the R6 arms perform.
//
// Verification is a separate computation against `validation_salt` and
// `U[0..32]`, and R5 performed it correctly, so `authenticate()` returned
// true and the wrong key was then handed to every stream. Silent: the page
// came back empty rather than erroring, which looks to a caller like a
// document with no text layer.
//
// **These are unit tests, not integration tests, and that is forced.** The
// writer emits only R6 for AES-256 (`get_version_revision` maps
// `Algorithm::Aes256` to `(5, 6)`), so the crate cannot produce an R5 file
// to open; and `sha2` / `aes` are `[dependencies]`, not
// `[dev-dependencies]`, so an integration test cannot build the key
// material either. In-module is the only place where the fixture can be
// constructed at all.
