use super::*;

// ==========================================================================
// Adobe-Arabic-1 / Adobe-Persian-1 /Ordering routing
// ==========================================================================

// ==========================================================================
// Adobe Glyph List §6 + synthetic-name patterns (v0.3.54 an earlier report)
// ==========================================================================
// Covers Priority 3c of the §9.10.2 fallback chain: PostScript glyph names
// coming from the embedded font program's `post` (TrueType) or `charset`
// (CFF) table get mapped to Unicode via AGL exact match, then `uniXXXX`,
// then `uXXXXX`. Used by the new `embedded_glyph_name` lookup in
// `font_dict.rs` to recover bullets and `fi`/`fl` ligatures on Identity-H
// subset fonts without a `CIDToGIDMap`.

/// The pieces of large brackets, braces and integrals, which the Adobe
/// Glyph List puts in Adobe's private use area, read as the characters
/// Unicode encodes for them, and so do the serif and sans-serif ©®™.
#[test]
fn test_glyph_names_of_bracket_and_brace_pieces_read_as_their_characters() {
    for (name, ch) in [
        ("parenlefttp", '\u{239B}'),
        ("bracketrightbt", '\u{23A6}'),
        ("bracelefttp", '\u{23A7}'),
        ("braceex", '\u{23AA}'),
        ("integralex", '\u{23AE}'),
        ("arrowvertex", '\u{23D0}'),
        ("copyrightsans", '\u{00A9}'),
        ("trademarkserif", '\u{2122}'),
    ] {
        assert_eq!(glyph_name_to_unicode(name), Some(ch.to_string()), "{name}");
    }
}

#[test]
fn glyph_name_to_unicode_agl_exact_match() {
    // Canonical AGL entries — the bullet/ligature cases that motivate an earlier report.
    assert_eq!(glyph_name_to_unicode("bullet"), Some("\u{2022}".to_string()));
    assert_eq!(glyph_name_to_unicode("fi"), Some("\u{FB01}".to_string()));
    assert_eq!(glyph_name_to_unicode("fl"), Some("\u{FB02}".to_string()));
    // Sanity: ASCII names.
    assert_eq!(glyph_name_to_unicode("A"), Some("A".to_string()));
    assert_eq!(glyph_name_to_unicode("space"), Some(" ".to_string()));
}

#[test]
#[allow(non_snake_case)]
fn glyph_name_to_unicode_uniXXXX_synth() {
    // Per AGL §6, `uni` + 4 hex digits = U+XXXX.
    assert_eq!(glyph_name_to_unicode("uni2022"), Some("\u{2022}".to_string()));
    assert_eq!(glyph_name_to_unicode("uniFB01"), Some("\u{FB01}".to_string()));
    assert_eq!(glyph_name_to_unicode("uni00E9"), Some("é".to_string()));
    // 3 or 5 hex digits → not the uniXXXX pattern, fall through.
    assert_eq!(glyph_name_to_unicode("uni202"), None);
    assert_eq!(glyph_name_to_unicode("uni20221"), None);
    // Non-hex chars → reject.
    assert_eq!(glyph_name_to_unicode("uniGGGG"), None);
}

#[test]
#[allow(non_snake_case)]
fn glyph_name_to_unicode_uXXXXX_synth() {
    // `u` + 4..6 hex digits = U+XXXXX (BMP + SMP + SIP, no surrogates).
    assert_eq!(glyph_name_to_unicode("u2022"), Some("\u{2022}".to_string()));
    assert_eq!(glyph_name_to_unicode("u1F600"), Some("\u{1F600}".to_string())); // 😀 (SMP)
                                                                                // Surrogate codepoint → reject.
    assert_eq!(glyph_name_to_unicode("uD800"), None);
    // Beyond 0x10FFFF → reject (7 hex digits also out of allowed length).
    assert_eq!(glyph_name_to_unicode("u110000"), None);
    // 3 hex digits or 7 hex digits → fall through.
    assert_eq!(glyph_name_to_unicode("u20"), None);
    assert_eq!(glyph_name_to_unicode("u1F60000"), None);
}

#[test]
fn glyph_name_to_unicode_variant_suffix_stripped() {
    // Subset fonts often use `.alt`, `.sc`, `.001`, etc. as stylistic variant
    // markers. The base name before the dot is the canonical glyph; the
    // codepoint is what we want for extraction.
    assert_eq!(glyph_name_to_unicode("A.sc"), Some("A".to_string()));
    assert_eq!(glyph_name_to_unicode("bullet.alt"), Some("\u{2022}".to_string()));
    assert_eq!(glyph_name_to_unicode("fi.001"), Some("\u{FB01}".to_string()));
    // Unknown base name → still None.
    assert_eq!(glyph_name_to_unicode("xyzzy.sc"), None);
}

#[test]
fn glyph_name_to_unicode_unknown_or_control() {
    // Not in AGL, not a synth pattern.
    assert_eq!(glyph_name_to_unicode(""), None);
    assert_eq!(glyph_name_to_unicode(".notdef"), None);
    assert_eq!(glyph_name_to_unicode("xyzzy"), None);
    // uniXXXX for a control char → reject (not useful as text).
    assert_eq!(glyph_name_to_unicode("uni0007"), None); // BEL
}

// ===== Tests for Predefined CMap Support (an earlier report Sub-category 3) =====
