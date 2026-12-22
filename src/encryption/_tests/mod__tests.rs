use super::*;

/// Table 25: a crypt filter with no /CFM, or /CFM /None, decrypts
/// nothing; one with no encryption-dictionary /Length takes the
/// filter's /Length, read as bytes below 40.
#[test]
fn test_crypt_filter_method_default_and_length() {
    let dict = |cf: &str, length: &str| {
        crate::parser::parse_object(
            format!(
                "<< /Filter /Standard /V 4 /R 4 {length} /O <00> /U <00> /P -4 \
                     /StmF /StdCF /StrF /StdCF /CF << /StdCF << {cf} >> >> >>"
            )
            .as_bytes(),
        )
        .unwrap()
        .1
    };
    let e = EncryptDict::from_object(&dict("/AuthEvent /DocOpen /Length 16", "")).unwrap();
    assert!(e.streams_identity && e.strings_identity);
    assert_eq!(e.key_length_bytes(), 16);
    let e = EncryptDict::from_object(&dict("/CFM /None", "")).unwrap();
    assert!(e.streams_identity);
    let e = EncryptDict::from_object(&dict("/CFM /V2 /Length 5", "")).unwrap();
    assert!(!e.streams_identity);
    assert_eq!(e.key_length_bytes(), 5);
    // The encryption dictionary's own /Length comes first.
    let e = EncryptDict::from_object(&dict("/CFM /AESV2 /Length 16", "/Length 128")).unwrap();
    assert_eq!(e.key_length_bytes(), 16);
}
use crate::object::Object;
use std::collections::HashMap;

// === Algorithm tests ===

#[test]
fn test_algorithm_is_aes() {
    assert!(!Algorithm::None.is_aes());
    assert!(!Algorithm::RC4_40.is_aes());
    assert!(!Algorithm::Rc4_128.is_aes());
    assert!(Algorithm::Aes128.is_aes());
    assert!(Algorithm::Aes256.is_aes());
}

#[test]
fn test_algorithm_equality() {
    assert_eq!(Algorithm::RC4_40, Algorithm::RC4_40);
    assert_eq!(Algorithm::Aes256, Algorithm::Aes256);
    assert_ne!(Algorithm::RC4_40, Algorithm::Rc4_128);
    assert_ne!(Algorithm::Aes128, Algorithm::Aes256);
}

#[test]
fn test_algorithm_clone_copy() {
    let a = Algorithm::Aes128;
    let b = a; // Copy
    let c = a;
    assert_eq!(a, b);
    assert_eq!(a, c);
}

// === Helper to build encryption dictionary Object ===

fn make_encrypt_dict_obj(
    filter: &str,
    v: i64,
    r: i64,
    owner: &[u8],
    user: &[u8],
    p: i64,
) -> Object {
    let mut dict = HashMap::new();
    dict.insert("Filter".to_string(), Object::Name(filter.to_string()));
    dict.insert("V".to_string(), Object::Integer(v));
    dict.insert("R".to_string(), Object::Integer(r));
    dict.insert("O".to_string(), Object::String(owner.to_vec()));
    dict.insert("U".to_string(), Object::String(user.to_vec()));
    dict.insert("P".to_string(), Object::Integer(p));
    Object::Dictionary(dict)
}

// === EncryptDict::from_object tests ===

/// A document encrypted for recipients' certificates carries
/// `/Filter /Adobe.PubSec` and no `/O` or `/U`; §7.6.4 gives it
/// `/Recipients` instead. Read as a Standard-handler dictionary it
/// failed with "missing /O", which names a field the document is not
/// required to have. The error names the handler and what it needs.
#[test]
fn test_a_public_key_security_handler_is_named_in_its_error() {
    let mut dict = HashMap::new();
    dict.insert("Filter".to_string(), Object::Name("Adobe.PubSec".to_string()));
    dict.insert("SubFilter".to_string(), Object::Name("adbe.pkcs7.s5".to_string()));
    dict.insert("V".to_string(), Object::Integer(4));
    dict.insert("R".to_string(), Object::Integer(131102));
    let err = EncryptDict::from_object(&Object::Dictionary(dict)).unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("Adobe.PubSec") && msg.contains("certificate"),
        "the error names the public-key handler and the certificate it needs: {msg}"
    );
    // The file is valid: a handler not implemented is Unsupported, not
    // an invalid document (qpdf, MuPDF and pdf.js decline it the same way).
    assert!(matches!(err, crate::error::Error::Unsupported(_)), "{err:?}");
}

// === EncryptDict::from_object tests ===

