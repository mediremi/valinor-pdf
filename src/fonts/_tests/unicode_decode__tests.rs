use super::*;
/// The subset tag is six uppercase letters and `+` (§9.6.4); anything
/// else is part of the name.
#[test]
fn test_strip_subset_tag_removes_only_a_six_letter_tag() {
    assert_eq!(strip_subset_tag("GBKQRS+SerifText-Regular"), "SerifText-Regular");
    assert_eq!(strip_subset_tag("ABCDEF+FangSong_GB2312"), "FangSong_GB2312");
    assert_eq!(strip_subset_tag("GBK+Song"), "GBK+Song");
    assert_eq!(strip_subset_tag("abcdef+Times"), "abcdef+Times");
    assert_eq!(strip_subset_tag("ABCDEF+"), "ABCDEF+");
    assert_eq!(strip_subset_tag("Times-Roman"), "Times-Roman");
}

/// UTF-8-CMap codes are lead-byte-width segmented; an invalid lead byte
/// consumes exactly one byte, and a truncated tail clamps rather than
/// stalling the scan.
#[test]
fn utf8_codes_segments_by_lead_byte_width() {
    let bytes = [
        0x41, // 1-byte
        0xC3, 0xA9, // 2-byte
        0xE4, 0xB8, 0xAD, // 3-byte
        0xF0, 0x9F, 0x98, 0x80, // 4-byte
        0x80, // invalid lead: one byte
        0xE4, 0xB8, // truncated 3-byte tail: clamps to the 2 bytes left
    ];
    let codes: Vec<u32> = utf8_codes(&bytes).collect();
    assert_eq!(codes, vec![0x41, 0xC3A9, 0xE4B8AD, 0xF09F_9880, 0x80, 0xE4B8]);
}

/// A control code the font maps to nothing is no text; tab and printable
/// codes fall back to themselves.
#[test]
fn test_unmapped_control_code_is_no_text() {
    for code in [0x00u32, 0x0A, 0x0D, 0x1F, 0x7F] {
        assert_eq!(unmapped_code_text(code), "", "{code:#04x}");
    }
    assert_eq!(unmapped_code_text(0x09), "\t");
    assert_eq!(unmapped_code_text(0x41), "A");
    assert_eq!(unmapped_code_text(0x20AC), "\u{20AC}");
}

/// `fallback_char_to_unicode` is the identity on every valid scalar value.
///
/// It carried 100 explicit arms — roughly 160 lines — every one of which
/// mapped a code to the character that code already *is*, computing what
/// the fall-through computes. Verified mechanically across all 100 before
/// deleting them: 100 arms, 100 identities, none differing.
///
/// This is the test that makes the deletion safe. It is not red on the
/// unfixed tree and should not be: a deletion's guarantee is that nothing
/// moves, so the assertion is the invariant the arms were redundant with,
/// and it holds equally before and after. Keeping it means a future arm
/// that is *not* an identity has to justify itself against a failing test.
///
/// **Two codes left the sample when the noncharacter fix landed** — 0xFFFF and 0x10FFFF,
/// both noncharacters, both previously asserted here to decode to
/// themselves. They are the defect this test used to pin, and they are now
/// pinned the other way by
/// `test_a_noncharacter_code_does_not_reach_output`. The scalar range's
/// upper end is covered by U+10FFFD instead, which is the highest scalar
/// that is not a noncharacter.
#[test]
fn test_fallback_is_the_identity_on_every_valid_scalar() {
    // Every code the arms covered, plus the boundaries of each range the
    // fall-through distinguishes.
    let sample = (0x20u32..=0x7E)
        .chain(0xA0..=0x2FF)
        .chain(0x2000..=0x20CF)
        .chain([0xD7FF, 0xE000, 0xF8FF, 0xFFFD, 0x10000, 0x10FFFD]);
    for code in sample {
        let Some(expected) = char::from_u32(code) else {
            continue;
        };
        assert_eq!(
            fallback_char_to_unicode(code),
            expected.to_string(),
            "U+{code:04X} must decode to itself"
        );
    }
}

/// A Unicode noncharacter must not reach output.
///
/// `char::from_u32` returns `Some` for all 66 of them — Rust's `char` is a
/// scalar value, which excludes surrogates and anything above U+10FFFF and
/// nothing else — so before the guard they decoded to themselves and were
/// emitted as ordinary text. XML 1.0's `Char` production excludes them from
/// character data, so **one of them makes the whole `.html` surface
/// unparseable by any conforming XML reader**: the damage is to the
/// document, not to the glyph.
///
/// The three shapes the range takes are all covered: the contiguous
/// Arabic-presentation run, the two at the top of the BMP, and the pair at
/// the top of each of the 16 supplementary planes.
#[test]
fn test_a_noncharacter_code_does_not_reach_output() {
    let cases = [
        (0xFDD0u32, "first of the contiguous run"),
        (0xFDEF, "last of the contiguous run"),
        (0xFFFE, "BMP, byte-order-mark reverse"),
        (0xFFFF, "BMP, the reported one"),
        (0x1FFFE, "plane 1"),
        (0x1FFFF, "plane 1"),
        (0x10FFFE, "plane 16, the last two scalars"),
        (0x10FFFF, "plane 16, the last two scalars"),
    ];
    for (code, label) in cases {
        assert!(
            char::from_u32(code).is_some(),
            "premise: U+{code:04X} IS a scalar value, which is why it got \
                 this far ({label})"
        );
        assert_eq!(
            fallback_char_to_unicode(code),
            "?",
            "U+{code:04X} is a Unicode noncharacter and must not be emitted \
                 as text ({label})"
        );
    }
}

