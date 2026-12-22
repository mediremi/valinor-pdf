use super::*;

#[test]
fn test_boundary_score_ordering() {
    // Sentence-ending > Enumeration > Bracket > Other
    assert!(
        get_cjk_punctuation_boundary_score(0x3002, None)
            > get_cjk_punctuation_boundary_score(0x3001, None)
    );
    assert!(
        get_cjk_punctuation_boundary_score(0x3001, None)
            > get_cjk_punctuation_boundary_score(0xFF08, None)
    );
    assert!(
        get_cjk_punctuation_boundary_score(0xFF08, None)
            > get_cjk_punctuation_boundary_score(0x30FB, None)
    );
}

#[test]
fn test_text_density_score_multiplier_low() {
    assert_eq!(TextDensity::Low.score_multiplier(), 0.6);
}

#[test]
fn test_text_density_score_multiplier_medium() {
    assert_eq!(TextDensity::Medium.score_multiplier(), 1.0);
}

#[test]
fn test_text_density_score_multiplier_high() {
    assert_eq!(TextDensity::High.score_multiplier(), 1.4);
}

#[test]
fn test_punctuation_score_with_density_low() {
    // Ideographic full stop normally scores 1.0
    // With low density (0.6×), becomes 0.6
    let base_score = get_base_punctuation_score(0x3002);
    assert_eq!(base_score, 1.0);

    let adjusted = get_cjk_punctuation_boundary_score(0x3002, Some(TextDensity::Low));
    assert!((adjusted - 0.6).abs() < 0.01);
}

#[test]
fn test_punctuation_score_with_density_medium() {
    // Medium density should not change the score
    let base_score = get_base_punctuation_score(0x3002);
    let adjusted = get_cjk_punctuation_boundary_score(0x3002, Some(TextDensity::Medium));
    assert_eq!(adjusted, base_score);
}

#[test]
fn test_punctuation_score_with_density_high() {
    // Angle bracket normally scores 0.8
    // With high density (1.4×), becomes 1.12
    let adjusted = get_cjk_punctuation_boundary_score(0x3008, Some(TextDensity::High));
    assert!((adjusted - 1.12).abs() < 0.01);
}

#[test]
fn test_punctuation_score_enumeration_with_density_low() {
    // Ideographic comma normally scores 0.9
    // With low density (0.6×), becomes 0.54
    let adjusted = get_cjk_punctuation_boundary_score(0x3001, Some(TextDensity::Low));
    assert!((adjusted - 0.54).abs() < 0.01);
}

#[test]
fn test_punctuation_score_enumeration_with_density_high() {
    // Ideographic comma normally scores 0.9
    // With high density (1.4×), becomes 1.26
    let adjusted = get_cjk_punctuation_boundary_score(0x3001, Some(TextDensity::High));
    assert!((adjusted - 1.26).abs() < 0.01);
}

#[test]
fn test_punctuation_score_without_density() {
    // Should use base score when density is None
    let score_with_none = get_cjk_punctuation_boundary_score(0x3002, None);
    let base_score = get_base_punctuation_score(0x3002);
    assert_eq!(score_with_none, base_score);
}

#[test]
fn test_bracket_scores_all_densities() {
    // Bracket punctuation (0.8) should scale correctly with all densities
    let low = get_cjk_punctuation_boundary_score(0xFF08, Some(TextDensity::Low));
    let medium = get_cjk_punctuation_boundary_score(0xFF08, Some(TextDensity::Medium));
    let high = get_cjk_punctuation_boundary_score(0xFF08, Some(TextDensity::High));

    assert!((low - 0.48).abs() < 0.01); // 0.8 * 0.6
    assert!((medium - 0.8).abs() < 0.01); // 0.8 * 1.0
    assert!((high - 1.12).abs() < 0.01); // 0.8 * 1.4
}