#[test]
fn test_encrypt_dict_from_object_rc4_128() {
    let obj = make_encrypt_dict_obj("Standard", 2, 3, &[0u8; 32], &[0u8; 32], -1);
    let ed = EncryptDict::from_object(&obj).unwrap();
    assert_eq!(ed.version, 2);
    assert_eq!(ed.revision, 3);
}

#[test]
fn test_encrypt_dict_from_object_aes128() {
    let obj = make_encrypt_dict_obj("Standard", 4, 4, &[0u8; 32], &[0u8; 32], -1);
    let ed = EncryptDict::from_object(&obj).unwrap();
    assert_eq!(ed.version, 4);
    assert_eq!(ed.revision, 4);
}

#[test]
fn test_encrypt_dict_from_object_aes256() {
    let mut dict = HashMap::new();
    dict.insert("Filter".to_string(), Object::Name("Standard".to_string()));
    dict.insert("V".to_string(), Object::Integer(5));
    dict.insert("R".to_string(), Object::Integer(6));
    dict.insert("O".to_string(), Object::String(vec![0u8; 48]));
    dict.insert("U".to_string(), Object::String(vec![0u8; 48]));
    dict.insert("P".to_string(), Object::Integer(-1));
    dict.insert("OE".to_string(), Object::String(vec![0u8; 32]));
    dict.insert("UE".to_string(), Object::String(vec![0u8; 32]));
    dict.insert("Perms".to_string(), Object::String(vec![0u8; 16]));
    let obj = Object::Dictionary(dict);
    let ed = EncryptDict::from_object(&obj).unwrap();
    assert_eq!(ed.version, 5);
    assert_eq!(ed.revision, 6);
    assert!(ed.owner_encryption.is_some());
    assert!(ed.user_encryption.is_some());
    assert!(ed.perms.is_some());
}

/// A version 2 or 3 `/Length` outside the multiples of 8 from 40 to 128
/// is not used: the key takes the default 40 bits, and that is reported.
#[test]
fn test_an_out_of_range_key_length_takes_the_default_and_is_reported() {
    let parse = |version: i64, length: i64| {
        let mut dict = HashMap::new();
        dict.insert("Filter".to_string(), Object::Name("Standard".to_string()));
        dict.insert("V".to_string(), Object::Integer(version));
        dict.insert("R".to_string(), Object::Integer(3));
        dict.insert("Length".to_string(), Object::Integer(length));
        dict.insert("O".to_string(), Object::String(vec![0u8; 32]));
        dict.insert("U".to_string(), Object::String(vec![0u8; 32]));
        dict.insert("P".to_string(), Object::Integer(-4));
        EncryptDict::from_object(&Object::Dictionary(dict)).unwrap()
    };
    let reports = || {
        crate::extractors::warnings::drain_global_warnings()
            .into_iter()
            .filter(|w| {
                w.category == crate::extractors::warnings::WarningCategory::Encryption
                    && w.message.contains("/Length")
            })
            .count()
    };
    let _ = crate::extractors::warnings::drain_global_warnings();
    for bad in [0, 8, 41, 136, -40] {
        let ed = parse(2, bad);
        assert_eq!(ed.length, None, "/Length {bad}");
        assert_eq!(ed.key_length_bytes(), 5, "/Length {bad}");
        assert_eq!(reports(), 1, "/Length {bad}");
    }
    for good in [40, 64, 128] {
        let ed = parse(3, good);
        assert_eq!(ed.length, Some(good as u32));
        assert_eq!(reports(), 0, "/Length {good}");
    }
}

#[test]
fn test_encrypt_dict_from_object_not_dict() {
    let obj = Object::Integer(42);
    let result = EncryptDict::from_object(&obj);
    assert!(result.is_err());
}

#[test]
fn test_encrypt_dict_from_object_missing_filter() {
    let mut dict = HashMap::new();
    dict.insert("V".to_string(), Object::Integer(1));
    dict.insert("R".to_string(), Object::Integer(2));
    dict.insert("O".to_string(), Object::String(vec![0u8; 32]));
    dict.insert("U".to_string(), Object::String(vec![0u8; 32]));
    dict.insert("P".to_string(), Object::Integer(-1));
    let obj = Object::Dictionary(dict);
    let result = EncryptDict::from_object(&obj);
    assert!(result.is_err());
}

#[test]
fn test_encrypt_dict_from_object_missing_v() {
    let mut dict = HashMap::new();
    dict.insert("Filter".to_string(), Object::Name("Standard".to_string()));
    dict.insert("R".to_string(), Object::Integer(2));
    dict.insert("O".to_string(), Object::String(vec![0u8; 32]));
    dict.insert("U".to_string(), Object::String(vec![0u8; 32]));
    dict.insert("P".to_string(), Object::Integer(-1));
    let obj = Object::Dictionary(dict);
    let result = EncryptDict::from_object(&obj);
    assert!(result.is_err());
}

