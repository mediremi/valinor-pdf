use super::*;

#[test]
fn test_flags_decide_where_an_annotation_shows() {
    use Presentation::{Display, Print};
    let f = |bits| AnnotationFlags::new(bits);
    // Invisible hides only a subtype that is not standard.
    assert!(f(AnnotationFlags::INVISIBLE).shows(Some("Widget"), Display));
    assert!(!f(AnnotationFlags::INVISIBLE).shows(Some("Custom"), Display));
    assert!(!f(AnnotationFlags::INVISIBLE).shows(None, Display));
    // Hidden hides everywhere.
    let hidden_print = AnnotationFlags::HIDDEN | AnnotationFlags::PRINT;
    assert!(!f(hidden_print).shows(Some("Text"), Display));
    assert!(!f(hidden_print).shows(Some("Text"), Print));
    // NoView is screen-only; print needs the Print flag.
    let no_view_print = AnnotationFlags::NO_VIEW | AnnotationFlags::PRINT;
    assert!(!f(no_view_print).shows(Some("Text"), Display));
    assert!(f(no_view_print).shows(Some("Text"), Print));
    assert!(f(0).shows(Some("Text"), Display));
    assert!(!f(0).shows(Some("Text"), Print));
    // Suppressed everywhere: Hidden, or Invisible on an unknown subtype.
    assert!(f(AnnotationFlags::HIDDEN).suppresses(Some("Square")));
    assert!(f(AnnotationFlags::INVISIBLE).suppresses(Some("Custom")));
    assert!(!f(AnnotationFlags::INVISIBLE).suppresses(Some("Square")));
    assert!(!f(AnnotationFlags::NO_VIEW).suppresses(Some("Square")));
}

// =========================================================================
// Comprehensive AnnotationSubtype roundtrip tests for all variants
// =========================================================================

#[test]
fn test_annotation_subtype_unknown_name() {
    let parsed = AnnotationSubtype::from_pdf_name("NonExistentType");
    assert_eq!(parsed, AnnotationSubtype::Unknown);
}

// =========================================================================
// AnnotationFlags extended tests
// =========================================================================

// =========================================================================
// BorderStyleType tests
// =========================================================================

// =========================================================================
// AnnotationBorderStyle tests
// =========================================================================

// =========================================================================
// BorderEffectStyle tests
// =========================================================================

// =========================================================================
// LineEndingStyle complete tests
// =========================================================================

// =========================================================================
// AnnotationColor extended tests
// =========================================================================

// =========================================================================
// TextAnnotationIcon tests
// =========================================================================

// =========================================================================
// TextMarkupType tests
// =========================================================================

// =========================================================================
// StampType extended tests
// =========================================================================

// =========================================================================
// FreeTextIntent tests
// =========================================================================

// =========================================================================
// TextAlignment tests
// =========================================================================

// =========================================================================
// CaretSymbol tests
// =========================================================================

// =========================================================================
// FileAttachmentIcon tests
// =========================================================================

// =========================================================================
// ReplyType tests
// =========================================================================

// =========================================================================
// HighlightMode tests
// =========================================================================

// =========================================================================
// WidgetFieldType tests
// =========================================================================

#[test]
fn test_widget_field_type_default() {
    let default: WidgetFieldType = Default::default();
    assert_eq!(default, WidgetFieldType::Text);
}

#[test]
fn test_widget_field_type_checkbox() {
    let checked = WidgetFieldType::Checkbox { checked: true };
    let unchecked = WidgetFieldType::Checkbox { checked: false };
    assert_ne!(checked, unchecked);
    match checked {
        WidgetFieldType::Checkbox { checked } => assert!(checked),
        _ => panic!("Expected Checkbox"),
    }
}

#[test]
fn test_widget_field_type_radio() {
    let radio = WidgetFieldType::Radio {
        selected: Some("Option1".to_string()),
    };
    match radio {
        WidgetFieldType::Radio { selected } => {
            assert_eq!(selected, Some("Option1".to_string()));
        },
        _ => panic!("Expected Radio"),
    }
}

#[test]
fn test_widget_field_type_choice() {
    let choice = WidgetFieldType::Choice {
        options: vec!["A".to_string(), "B".to_string(), "C".to_string()],
        selected: Some("B".to_string()),
    };
    match choice {
        WidgetFieldType::Choice { options, selected } => {
            assert_eq!(options.len(), 3);
            assert_eq!(selected, Some("B".to_string()));
        },
        _ => panic!("Expected Choice"),
    }
}

#[test]
fn test_widget_field_type_variants() {
    // Just verify construction works for all variants
    let _ = WidgetFieldType::Text;
    let _ = WidgetFieldType::Button;
    let _ = WidgetFieldType::Signature;
    let _ = WidgetFieldType::Unknown;
}

// =========================================================================
// quad_points extended tests
// =========================================================================

// =========================================================================
// Clone, Copy, Debug trait verification
// =========================================================================

#[test]
fn test_annotation_subtype_clone_copy() {
    let subtype = AnnotationSubtype::Highlight;
    let cloned = subtype;
    assert_eq!(subtype, cloned); // Copy trait
}

#[test]
fn test_annotation_subtype_debug() {
    let debug = format!("{:?}", AnnotationSubtype::ThreeD);
    assert!(debug.contains("ThreeD"));
}

#[test]
fn test_annotation_subtype_hash() {
    use std::collections::HashSet;
    let mut set = HashSet::new();
    set.insert(AnnotationSubtype::Text);
    set.insert(AnnotationSubtype::Link);
    set.insert(AnnotationSubtype::Text); // Duplicate
    assert_eq!(set.len(), 2);
}
