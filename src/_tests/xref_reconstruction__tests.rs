use super::*;
use std::io::Cursor;

#[test]
fn test_is_catalog() {
    let mut dict = HashMap::new();
    dict.insert("Type".to_string(), Object::Name("Catalog".to_string()));
    let catalog = Object::Dictionary(dict);

    assert!(is_catalog(&catalog));

    let not_catalog = Object::Integer(42);
    assert!(!is_catalog(&not_catalog));
}

#[test]
fn test_reconstruct_no_objects() {
    let pdf_data = b"%PDF-1.4\n\
            This is not a valid PDF with objects\n\
            %%EOF";

    let mut cursor = Cursor::new(pdf_data);
    let result = reconstruct_xref(&mut cursor);

    assert!(result.is_err());
}
