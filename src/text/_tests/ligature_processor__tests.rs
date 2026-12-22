use super::*;

#[test]
fn test_get_ligature_components_all_ligatures() {
    assert_eq!(get_ligature_components('ﬀ'), Some("ff"));
    assert_eq!(get_ligature_components('ﬁ'), Some("fi"));
    assert_eq!(get_ligature_components('ﬂ'), Some("fl"));
    assert_eq!(get_ligature_components('ﬃ'), Some("ffi"));
    assert_eq!(get_ligature_components('ﬄ'), Some("ffl"));
}

#[test]
fn test_get_ligature_components_non_ligatures() {
    assert_eq!(get_ligature_components('a'), None);
    assert_eq!(get_ligature_components('A'), None);
    assert_eq!(get_ligature_components('1'), None);
    assert_eq!(get_ligature_components(' '), None);
}

#[test]
fn test_expand_ligature_fi() {
    let result = expand_ligature_to_chars('ﬁ', 500.0);
    assert_eq!(result.len(), 2);
    assert_eq!(result[0], ('f', 250.0));
    assert_eq!(result[1], ('i', 250.0));
}

#[test]
fn test_expand_ligature_ffl() {
    let result = expand_ligature_to_chars('ﬄ', 600.0);
    assert_eq!(result.len(), 3);
    assert_eq!(result[0], ('f', 200.0));
    assert_eq!(result[1], ('f', 200.0));
    assert_eq!(result[2], ('l', 200.0));
}

#[test]
fn test_expand_non_ligature() {
    let result = expand_ligature_to_chars('a', 400.0);
    assert!(result.is_empty());
}
