//! Character-to-Unicode mapping with priority-based fallback chain.
//!
//! Implements ISO 32000-1:2008 Section 9.10.2 Character-to-Unicode Mapping Priorities:
//! 1. ToUnicode CMap (highest priority)
//! 2. Adobe Glyph List (fallback 1)
//! 3. Predefined CMaps (fallback 2) -- CID-to-Unicode for CJK character collections
//! 4. ActualText attribute (fallback 3)
//! 5. Font encoding (lowest priority)
//!
//! This module provides a unified interface for character mapping that respects
//! the spec-defined priority order.

use super::adobe_glyph_list::ADOBE_GLYPH_LIST;

/// Look up a PostScript glyph name and return its Unicode codepoint string.
///
/// Per [Adobe Glyph List Specification §6](https://github.com/adobe-type-tools/agl-specification),
/// the conversion proceeds in three steps:
///
/// 1. **AGL exact match** — `"bullet"` → U+2022, `"fi"` → U+FB01, `"space"` → U+0020, etc.
/// 2. **`uniXXXX` synthetic pattern** — exactly four ASCII hex digits (any case) map to U+XXXX.
/// 3. **`uXXXXX` synthetic pattern** — four to six ASCII hex digits (any case, BMP + SMP) map
///    to U+XXXXX (0x0000..=0x10FFFF, excluding surrogates).
///
/// Used as the §9.10.2 Priority 3c fallback when:
/// - the PDF's `ToUnicode` CMap doesn't cover a code (Priority 1 miss),
/// - the font's TrueType `cmap` table doesn't cover the glyph (Priority 4 miss),
/// - and we have the embedded font program's `post` table glyph name for the GID.
///
/// This is what pdf.js, MuPDF, and PDFBox 3.x use as the last name-based step
/// before falling back to CID-as-Unicode. Documented in
/// `docs/releases/plans/v0.3.54/research-tounicode-fallback-chain.md`.
pub(crate) fn glyph_name_to_unicode(glyph_name: &str) -> Option<String> {
    // 1) AGL exact match — covers "bullet", "fi", "fl", "ffi", "ffl", "endash", etc.
    if let Some(&ch) = ADOBE_GLYPH_LIST.get(glyph_name) {
        return Some(ch.to_string());
    }

    // Some font producers append `.altN` / `.sc` / `.001` style variants to the
    // canonical glyph name to disambiguate stylistic alternates (small caps,
    // alternative shapes, OpenType feature variants). Strip the suffix and try
    // again — the base codepoint is what we want for extraction.
    if let Some(dot_idx) = glyph_name.find('.') {
        let base = &glyph_name[..dot_idx];
        if !base.is_empty() {
            if let Some(&ch) = ADOBE_GLYPH_LIST.get(base) {
                return Some(ch.to_string());
            }
        }
    }

    // 2) `uniXXXX` synthetic — exactly four hex digits, BMP only.
    if let Some(hex) = glyph_name.strip_prefix("uni") {
        if hex.len() == 4 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
            if let Ok(cp) = u32::from_str_radix(hex, 16) {
                if let Some(c) = char::from_u32(cp) {
                    // Reject surrogates and control chars (unprintable as text).
                    if !c.is_control() {
                        return Some(c.to_string());
                    }
                }
            }
        }
    }

    // 3) `uXXXXX` synthetic — 4 to 6 hex digits, BMP + SMP + SIP.
    if let Some(hex) = glyph_name.strip_prefix('u') {
        if (4..=6).contains(&hex.len()) && hex.chars().all(|c| c.is_ascii_hexdigit()) {
            if let Ok(cp) = u32::from_str_radix(hex, 16) {
                // 0x0000..=0x10FFFF and not in the surrogate range.
                if (cp <= 0x10FFFF) && !(0xD800..=0xDFFF).contains(&cp) {
                    if let Some(c) = char::from_u32(cp) {
                        if !c.is_control() {
                            return Some(c.to_string());
                        }
                    }
                }
            }
        }
    }

    None
}

#[cfg(test)]
#[path = "_tests/character_mapper__internal_tests.rs"]
mod internal_tests;
