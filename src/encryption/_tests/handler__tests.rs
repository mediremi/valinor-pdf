use super::*;
use std::collections::HashMap;

// Note: Full integration tests would require creating encrypted PDFs
// or using real encrypted PDF samples. These are basic unit tests.

/// §7.6.5 Table 20: embedded file streams are decrypted with the crypt
/// filter `/EFF` names. A document that encrypts only its attachments
/// (`/StmF /Identity /EFF /StdCF`) had them returned as ciphertext,
/// since every stream went through `/StmF`'s Identity filter.
#[test]
fn test_embedded_files_use_the_eff_crypt_filter() {
    let mut encrypt = HashMap::new();
    encrypt.insert("Filter".to_string(), Object::Name("Standard".to_string()));
    encrypt.insert("V".to_string(), Object::Integer(4));
    encrypt.insert("R".to_string(), Object::Integer(4));
    encrypt.insert("Length".to_string(), Object::Integer(128));
    encrypt.insert("P".to_string(), Object::Integer(-1028));
    encrypt.insert("O".to_string(), Object::String(vec![0; 32]));
    encrypt.insert("U".to_string(), Object::String(vec![0; 32]));
    let mut std_cf = HashMap::new();
    std_cf.insert("CFM".to_string(), Object::Name("V2".to_string()));
    std_cf.insert("AuthEvent".to_string(), Object::Name("EFOpen".to_string()));
    let mut cf = HashMap::new();
    cf.insert("StdCF".to_string(), Object::Dictionary(std_cf));
    encrypt.insert("CF".to_string(), Object::Dictionary(cf));
    encrypt.insert("StmF".to_string(), Object::Name("Identity".to_string()));
    encrypt.insert("StrF".to_string(), Object::Name("Identity".to_string()));
    encrypt.insert("EFF".to_string(), Object::Name("StdCF".to_string()));

    let mut handler =
        EncryptionHandler::new(&Object::Dictionary(encrypt.clone()), b"id".to_vec()).unwrap();
    assert!(handler.content_is_plain());
    // Without a key, the attachment is refused rather than returned as
    // ciphertext.
    assert!(handler.decrypt_embedded_file(b"secret", 9, 0).is_err());

    handler.encryption_key = Some(vec![0x01; 16]);
    let key = handler.encryption_key.clone().unwrap();
    let rc4_key = handler
        .compute_object_key(&key, 9, 0, Algorithm::Rc4_128)
        .unwrap();
    let ciphertext = super::super::rc4::rc4_crypt(&rc4_key, b"attachment").unwrap();
    assert_eq!(handler.decrypt_embedded_file(&ciphertext, 9, 0).unwrap(), b"attachment");
    // **The control.** Other streams stay under /StmF's Identity filter.
    assert_eq!(handler.decrypt_stream(&ciphertext, 9, 0).unwrap(), ciphertext);

    // Table 20: an absent /EFF is the filter /StmF names.
    encrypt.remove("EFF");
    let dict = EncryptDict::from_object(&Object::Dictionary(encrypt.clone())).unwrap();
    assert!(dict.embedded_files_identity);
    encrypt.insert("StmF".to_string(), Object::Name("StdCF".to_string()));
    let dict = EncryptDict::from_object(&Object::Dictionary(encrypt)).unwrap();
    assert!(!dict.embedded_files_identity);
    assert_eq!(dict.embedded_file_crypt_method.as_deref(), Some("V2"));
}
