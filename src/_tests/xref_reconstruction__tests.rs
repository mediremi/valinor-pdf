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

/// A structure element may leave its `/Type` out, and one list says which
/// element each part of a page belongs to.
#[test]
fn test_logical_structure_is_told_from_what_draws_pages() {
    let parsed = |text: &str| crate::parser::parse_object(text.as_bytes()).unwrap().1;
    for element in [
        "<< /Type /StructElem /S /P /K 0 >>",
        "<< /S /Span /P 7 0 R /K 0 >>",
    ] {
        assert!(is_structure_element(&parsed(element)), "{element}");
    }
    for other in [
        "<< /Type /Page /Parent 2 0 R >>",
        "<< /Type /Font /S /P /P 7 0 R >>",
        "<< /S /URI /URI (a) >>",
        "[7 0 R]",
    ] {
        assert!(!is_structure_element(&parsed(other)), "{other}");
    }
    let structure = [7, 8].into();
    assert!(lists_only(&parsed("[7 0 R null 8 0 R]"), &structure));
    assert!(!lists_only(&parsed("[7 0 R 9 0 R]"), &structure));
    assert!(!lists_only(&parsed("[1 2]"), &structure));
}