#[test]
fn test_encrypt_dict_from_object_missing_r() {
    let mut dict = HashMap::new();
    dict.insert("Filter".to_string(), Object::Name("Standard".to_string()));
    dict.insert("V".to_string(), Object::Integer(1));
    dict.insert("O".to_string(), Object::String(vec![0u8; 32]));
    dict.insert("U".to_string(), Object::String(vec![0u8; 32]));
    dict.insert("P".to_string(), Object::Integer(-1));
    let obj = Object::Dictionary(dict);
    let result = EncryptDict::from_object(&obj);
    assert!(result.is_err());
}

#[test]
fn test_encrypt_dict_from_object_missing_o() {
    let mut dict = HashMap::new();
    dict.insert("Filter".to_string(), Object::Name("Standard".to_string()));
    dict.insert("V".to_string(), Object::Integer(1));
    dict.insert("R".to_string(), Object::Integer(2));
    dict.insert("U".to_string(), Object::String(vec![0u8; 32]));
    dict.insert("P".to_string(), Object::Integer(-1));
    let obj = Object::Dictionary(dict);
    let result = EncryptDict::from_object(&obj);
    assert!(result.is_err());
}

#[test]
fn test_encrypt_dict_from_object_missing_u() {
    let mut dict = HashMap::new();
    dict.insert("Filter".to_string(), Object::Name("Standard".to_string()));
    dict.insert("V".to_string(), Object::Integer(1));
    dict.insert("R".to_string(), Object::Integer(2));
    dict.insert("O".to_string(), Object::String(vec![0u8; 32]));
    dict.insert("P".to_string(), Object::Integer(-1));
    let obj = Object::Dictionary(dict);
    let result = EncryptDict::from_object(&obj);
    assert!(result.is_err());
}

#[test]
fn test_encrypt_dict_from_object_missing_p() {
    let mut dict = HashMap::new();
    dict.insert("Filter".to_string(), Object::Name("Standard".to_string()));
    dict.insert("V".to_string(), Object::Integer(1));
    dict.insert("R".to_string(), Object::Integer(2));
    dict.insert("O".to_string(), Object::String(vec![0u8; 32]));
    dict.insert("U".to_string(), Object::String(vec![0u8; 32]));
    let obj = Object::Dictionary(dict);
    let result = EncryptDict::from_object(&obj);
    assert!(result.is_err());
}

// === EncryptDict::algorithm tests ===

#[test]
fn test_algorithm_detection_v1_r2() {
    let obj = make_encrypt_dict_obj("Standard", 1, 2, &[0u8; 32], &[0u8; 32], -1);
    let ed = EncryptDict::from_object(&obj).unwrap();
    assert_eq!(ed.algorithm().unwrap(), Algorithm::RC4_40);
}

#[test]
fn test_algorithm_detection_v2_r3() {
    let obj = make_encrypt_dict_obj("Standard", 2, 3, &[0u8; 32], &[0u8; 32], -1);
    let ed = EncryptDict::from_object(&obj).unwrap();
    assert_eq!(ed.algorithm().unwrap(), Algorithm::Rc4_128);
}

#[test]
fn test_algorithm_detection_v4_r4() {
    let obj = make_encrypt_dict_obj("Standard", 4, 4, &[0u8; 32], &[0u8; 32], -1);
    let ed = EncryptDict::from_object(&obj).unwrap();
    assert_eq!(ed.algorithm().unwrap(), Algorithm::Aes128);
}

/// A crypt filter method outside Table 25 is not guessed: taking it for
/// AES-128 decrypted every stream to noise, and the failure surfaced far
/// from its cause.
#[test]
fn test_unknown_crypt_filter_method_is_refused() {
    let mut ed = EncryptDict::from_object(&make_encrypt_dict_obj(
        "Standard", 4, 4, &[0u8; 32], &[0u8; 32], -1,
    ))
    .unwrap();
    ed.stream_crypt_method = Some("NotAMethod".to_string());
    let err = ed.algorithm().expect_err("an unknown /CFM was guessed");
    assert!(err.to_string().contains("NotAMethod"), "{err}");
}

#[test]
fn test_algorithm_detection_v5_r5() {
    let obj = make_encrypt_dict_obj("Standard", 5, 5, &[0u8; 32], &[0u8; 32], -1);
    let ed = EncryptDict::from_object(&obj).unwrap();
    assert_eq!(ed.algorithm().unwrap(), Algorithm::Aes256);
}

#[test]
fn test_algorithm_detection_v5_r6() {
    let obj = make_encrypt_dict_obj("Standard", 5, 6, &[0u8; 32], &[0u8; 32], -1);
    let ed = EncryptDict::from_object(&obj).unwrap();
    assert_eq!(ed.algorithm().unwrap(), Algorithm::Aes256);
}

