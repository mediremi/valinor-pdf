use super::*;

#[test]
fn test_normalize_whitespace_reduces_excessive_blanks() {
    let input = "Line 1\n\n\n\n\n\n\n\nLine 2";
    let output = normalize_whitespace(input);
    assert_eq!(output, "Line 1\n\n\nLine 2");
    assert!(!output.contains("\n\n\n\n")); // No 4+ consecutive newlines
}

#[test]
fn test_normalize_whitespace_preserves_single_and_double_blanks() {
    let input = "A\nB\n\nC\n\n\nD";
    let output = normalize_whitespace(input);
    assert_eq!(output, "A\nB\n\nC\n\n\nD");
}

#[test]
fn test_normalize_whitespace_handles_no_blanks() {
    let input = "Line 1\nLine 2\nLine 3";
    let output = normalize_whitespace(input);
    assert_eq!(output, input);
}
