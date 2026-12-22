use super::*;

#[test]
fn test_invalid_header_error() {
    let err = Error::InvalidHeader("NotAPDF".to_string());
    let msg = format!("{}", err);
    assert!(msg.contains("Invalid PDF header"));
    assert!(msg.contains("NotAPDF"));
}

#[test]
fn test_unsupported_version_error() {
    let err = Error::UnsupportedVersion("3.0".to_string());
    let msg = format!("{}", err);
    assert!(msg.contains("Unsupported PDF version"));
    assert!(msg.contains("3.0"));
}

#[test]
fn test_parse_error() {
    let err = Error::ParseError {
        offset: 1234,
        reason: "invalid token".to_string(),
    };
    let msg = format!("{}", err);
    assert!(msg.contains("1234"));
    assert!(msg.contains("invalid token"));
}

#[test]
fn test_object_not_found_error() {
    let err = Error::ObjectNotFound(10, 0);
    let msg = format!("{}", err);
    assert!(msg.contains("10 0 R"));
}

#[test]
fn test_invalid_object_type_error() {
    let err = Error::InvalidObjectType {
        expected: "Dictionary".to_string(),
        found: "Array".to_string(),
    };
    let msg = format!("{}", err);
    assert!(msg.contains("Dictionary"));
    assert!(msg.contains("Array"));
}

#[test]
fn test_error_is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Error>();
}

#[test]
fn test_encrypted_pdf_error() {
    let err = Error::EncryptedPdf;
    let msg = format!("{}", err);
    assert!(msg.contains("encrypted"));
    assert!(msg.contains("password"));
}
