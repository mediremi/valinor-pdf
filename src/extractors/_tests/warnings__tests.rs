/// A panic inside the scope leaves the thread's setting as it was.
#[test]
fn test_a_panic_in_the_thread_sink_scope_restores_the_setting() {
    assert!(!super::document_warnings_go_to_thread_sink());
    let caught = std::panic::catch_unwind(|| {
        super::with_document_warnings_on_thread_sink(|| panic!("a page panics"))
    });
    assert!(caught.is_err());
    assert!(!super::document_warnings_go_to_thread_sink());
}

use super::*;

#[test]
fn category_as_str_stable() {
    assert_eq!(WarningCategory::SpecViolation.as_str(), "spec_violation");
    assert_eq!(WarningCategory::ToUnicodeMissing.as_str(), "to_unicode_missing");
    assert_eq!(WarningCategory::OperatorCapExceeded.as_str(), "operator_cap_exceeded");
}