#[test]
fn test_algorithm_detection_lenient_v1_r3() {
    // Non-standard R for V=1 should still return RC4_40
    let obj = make_encrypt_dict_obj("Standard", 1, 3, &[0u8; 32], &[0u8; 32], -1);
    let ed = EncryptDict::from_object(&obj).unwrap();
    assert_eq!(ed.algorithm().unwrap(), Algorithm::RC4_40);
}

#[test]
fn test_algorithm_detection_lenient_v2_r4() {
    // Non-standard R for V=2 should still return Rc4_128
    let obj = make_encrypt_dict_obj("Standard", 2, 4, &[0u8; 32], &[0u8; 32], -1);
    let ed = EncryptDict::from_object(&obj).unwrap();
    assert_eq!(ed.algorithm().unwrap(), Algorithm::Rc4_128);
}

#[test]
fn test_algorithm_detection_lenient_v4_r5() {
    // Non-standard R for V=4 should still return Aes128
    let obj = make_encrypt_dict_obj("Standard", 4, 5, &[0u8; 32], &[0u8; 32], -1);
    let ed = EncryptDict::from_object(&obj).unwrap();
    assert_eq!(ed.algorithm().unwrap(), Algorithm::Aes128);
}

#[test]
fn test_algorithm_detection_unsupported() {
    let obj = make_encrypt_dict_obj("Standard", 99, 99, &[0u8; 32], &[0u8; 32], -1);
    let ed = EncryptDict::from_object(&obj).unwrap();
    let result = ed.algorithm();
    assert!(result.is_err());
}

// === key_length_bytes tests ===

#[test]
fn test_key_length_bytes_with_length() {
    let obj = make_encrypt_dict_obj("Standard", 2, 3, &[0u8; 32], &[0u8; 32], -1);
    let mut ed = EncryptDict::from_object(&obj).unwrap();
    ed.length = Some(128);
    assert_eq!(ed.key_length_bytes(), 16);
}

#[test]
fn test_key_length_bytes_with_length_40() {
    let obj = make_encrypt_dict_obj("Standard", 1, 2, &[0u8; 32], &[0u8; 32], -1);
    let mut ed = EncryptDict::from_object(&obj).unwrap();
    ed.length = Some(40);
    assert_eq!(ed.key_length_bytes(), 5);
}

#[test]
fn test_key_length_bytes_default_v1() {
    let obj = make_encrypt_dict_obj("Standard", 1, 2, &[0u8; 32], &[0u8; 32], -1);
    let ed = EncryptDict::from_object(&obj).unwrap();
    assert_eq!(ed.key_length_bytes(), 5); // 40 bits
}

/// Table 20: `/Length` "Default value: 40", for versions 2 and 3.
#[test]
fn test_key_length_bytes_default_v2() {
    let obj = make_encrypt_dict_obj("Standard", 2, 3, &[0u8; 32], &[0u8; 32], -1);
    let ed = EncryptDict::from_object(&obj).unwrap();
    assert_eq!(ed.key_length_bytes(), 5); // 40 bits
}

#[test]
fn test_key_length_bytes_default_v4() {
    let obj = make_encrypt_dict_obj("Standard", 4, 4, &[0u8; 32], &[0u8; 32], -1);
    let ed = EncryptDict::from_object(&obj).unwrap();
    assert_eq!(ed.key_length_bytes(), 16); // 128 bits
}

#[test]
fn test_key_length_bytes_default_v5() {
    let obj = make_encrypt_dict_obj("Standard", 5, 6, &[0u8; 32], &[0u8; 32], -1);
    let ed = EncryptDict::from_object(&obj).unwrap();
    assert_eq!(ed.key_length_bytes(), 32); // 256 bits
}

/// Table 20: `/Length` applies to versions 2 and 3 and defaults to 40.
#[test]
fn test_key_length_bytes_default_v3() {
    let obj = make_encrypt_dict_obj("Standard", 3, 3, &[0u8; 32], &[0u8; 32], -1);
    let ed = EncryptDict::from_object(&obj).unwrap();
    assert_eq!(ed.key_length_bytes(), 5); // 40 bits
}

#[test]
fn test_key_length_bytes_default_unknown_v() {
    let obj = make_encrypt_dict_obj("Standard", 7, 3, &[0u8; 32], &[0u8; 32], -1);
    let ed = EncryptDict::from_object(&obj).unwrap();
    assert_eq!(ed.key_length_bytes(), 16); // default 128 bits
}

// === to_object tests ===

// === Permissions tests ===

// === EncryptDictBuilder tests ===

// === generate_file_id tests ===

// === EncryptDict roundtrip tests ===