/// The counter-case. U+FFFD REPLACEMENT CHARACTER sits next to the
/// noncharacters numerically and is the opposite of one: assigned,
/// interchangeable, and the character this crate emits to *say* a code was
/// unmappable. A predicate written as a range rather than as the two
/// Unicode rules would swallow it and erase that distinction.
#[test]
fn test_the_replacement_character_is_still_allowed() {
    for code in [0xFFFCu32, 0xFFFD] {
        assert_eq!(
            fallback_char_to_unicode(code),
            char::from_u32(code).unwrap().to_string(),
            "U+{code:04X} is an assigned character, not a noncharacter"
        );
    }
}

/// The surrogate range is not a scalar value, so there is no character to
/// return. §7.9.2.2 encodes text as UTF-16BE, where a lone surrogate is
/// malformed; the fall-through answers "?" rather than inventing one.
#[test]
fn test_lone_surrogate_has_no_character() {
    for code in [0xD800u32, 0xDBFF, 0xDC00, 0xDFFF] {
        assert_eq!(
            fallback_char_to_unicode(code),
            "?",
            "U+{code:04X} is a surrogate and not a scalar value"
        );
    }
}

/// Above the Unicode maximum there is likewise nothing to return.
#[test]
fn test_code_past_the_unicode_maximum_has_no_character() {
    assert_eq!(fallback_char_to_unicode(0x110000), "?");
    assert_eq!(fallback_char_to_unicode(u32::MAX), "?");
}

/// The property the 100 deleted identity arms were redundant with.
///
/// `fallback_char_to_unicode` carried 100 explicit arms — about 160 lines —
/// each mapping a code to the character that code already is. All were
/// verified identical to the fall-through and deleted in `5420d3b1`, and
/// the comment left at the deletion site says this test pins the property.
///
/// **It did not exist.** `grep -rn
/// the_fallback_is_the_identity_on_every_valid_scalar` returned one hit —
/// that comment. The deletion was correct; for a while its justification
/// pointed at nothing. Same shape as a note claiming a defect is guarded by
/// a test that does not cover it.
///
/// It lives here, beside the tests that already call this function
/// directly, rather than as an integration test. An integration fixture
/// cannot reach it for most of the range: `resolve_char` calls the fallback
/// only when `FontInfo::char_to_unicode` returns `None`, and a Type0 font
/// resolves the interesting codes through CID-as-Unicode first. A fixture
/// written that way passed with an arm deliberately broken — it never
/// reached the code at all.
///
/// The two exceptions are asserted, not assumed. A bare identity over the
/// scalar range would be **false**: noncharacters are scalar values that
/// Stopped emitting.
#[test]
fn test_the_fallback_is_the_identity_on_every_valid_scalar() {
    // Sample every plane's assigned space plus the populations the deleted
    // arms drew from: Latin, Latin-1, Greek, Cyrillic, Hebrew, punctuation,
    // currency, arrows, maths, symbols, CJK, fullwidth, and astral.
    let cases: [u32; 20] = [
        0x0041, 0x007A, 0x00C4, 0x00FF, 0x0141, 0x03A9, 0x0416, 0x05D0, 0x2013, 0x201C, 0x20AC,
        0x2192, 0x2211, 0x266B, 0x4E2D, 0xFF21, 0xE000, 0xF8FF, 0x1F600, 0x10FFFD,
    ];
    for code in cases {
        let expected = char::from_u32(code).expect("a valid scalar value");
        assert_eq!(
            fallback_char_to_unicode(code),
            expected.to_string(),
            "U+{code:04X} must decode to itself; 100 arms were deleted on \
                 that basis"
        );
    }
}

/// The first exception: a surrogate is not a scalar value, so the identity
/// does not apply and the fallback says so.
#[test]
fn test_the_fallback_rejects_a_non_scalar() {
    for code in [0xD800u32, 0xDFFF, 0x110000, u32::MAX] {
        assert_eq!(
            fallback_char_to_unicode(code),
            "?",
            "U+{code:04X} is not a Unicode scalar value"
        );
    }
}

/// The second exception, and the one a bare identity test would get wrong:
/// the 66 noncharacters *are* scalar values, and a fix stopped them
/// reaching a caller.
#[test]
fn test_the_fallback_does_not_emit_a_noncharacter() {
    for code in [0xFFFE_u32, 0xFFFF, 0xFDD0, 0xFDEF, 0x1FFFE, 0x10FFFF] {
        assert!(
            char::from_u32(code).is_some() || code == 0xD800,
            "premise: U+{code:04X} is a scalar value, so only the \
                 noncharacter rule can exclude it"
        );
        assert_eq!(
            fallback_char_to_unicode(code),
            "?",
            "U+{code:04X} is a Unicode noncharacter and must not be \
                 emitted"
        );
    }
}
