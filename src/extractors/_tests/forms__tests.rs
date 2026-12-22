use super::*;

// === FormField construction tests ===

// === FieldType tests ===

// === FieldValue tests ===

// === parse_field_value edge cases ===

// === BorderStyle tests ===

// === AppearanceCharacteristics tests ===

// === parse_border_style tests ===

// === field_flags tests ===

#[test]
fn test_a_comb_needs_its_flag_a_max_len_and_no_conflicting_flag() {
    use field_flags::{COMB, MULTILINE, PASSWORD};
    assert_eq!(comb_cells(COMB, Some(6)), Some(6));
    assert_eq!(comb_cells(COMB, None), None);
    assert_eq!(comb_cells(COMB, Some(0)), None);
    assert_eq!(comb_cells(0, Some(6)), None);
    assert_eq!(comb_cells(COMB | MULTILINE, Some(6)), None);
    assert_eq!(comb_cells(COMB | PASSWORD, Some(6)), None);
    assert_eq!(comb_cells(COMB | 1 << 20, Some(6)), None, "FileSelect");
}

// === decode_text_string tests ===

// === FormField clone and debug tests ===

// === FieldType and FieldValue parse tests ===
