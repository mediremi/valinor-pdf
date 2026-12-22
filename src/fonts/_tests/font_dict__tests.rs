use super::*;

/// A rotated /FontMatrix advances nothing along x; a singular or
/// malformed one falls back to the standard 1/1000 em.
#[test]
fn test_type3_font_matrix_a_degenerate_matrices() {
    let dict = |m: Vec<Object>| {
        let mut d = HashMap::new();
        d.insert("FontMatrix".to_string(), Object::Array(m));
        d
    };
    let r = |v: f64| Object::Real(v);
    assert_eq!(
        type3_font_matrix_a(&dict(vec![r(0.01), r(0.0), r(0.0), r(0.01), r(0.0), r(0.0)])),
        0.01
    );
    assert_eq!(
        type3_font_matrix_a(&dict(vec![r(0.0), r(0.001), r(-0.001), r(0.0), r(0.0), r(0.0)])),
        0.0
    );
    assert_eq!(type3_font_matrix_a(&dict(vec![r(0.0); 6])), 0.001);
    assert_eq!(type3_font_matrix_a(&dict(vec![r(0.0), r(0.0), r(f64::NAN), r(1.0)])), 0.001);
    assert_eq!(type3_font_matrix_a(&HashMap::new()), 0.001);
}

/// A Type 3 font's glyph height per unit of font size is its box's
/// height under the matrix's vertical scale, and only where the matrix
/// is not the standard 1/1000 em (§9.6.5).
#[test]
fn test_a_type3_fonts_glyph_height_is_its_box_under_its_matrix() {
    let dict = |m: Vec<f64>, bbox: Vec<f64>| {
        let mut d = HashMap::new();
        d.insert(
            "FontMatrix".to_string(),
            Object::Array(m.into_iter().map(Object::Real).collect()),
        );
        d.insert(
            "FontBBox".to_string(),
            Object::Array(bbox.into_iter().map(Object::Real).collect()),
        );
        d
    };
    let h = type3_glyph_height(&dict(
        vec![1.0, 0.0, 0.0, -1.0, 0.0, 0.0],
        vec![-2.0, -20.0, 93.0, 62.0],
    ));
    assert_eq!(h, Some(82.0));
    assert_eq!(
        type3_glyph_height(&dict(
            vec![0.001, 0.0, 0.0, 0.001, 0.0, 0.0],
            vec![0.0, -200.0, 900.0, 800.0]
        )),
        None,
        "the standard matrix keeps the font size as the em"
    );
    assert_eq!(
        type3_glyph_height(&dict(vec![1.0, 0.0, 0.0, 1.0, 0.0, 0.0], vec![0.0, 5.0, 9.0, 5.0])),
        None,
        "an empty box gives no height"
    );
    assert_eq!(
        type3_glyph_height(&dict(vec![0.0, 1.0, -1.0, 0.0, 0.0, 0.0], vec![0.0, 0.0, 9.0, 9.0])),
        None,
        "a rotated matrix gives no height"
    );
}

/// FixedPitch on a CID descriptor survives only when the widths are known to
/// be uniform: equal stated widths, or no `/W` key at all with a stated `/DW`.
/// A `/W` that is present yet empty or unusable leaves them unknown.
#[test]
fn test_cid_descendant_flags_keep_fixed_pitch_only_for_known_uniform_widths() {
    const FIXED: i32 = 1;
    let none: Option<&HashMap<u16, f32>> = None;
    // No /W key, /DW stated: uniform.
    assert_eq!(FontInfo::cid_descendant_flags(FIXED, none, true, true), FIXED);
    // /W present but unusable, /DW stated: unknown, so not uniform.
    assert_eq!(FontInfo::cid_descendant_flags(FIXED, none, true, false), 0);
    // No /W key and no /DW: nothing is stated.
    assert_eq!(FontInfo::cid_descendant_flags(FIXED, none, false, true), 0);
    // Equal stated widths: uniform whatever the other inputs say.
    let equal: HashMap<u16, f32> = [(1, 600.0), (2, 600.0)].into_iter().collect();
    assert_eq!(FontInfo::cid_descendant_flags(FIXED, Some(&equal), false, false), FIXED);
    let mixed: HashMap<u16, f32> = [(1, 500.0), (2, 1000.0)].into_iter().collect();
    assert_eq!(FontInfo::cid_descendant_flags(FIXED, Some(&mixed), true, true), 0);
}

/// Every spelling of an Identity encoding parses to `Encoding::Identity`.
///
/// This is the invariant the deleted second copy of the CID→Unicode
/// fallback depended on being false. `char_to_unicode_uncached` used to
/// carry an `Encoding::Standard("Identity-H")` arm alongside the
/// `Encoding::Identity` one, and every hardening measure — the
/// `char_code <= 0xFFFF` bound, the ToUnicode-usability gate, the ordering
/// check, the `post`-table fallback — landed in the live copy only, because
/// the other one never ran on a real document. Its tests did run, though,
/// because they built the variant by hand. That is the mechanism: not
/// four divergences to patch, but a copy the tests kept alive.
///
/// Pinning it here is what lets the arm stay deleted. If a future
/// `parse_encoding` ever produced `Encoding::Standard("Identity-H")` again,
/// the fallback for that font would silently become "no arm matched"
/// rather than the hardened path, and this test is the only thing that
/// would say so.
#[test]
fn every_identity_spelling_parses_to_the_identity_variant() {
    let doc = PdfDocument::from_bytes(minimal_pdf()).expect("fixture parses");

    for name in ["Identity-H", "Identity-V"] {
        let (enc, _, _) =
            FontInfo::parse_encoding(&Object::Name(name.to_string()), &doc, None).expect("parse");
        assert!(
            matches!(enc, Encoding::Identity),
            "/{name} as an encoding name must parse to Encoding::Identity, \
                 got {enc:?}"
        );

        // The same name arriving as a CMap stream's /CMapName.
        let mut dict = HashMap::new();
        dict.insert("CMapName".to_string(), Object::Name(name.to_string()));
        let (enc, _, _) =
            FontInfo::parse_encoding(&Object::Dictionary(dict), &doc, None).expect("parse");
        assert!(
            matches!(enc, Encoding::Identity),
            "/CMapName /{name} must parse to Encoding::Identity, got {enc:?}"
        );
    }

    // The counter-case: a name that is *not* an Identity CMap must still
    // reach `Encoding::Standard`, or the assertion above would hold for a
    // parser that returned `Identity` for everything.
    let (enc, _, _) =
        FontInfo::parse_encoding(&Object::Name("WinAnsiEncoding".to_string()), &doc, None)
            .expect("parse");
    assert!(
        matches!(enc, Encoding::Standard(ref n) if n == "WinAnsiEncoding"),
        "got {enc:?}"
    );
}

/// A one-page PDF, for the parser calls that need a document but not a
/// font.
fn minimal_pdf() -> Vec<u8> {
    let objects: Vec<&[u8]> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 10 10] >>",
    ];
    let mut pdf = b"%PDF-1.7\n".to_vec();
    let mut offs = Vec::new();
    for (i, b) in objects.iter().enumerate() {
        offs.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        pdf.extend_from_slice(b);
        pdf.extend_from_slice(b"\nendobj\n");
    }
    let x = pdf.len();
    let n = objects.len() + 1;
    pdf.extend_from_slice(format!("xref\n0 {n}\n0000000000 65535 f \n").as_bytes());
    for o in &offs {
        pdf.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!("trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{x}\n%%EOF\n").as_bytes(),
    );
    pdf
}

#[test]
fn cipher_discriminator_flags_disagreeing_builtin_encoding() {
    // A subset cipher: ASCII-letter codes resolve to unrelated glyphs, so
    // they disagree with WinAnsi on every overlapping code (0/N agree).
    let cipher: HashMap<u8, char> = [(b'A', 'ñ'), (b'B', 'k'), (b'C', 'º'), (b'D', 'p')]
        .into_iter()
        .collect();
    assert!(builtin_encoding_looks_like_cipher(&cipher, "WinAnsiEncoding"));
}

#[test]
fn cipher_discriminator_keeps_mostly_agreeing_builtin_encoding() {
    // A real text encoding: agrees with the named base on most codes (a
    // single non-standard slot is not enough to look like a cipher).
    let real: HashMap<u8, char> = [(b'A', 'A'), (b'B', 'B'), (b'C', 'C'), (0xCA, ' ')]
        .into_iter()
        .collect();
    assert!(!builtin_encoding_looks_like_cipher(&real, "WinAnsiEncoding"));
}

#[test]
fn cipher_discriminator_no_overlap_is_not_a_cipher() {
    // No codes overlap the named base's mapped range → no evidence → not a
    // cipher (preserve the prior overlay behaviour).
    let empty: HashMap<u8, char> = HashMap::new();
    assert!(!builtin_encoding_looks_like_cipher(&empty, "WinAnsiEncoding"));
}

#[test]
fn test_standard_encoding_ascii() {
    assert_eq!(standard_encoding_lookup("WinAnsiEncoding", b'A'), Some("A".to_string()));
    assert_eq!(standard_encoding_lookup("WinAnsiEncoding", b'Z'), Some("Z".to_string()));
    assert_eq!(standard_encoding_lookup("WinAnsiEncoding", b'0'), Some("0".to_string()));
}

#[test]
fn test_standard_encoding_space() {
    assert_eq!(standard_encoding_lookup("WinAnsiEncoding", b' '), Some(" ".to_string()));
}

#[test]
fn test_encoding_clone() {
    let enc = Encoding::Standard("WinAnsiEncoding".to_string());
    let enc2 = enc.clone();
    match enc2 {
        Encoding::Standard(name) => assert_eq!(name, "WinAnsiEncoding"),
        _ => panic!("Wrong encoding type"),
    }
}

/// A decimal glyph name is read as a character code only where it can be
/// one: a simple font's codes are one byte, so `/3001` and `/4100` name no
/// code and resolve to nothing, while `/65` is still `A`.
#[test]
fn test_a_decimal_glyph_name_past_one_byte_is_no_character_code() {
    assert_eq!(glyph_name_to_unicode("65"), Some('A'));
    assert_eq!(glyph_name_to_unicode("233"), Some('é'));
    assert_eq!(glyph_name_to_unicode("3001"), None);
    assert_eq!(glyph_name_to_unicode("4100"), None);
    assert_eq!(glyph_name_to_unicode("256"), None);
}

#[test]
fn test_glyph_name_to_unicode_basic() {
    assert_eq!(glyph_name_to_unicode("A"), Some('A'));
    assert_eq!(glyph_name_to_unicode("a"), Some('a'));
    assert_eq!(glyph_name_to_unicode("zero"), Some('0'));
    assert_eq!(glyph_name_to_unicode("nine"), Some('9'));
}

#[test]
fn test_glyph_name_to_unicode_punctuation() {
    assert_eq!(glyph_name_to_unicode("space"), Some(' '));
    assert_eq!(glyph_name_to_unicode("quotesingle"), Some('\''));
    assert_eq!(glyph_name_to_unicode("grave"), Some('`'));
    assert_eq!(glyph_name_to_unicode("hyphen"), Some('-'));
    // Official AGL: "minus" maps to U+2212 (MINUS SIGN), not U+002D (HYPHEN-MINUS)
    assert_eq!(glyph_name_to_unicode("minus"), Some('−'));
}

#[test]
fn test_glyph_name_to_unicode_special() {
    assert_eq!(glyph_name_to_unicode("bullet"), Some('•'));
    assert_eq!(glyph_name_to_unicode("dagger"), Some('†'));
    assert_eq!(glyph_name_to_unicode("daggerdbl"), Some('‡'));
    assert_eq!(glyph_name_to_unicode("ellipsis"), Some('…'));
    assert_eq!(glyph_name_to_unicode("emdash"), Some('—'));
    assert_eq!(glyph_name_to_unicode("endash"), Some('–'));
}

#[test]
fn test_glyph_name_to_unicode_quotes() {
    assert_eq!(glyph_name_to_unicode("quotesinglbase"), Some('‚'));
    assert_eq!(glyph_name_to_unicode("quotedblbase"), Some('„'));
    // Official AGL uses proper curly quotes, not straight quotes
    assert_eq!(glyph_name_to_unicode("quotedblleft"), Some('\u{201C}')); // LEFT DOUBLE QUOTATION MARK
    assert_eq!(glyph_name_to_unicode("quotedblright"), Some('\u{201D}')); // RIGHT DOUBLE QUOTATION MARK
    assert_eq!(glyph_name_to_unicode("quoteleft"), Some('\u{2018}'));
    assert_eq!(glyph_name_to_unicode("quoteright"), Some('\u{2019}'));
}

#[test]
fn test_glyph_name_to_unicode_accented() {
    assert_eq!(glyph_name_to_unicode("Aacute"), Some('Á'));
    assert_eq!(glyph_name_to_unicode("aacute"), Some('á'));
    assert_eq!(glyph_name_to_unicode("Ntilde"), Some('Ñ'));
    assert_eq!(glyph_name_to_unicode("ntilde"), Some('ñ'));
}

#[test]
fn test_glyph_name_to_unicode_currency() {
    assert_eq!(glyph_name_to_unicode("Euro"), Some('€'));
    assert_eq!(glyph_name_to_unicode("sterling"), Some('£'));
    assert_eq!(glyph_name_to_unicode("yen"), Some('¥'));
    assert_eq!(glyph_name_to_unicode("cent"), Some('¢'));
}

#[test]
fn test_glyph_name_to_unicode_ligatures() {
    assert_eq!(glyph_name_to_unicode("fi"), Some('ﬁ'));
    assert_eq!(glyph_name_to_unicode("fl"), Some('ﬂ'));
    assert_eq!(glyph_name_to_unicode("ffi"), Some('ﬃ'));
}

#[test]
fn test_glyph_name_to_unicode_uni_xxxx() {
    // Test uni format (4 hex digits)
    assert_eq!(glyph_name_to_unicode("uni0041"), Some('A'));
    assert_eq!(glyph_name_to_unicode("uni2022"), Some('•'));
}

#[test]
fn test_glyph_name_to_unicode_u_xxxx() {
    // Test u format (variable hex digits)
    assert_eq!(glyph_name_to_unicode("u0041"), Some('A'));
    assert_eq!(glyph_name_to_unicode("u2022"), Some('•'));
}

#[test]
fn test_glyph_name_to_unicode_unknown() {
    assert_eq!(glyph_name_to_unicode("unknownglyph"), None);
    assert_eq!(glyph_name_to_unicode(""), None);
}

/// Test CIDToGIDMap Identity mapping
/// Per PDF Spec ISO 32000-1:2008, Section 9.7.4.2
#[test]
fn test_cid_to_gid_identity() {
    let identity_map = CIDToGIDMap::Identity;

    // In identity mapping, CID == GID
    assert_eq!(identity_map.get_gid(0), 0);
    assert_eq!(identity_map.get_gid(100), 100);
    assert_eq!(identity_map.get_gid(0xFFFF), 0xFFFF);
}

/// Test CIDToGIDMap Explicit mapping
/// Verifies that explicit GID arrays are looked up correctly
#[test]
fn test_cid_to_gid_explicit() {
    // Create explicit mapping: CID 0→10, CID 1→20, CID 2→30
    let gid_array = vec![10, 20, 30];
    let explicit_map = CIDToGIDMap::Explicit(gid_array);

    assert_eq!(explicit_map.get_gid(0), 10);
    assert_eq!(explicit_map.get_gid(1), 20);
    assert_eq!(explicit_map.get_gid(2), 30);

    // Out of range → .notdef, not identity. Table 117
    // (`pdf.md:18622`) defines the stream only for the CIDs it covers, and
    // §9.7.6.3 (`pdf.md:19329`) substitutes the glyph for CID 0 when no
    // glyph exists. These two lines asserted the identity fallback, which
    // invented the mapping the producer declined to write and disagreed
    // with the renderer's own inline match.
    assert_eq!(explicit_map.get_gid(3), 0);
    assert_eq!(explicit_map.get_gid(100), 0);
}

// ==================================================================================
// Extended Latin AGL Fallback Tests
// ==================================================================================
// These tests verify that Type0 fonts with Identity CMap can recover unmapped
// characters using the Adobe Glyph List fallback for extended Latin characters
// (0x80-0xFF range).

#[test]
fn test_gid_to_glyph_name_ascii_range() {
    // Verify ASCII printable range (0x20-0x7E) is still working
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0x20), Some("space"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0x41), Some("A"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0x61), Some("a"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0x30), Some("zero"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0x7E), Some("asciitilde"));
}

#[test]
fn test_gid_to_glyph_name_windows1252_symbols() {
    // Test Windows-1252 extended symbols (0x80-0x9F range)
    // These are commonly found in Western European PDFs

    // Currency and special symbols
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0x80), Some("Euro"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0x83), Some("florin"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0x85), Some("ellipsis"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0x8C), Some("OE"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0x9C), Some("oe"));

    // Diacritical marks
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0x8A), Some("Scaron"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0x9A), Some("scaron"));

    // Smart quotes and dashes
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0x91), Some("quoteleft"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0x92), Some("quoteright"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0x93), Some("quotedblleft"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0x94), Some("quotedblright"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0x96), Some("endash"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0x97), Some("emdash"));
}

#[test]
fn test_gid_to_glyph_name_latin1_supplement() {
    // Test Latin-1 Supplement range (0xA0-0xFF)
    // These cover Western European languages (French, Spanish, German, etc.)

    // Currency and symbols
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xA2), Some("cent"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xA3), Some("sterling"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xA4), Some("currency"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xA5), Some("yen"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xA9), Some("copyright"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xAE), Some("registered"));

    // Math symbols
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xB0), Some("degree"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xB1), Some("plusminus"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xD7), Some("multiply"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xF7), Some("divide"));
}

#[test]
fn test_gid_to_glyph_name_uppercase_accented() {
    // Test uppercase Latin letters with diacritical marks
    // These are essential for French (accented A, E), Spanish (N with tilde), German (Umlaut)
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xC0), Some("Agrave"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xC1), Some("Aacute"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xC2), Some("Acircumflex"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xC3), Some("Atilde"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xC4), Some("Adieresis"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xC5), Some("Aring"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xC6), Some("AE"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xC7), Some("Ccedilla"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xD1), Some("Ntilde"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xD6), Some("Odieresis"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xDC), Some("Udieresis"));
}

#[test]
fn test_gid_to_glyph_name_lowercase_accented() {
    // Test lowercase Latin letters with diacritical marks
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xE0), Some("agrave"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xE1), Some("aacute"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xE2), Some("acircumflex"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xE3), Some("atilde"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xE4), Some("adieresis"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xE5), Some("aring"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xE6), Some("ae"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xE7), Some("ccedilla"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xF1), Some("ntilde"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xF6), Some("odieresis"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xFC), Some("udieresis"));
}

#[test]
fn test_gid_to_glyph_name_special_characters() {
    // Test ordinal indicators and special characters
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xAA), Some("ordfeminine"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xBA), Some("ordmasculine"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xB2), Some("twosuperior"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xB3), Some("threesuperior"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xB9), Some("onesuperior"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xBC), Some("onequarter"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xBD), Some("onehalf"));
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xBE), Some("threequarters"));
}

#[test]
fn test_gid_to_glyph_name_undefined_codes() {
    // Test that undefined codes in Windows-1252 return None
    // (0x81, 0x8D, 0x8F, 0x90, 0x9D are undefined)
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0x81), None);
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0x8D), None);
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0x8F), None);
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0x90), None);
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0x9D), None);
}

#[test]
fn test_gid_to_glyph_name_out_of_range() {
    // Test that GIDs outside supported ranges return None
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0x100), None);
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0x1000), None);
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xFFFF), None);
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0x0000), None);
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0x0001), None);
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0x001F), None);
}

#[test]
fn test_agl_fallback_euro_sign() {
    // Test that CID 0x80 (Euro sign) maps through AGL correctly
    // This is a real-world case: Type0 fonts without ToUnicode often need Euro mapping
    let glyph_name = FontInfo::gid_to_standard_glyph_name(0x80).expect("0x80 should map to Euro");
    assert_eq!(glyph_name, "Euro");

    // Verify the glyph exists in AGL
    assert!(ADOBE_GLYPH_LIST.get(glyph_name).is_some());

    // Verify it maps to the correct Unicode
    if let Some(&unicode_char) = ADOBE_GLYPH_LIST.get(glyph_name) {
        assert_eq!(unicode_char as u32, 0x20AC); // Euro sign U+20AC
    }
}

#[test]
fn test_agl_fallback_extended_latin_coverage() {
    // Test that all common extended Latin characters have AGL mappings
    // This ensures the implementation works end-to-end through AGL lookup
    let test_cases = vec![
        (0x80, "Euro", 0x20AC),           // Euro sign
        (0x82, "quotesinglbase", 0x201A), // Single low quote
        (0x83, "florin", 0x0192),         // f with hook
        (0x84, "quotedblbase", 0x201E),   // Double low quote
        (0x85, "ellipsis", 0x2026),       // Ellipsis
        (0xA9, "copyright", 0x00A9),      // Copyright
        (0xAE, "registered", 0x00AE),     // Registered
        (0xB0, "degree", 0x00B0),         // Degree
        (0xC1, "Aacute", 0x00C1),         // A acute
        (0xE1, "aacute", 0x00E1),         // a acute
    ];

    for (gid, expected_glyph, expected_unicode) in test_cases {
        // Step 1: GID -> Glyph name
        let glyph_name = FontInfo::gid_to_standard_glyph_name(gid as u16)
            .unwrap_or_else(|| panic!("GID 0x{:02X} should map to a glyph name", gid));
        assert_eq!(glyph_name, expected_glyph);

        // Step 2: Glyph name -> Unicode (via AGL)
        if let Some(&unicode_char) = ADOBE_GLYPH_LIST.get(glyph_name) {
            assert_eq!(unicode_char as u32, expected_unicode);
        } else {
            panic!("Glyph '{}' should exist in Adobe Glyph List", glyph_name);
        }
    }
}

#[test]
fn test_agl_fallback_priority_integration() {
    // Integration test: Verify AGL fallback would activate for unmapped Type0 CIDs
    // This simulates the Priority 5 fallback in char_to_unicode()
    //
    // Scenario:
    // 1. Type0 font with Identity-H CMap
    // 2. No ToUnicode CMap
    // 3. No TrueType cmap
    // 4. CID 0xC1 (Á - A with acute accent) - common in Spanish/French documents
    //
    // Expected: CID 0xC1 -> GID 0xC1 -> "Aacute" -> U+00C1

    let glyph_name =
        FontInfo::gid_to_standard_glyph_name(0xC1).expect("GID 0xC1 should map to Aacute");
    assert_eq!(glyph_name, "Aacute");

    // Verify AGL has the mapping
    assert!(ADOBE_GLYPH_LIST.get("Aacute").is_some());

    // Verify correct Unicode
    if let Some(&unicode_char) = ADOBE_GLYPH_LIST.get("Aacute") {
        let result = unicode_char.to_string();
        assert_eq!(unicode_char as u32, 0x00C1);
        assert!(!result.is_empty());
    }
}

// =============================================================================
// Type 0 /W Array (CID Width) Tests - PDF Spec 9.7.4.3
// =============================================================================

/// Fonts whose descriptors name one embedded program stream share the
/// program's bytes, decoded once for the document: per-page font
/// dictionaries of one face, each with its own `/Widths`, are common.
#[test]
fn test_fonts_naming_one_program_stream_share_its_decoded_bytes() {
    let program = b"\x00\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00";
    let mut pdf = b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
            2 0 obj\n<< /Type /Pages /Kids [] /Count 0 >>\nendobj\n\
            3 0 obj\n<< /Type /FontDescriptor /FontName /Sample /Flags 32 /FontFile2 4 0 R >>\nendobj\n"
        .to_vec();
    pdf.extend_from_slice(format!("4 0 obj\n<< /Length {} >>\nstream\n", program.len()).as_bytes());
    pdf.extend_from_slice(program);
    pdf.extend_from_slice(b"\nendstream\nendobj\ntrailer\n<< /Size 5 /Root 1 0 R >>\n%%EOF\n");
    let doc = crate::document::PdfDocument::from_bytes(pdf).unwrap();
    let font = |first: i64| {
        let dict: HashMap<String, Object> = [
            ("Type".to_string(), Object::Name("Font".to_string())),
            ("Subtype".to_string(), Object::Name("TrueType".to_string())),
            ("BaseFont".to_string(), Object::Name("Sample".to_string())),
            ("FirstChar".to_string(), Object::Integer(first)),
            ("LastChar".to_string(), Object::Integer(first)),
            ("Widths".to_string(), Object::Array(vec![Object::Integer(500)])),
            (
                "FontDescriptor".to_string(),
                Object::Reference(crate::object::ObjectRef::new(3, 0)),
            ),
        ]
        .into_iter()
        .collect();
        FontInfo::from_dict(&Object::Dictionary(dict), &doc).unwrap()
    };
    let (a, b) = (font(65), font(66));
    let (a, b) = (
        a.embedded_font_data.expect("a program"),
        b.embedded_font_data.expect("a program"),
    );
    assert_eq!(a.as_slice(), program.as_slice());
    assert!(Arc::ptr_eq(&a, &b), "each font decoded the program again");
    assert_eq!(
        doc.font_program_decodes
            .load(std::sync::atomic::Ordering::Relaxed),
        1
    );
}

/// The empty slots of a program are the glyphs whose `loca` entry
/// spans no bytes, read in the offset format `head` names.
#[test]
fn test_glyph_slots_count_the_loca_entries_that_span_no_bytes() {
    for long_offsets in [false, true] {
        let sparse = truetype_glyph_slots(&glyph_slot_program(6, &[1, 2], long_offsets));
        assert_eq!(
            sparse,
            Some(GlyphSlots {
                glyphs: 6,
                empty: 4
            }),
            "long {long_offsets}"
        );
        assert!(sparse.is_some_and(|s| s.kept_face_numbering()));
        let compact = truetype_glyph_slots(&glyph_slot_program(6, &[1, 2, 3, 4, 5], long_offsets));
        assert_eq!(
            compact,
            Some(GlyphSlots {
                glyphs: 6,
                empty: 1
            })
        );
        assert!(compact.is_some_and(|s| !s.kept_face_numbering()));
    }
    // Half empty is not most.
    let even = truetype_glyph_slots(&glyph_slot_program(4, &[1, 2], false)).expect("slots");
    assert!(!even.kept_face_numbering());
    // A program that is no TrueType program, or whose `loca` is short.
    assert_eq!(truetype_glyph_slots(&[0u8; 12]), None);
    let mut short = glyph_slot_program(6, &[1], false);
    // maxp is the last table: claim more glyphs than `loca` holds.
    let len = short.len();
    short[len - 2..].copy_from_slice(&40u16.to_be_bytes());
    assert_eq!(truetype_glyph_slots(&short), None);
}

/// An offset format other than short or long, or offsets that fall
/// back, read no glyph slots.
#[test]
fn test_glyph_slots_refuse_an_unknown_offset_format_and_falling_offsets() {
    let program = glyph_slot_program(6, &[1, 2], false);
    let head = truetype_table(&program, b"head").expect("head");
    let at = head.as_ptr() as usize - program.as_ptr() as usize + 50;
    let mut odd = program.clone();
    odd[at..at + 2].copy_from_slice(&2u16.to_be_bytes());
    assert_eq!(truetype_glyph_slots(&odd), None, "format 2");
    let loca = truetype_table(&program, b"loca").expect("loca");
    let at = loca.as_ptr() as usize - program.as_ptr() as usize;
    let mut falling = program.clone();
    // Glyph 2's offset set below glyph 1's.
    falling[at + 4..at + 6].copy_from_slice(&0u16.to_be_bytes());
    falling[at + 2..at + 4].copy_from_slice(&6u16.to_be_bytes());
    assert_eq!(truetype_glyph_slots(&falling), None, "falling offsets");
    assert!(truetype_glyph_slots(&program).is_some());
}

#[test]
fn test_utf16_code_to_char_reads_surrogate_pairs() {
    assert_eq!(utf16_code_to_char(0x3042), Some('あ'));
    assert_eq!(utf16_code_to_char(0xD840_DC0B), Some('\u{2000B}'));
    assert_eq!(utf16_code_to_char(0xDC0B_D840), None, "low unit first");
    assert_eq!(utf16_code_to_char(0x0001_0041), None, "not a surrogate pair");
}

// =========================================================================
// best_mapping_provenance — font-level Unicode-mapping capability (fact)
// =========================================================================

// =========================================================================
// get_space_glyph_width — the space advance drives the geometric word-gap
// threshold, so it must be a REAL space advance, never an arbitrary glyph.
// Regression guard (justified TJ words glued together).
// =========================================================================

// =========================================================================
/// An embedded CMap's `/WMode` is read from the bytes the document
/// decodes for the CMap program — decrypted in an encrypted file, and
/// through filters named indirectly (§7.3.10) — not from the stream as
/// it stands. Here the `/Filter` is an indirect `/ASCIIHexDecode`: read
/// raw, the program's `/WMode 1 def` is hex digits and the font is
/// horizontal. The font is loaded whole, so the writing mode comes from
/// the same decoded program as the mappings.
#[test]
fn test_an_embedded_cmap_writing_mode_is_read_from_the_decoded_program() {
    let program = "/CIDInit /ProcSet findresource begin 12 dict begin begincmap\n\
                       /CMapName /Custom-X def\n/CMapType 1 def\n/WMode 1 def\n\
                       1 begincodespacerange <0000> <FFFF> endcodespacerange\n\
                       1 begincidrange <0000> <FFFF> 0 endcidrange\n\
                       endcmap CMapName currentdict /CMap defineresource pop end end";
    let hex: String = program
        .bytes()
        .map(|b| format!("{b:02X}"))
        .collect::<String>()
        + ">";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [] /Count 0 >>".to_string(),
        format!(
            "<< /Type /CMap /CMapName /Custom-X /Filter 4 0 R /Length {} >>\nstream\n{hex}\nendstream",
            hex.len()
        ),
        "/ASCIIHexDecode".to_string(),
        "<< /Type /Font /Subtype /CIDFontType0 /BaseFont /Sample \
             /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /DW 1000 >>"
            .to_string(),
    ];
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = pdf.len();
    let n = objects.len() + 1;
    pdf.extend_from_slice(format!("xref\n0 {n}\n0000000000 65535 f \n").as_bytes());
    for off in &offsets {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!("trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    let doc = crate::document::PdfDocument::from_bytes(pdf).unwrap();
    let r = |n| Object::Reference(crate::object::ObjectRef::new(n, 0));
    let type0: HashMap<String, Object> = [
        ("Type".to_string(), Object::Name("Font".to_string())),
        ("Subtype".to_string(), Object::Name("Type0".to_string())),
        ("BaseFont".to_string(), Object::Name("Sample".to_string())),
        ("Encoding".to_string(), r(3)),
        ("DescendantFonts".to_string(), Object::Array(vec![r(5)])),
    ]
    .into_iter()
    .collect();
    let font = FontInfo::from_dict(&Object::Dictionary(type0), &doc).expect("font");
    assert!(font.encoding_cmap.is_some(), "the CMap's mappings were read");
    assert_eq!(font.wmode, 1, "the program says /WMode 1 once its filter is applied");
}

/// `/W`, `/W2` and `/DW2` resolve their entry, the elements of the array
/// and the elements of an inner array (§7.3.10), so the parsers see
/// numbers and arrays.
#[test]
fn test_metrics_arrays_resolve_indirect_elements() {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [] /Count 0 >>",
        "[500 4 0 R]",
        "250",
        "[0 3 0 R 5 6 6 0 R]",
        "700",
        "[-600 4 0 R 880]",
        "[880 -1000]",
    ];
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = pdf.len();
    let n = objects.len() + 1;
    pdf.extend_from_slice(format!("xref\n0 {n}\n0000000000 65535 f \n").as_bytes());
    for off in &offsets {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!("trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    let doc = crate::document::PdfDocument::from_bytes(pdf).unwrap();
    let r = |n| Object::Reference(crate::object::ObjectRef::new(n, 0));
    let dict: HashMap<String, Object> = [
        ("W".to_string(), r(5)),
        ("W2".to_string(), Object::Array(vec![Object::Integer(0), r(7)])),
        ("DW2".to_string(), r(8)),
    ]
    .into_iter()
    .collect();
    let resolved = FontInfo::with_resolved_metrics(&dict, &doc, "Test");

    let widths = FontInfo::parse_cid_widths(&resolved, "Test").unwrap();
    assert_eq!(widths.get(&0), Some(&500.0));
    assert_eq!(widths.get(&1), Some(&250.0), "a number inside the inner array");
    assert_eq!(widths.get(&5), Some(&700.0), "the width of a range");
    assert_eq!(widths.get(&6), Some(&700.0));

    let v = FontInfo::parse_cid_vertical_metrics(&resolved, "Test").unwrap();
    assert_eq!(v.get(&0).map(|m| (m.w1y, m.v_x, m.v_y)), Some((-600.0, 250.0, 880.0)));
    let dw2 = FontInfo::parse_dw2(&resolved);
    assert_eq!((dw2.v_y, dw2.w1y), (880.0, -1000.0));
}

/// Many references to one large widths array resolve within the budget:
/// the values copied stop at `MAX_RESOLVED_METRIC_VALUES`.
#[test]
fn test_metrics_resolution_is_bounded() {
    let big = format!("[{}]", vec!["500"; 100_000].join(" "));
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [] /Count 0 >>".to_string(),
        big,
    ];
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = pdf.len();
    pdf.extend_from_slice(b"xref\n0 4\n0000000000 65535 f \n");
    for off in &offsets {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!("trailer\n<< /Size 4 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    let doc = crate::document::PdfDocument::from_bytes(pdf).unwrap();
    let big = Object::Reference(crate::object::ObjectRef::new(3, 0));
    let w: Vec<Object> = (0..50)
        .flat_map(|_| [Object::Integer(0), big.clone()])
        .collect();
    let dict: HashMap<String, Object> = [("W".to_string(), Object::Array(w))].into_iter().collect();
    let resolved = FontInfo::with_resolved_metrics(&dict, &doc, "Test");
    let values: usize = resolved["W"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o.as_array().map_or(1, |a| a.len() + 1))
        .sum();
    assert!(values <= MAX_RESOLVED_METRIC_VALUES, "{values}");
    assert!(
        values > MAX_RESOLVED_METRIC_VALUES / 2,
        "the budget is used, not refused: {values}"
    );
    let widths = FontInfo::parse_cid_widths(&resolved, "Test").unwrap();
    assert_eq!(widths.get(&0), Some(&500.0));
}

// parse_cid_widths — unit tests for the /W array parser
// =========================================================================

#[test]
fn test_parse_cid_widths_array_format() {
    // Format: c [w1 w2 ... wn]
    let mut dict: HashMap<String, Object> = HashMap::new();
    dict.insert(
        "W".to_string(),
        Object::Array(vec![
            Object::Integer(10), // start CID
            Object::Array(vec![
                Object::Integer(500),
                Object::Integer(600),
                Object::Integer(700),
            ]),
        ]),
    );
    let widths = FontInfo::parse_cid_widths(&dict, "Test").unwrap();
    assert_eq!(widths.get(&10), Some(&500.0));
    assert_eq!(widths.get(&11), Some(&600.0));
    assert_eq!(widths.get(&12), Some(&700.0));
    assert_eq!(widths.get(&13), None);
}

#[test]
fn test_a_w_array_declares_as_many_widths_as_it_gives() {
    let w = vec![
        Object::Integer(10),
        Object::Array(vec![
            Object::Integer(500),
            Object::Integer(600),
            Object::Integer(700),
        ]),
        Object::Integer(100),
        Object::Integer(105),
        Object::Integer(300),
        // A stray entry is skipped, as the parser skips it.
        Object::Name("X".to_string()),
        Object::Integer(200),
        Object::Array(vec![Object::Real(250.0)]),
    ];
    assert_eq!(FontInfo::declared_cid_widths(&w), 3 + 6 + 1);
    let mut dict: HashMap<String, Object> = HashMap::new();
    dict.insert("W".to_string(), Object::Array(w));
    let widths = FontInfo::parse_cid_widths(&dict, "Test").unwrap();
    assert_eq!(widths.len(), 10, "the map holds what was declared");
    // A range past the CIDs a font has declares no more than them.
    let huge = [
        Object::Integer(0),
        Object::Integer(i64::MAX),
        Object::Integer(1),
    ];
    assert_eq!(FontInfo::declared_cid_widths(&huge), 1 << 16);
    let backwards = [Object::Integer(9), Object::Integer(1), Object::Integer(1)];
    assert_eq!(FontInfo::declared_cid_widths(&backwards), 0);
}

#[test]
fn test_parse_cid_widths_range_format() {
    // Format: cfirst clast w
    let mut dict: HashMap<String, Object> = HashMap::new();
    dict.insert(
        "W".to_string(),
        Object::Array(vec![
            Object::Integer(100),
            Object::Integer(105),
            Object::Integer(300),
        ]),
    );
    let widths = FontInfo::parse_cid_widths(&dict, "Test").unwrap();
    for cid in 100..=105 {
        assert_eq!(widths.get(&cid), Some(&300.0), "CID {} should be 300", cid);
    }
    assert_eq!(widths.get(&106), None);
}

#[test]
fn test_parse_cid_widths_mixed_formats() {
    // Mix array-format and range-format in one /W array
    let mut dict: HashMap<String, Object> = HashMap::new();
    dict.insert(
        "W".to_string(),
        Object::Array(vec![
            // Array format
            Object::Integer(1),
            Object::Array(vec![Object::Integer(200), Object::Integer(300)]),
            // Range format
            Object::Integer(50),
            Object::Integer(52),
            Object::Integer(400),
        ]),
    );
    let widths = FontInfo::parse_cid_widths(&dict, "Test").unwrap();
    assert_eq!(widths.get(&1), Some(&200.0));
    assert_eq!(widths.get(&2), Some(&300.0));
    assert_eq!(widths.get(&50), Some(&400.0));
    assert_eq!(widths.get(&51), Some(&400.0));
    assert_eq!(widths.get(&52), Some(&400.0));
}

#[test]
fn test_parse_cid_widths_real_values() {
    // Widths specified as Real (float) values
    let mut dict: HashMap<String, Object> = HashMap::new();
    dict.insert(
        "W".to_string(),
        Object::Array(vec![Object::Integer(5), Object::Array(vec![Object::Real(123.5)])]),
    );
    let widths = FontInfo::parse_cid_widths(&dict, "Test").unwrap();
    assert_eq!(widths.get(&5), Some(&123.5));
}

#[test]
fn test_parse_cid_widths_empty_array() {
    let mut dict: HashMap<String, Object> = HashMap::new();
    dict.insert("W".to_string(), Object::Array(vec![]));
    assert!(FontInfo::parse_cid_widths(&dict, "Test").is_none());
}

#[test]
fn test_parse_cid_widths_missing_w() {
    let dict: HashMap<String, Object> = HashMap::new();
    assert!(FontInfo::parse_cid_widths(&dict, "Test").is_none());
}

#[test]
fn test_parse_cid_widths_non_integer_start() {
    // First element is not an integer — should skip
    let mut dict: HashMap<String, Object> = HashMap::new();
    dict.insert(
        "W".to_string(),
        Object::Array(vec![
            Object::Name("bad".to_string()),
            Object::Integer(10),
            Object::Array(vec![Object::Integer(500)]),
        ]),
    );
    let widths = FontInfo::parse_cid_widths(&dict, "Test").unwrap();
    assert_eq!(widths.get(&10), Some(&500.0));
}

#[test]
fn test_parse_cid_widths_truncated_range() {
    // Range format with missing width — should just stop
    let mut dict: HashMap<String, Object> = HashMap::new();
    dict.insert(
        "W".to_string(),
        Object::Array(vec![
            Object::Integer(10),
            Object::Integer(15),
            // missing width
        ]),
    );
    assert!(FontInfo::parse_cid_widths(&dict, "Test").is_none());
}

#[test]
fn test_parse_cid_widths_unexpected_second_element() {
    // Second element after CID is neither Array nor Integer
    let mut dict: HashMap<String, Object> = HashMap::new();
    dict.insert(
        "W".to_string(),
        Object::Array(vec![Object::Integer(10), Object::Name("bad".to_string())]),
    );
    // Should produce empty widths
    assert!(FontInfo::parse_cid_widths(&dict, "Test").is_none());
}

#[test]
fn test_parse_cid_widths_range_with_bad_width() {
    // Range format where the width value is not a number
    let mut dict: HashMap<String, Object> = HashMap::new();
    dict.insert(
        "W".to_string(),
        Object::Array(vec![
            Object::Integer(1),
            Object::Integer(3),
            Object::Name("notanumber".to_string()),
        ]),
    );
    // Bad width for range, should skip and produce no widths
    assert!(FontInfo::parse_cid_widths(&dict, "Test").is_none());
}

#[test]
fn test_parse_cid_widths_range_with_real_width() {
    let mut dict: HashMap<String, Object> = HashMap::new();
    dict.insert(
        "W".to_string(),
        Object::Array(vec![
            Object::Integer(10),
            Object::Integer(12),
            Object::Real(750.5),
        ]),
    );
    let widths = FontInfo::parse_cid_widths(&dict, "Test").unwrap();
    assert_eq!(widths.get(&10), Some(&750.5));
    assert_eq!(widths.get(&11), Some(&750.5));
    assert_eq!(widths.get(&12), Some(&750.5));
}

// =========================================================================
// parse_cid_vertical_metrics + parse_dw2 — /W2 and /DW2 (vertical writing)
// =========================================================================

/// `/W2` Form A: `c [ w1y v_x v_y w1y v_x v_y … ]` assigns successive
/// triples to CIDs `c`, `c+1`, `c+2`, … Drives per-CID lookups for
/// vertical advance and vertical-origin offset on tategaki layouts.
#[test]
fn test_parse_w2_explicit_array_form() {
    let mut dict: HashMap<String, Object> = HashMap::new();
    dict.insert(
        "W2".to_string(),
        Object::Array(vec![
            Object::Integer(10),
            Object::Array(vec![
                // CID 10: w1y=-880 v_x=500 v_y=900
                Object::Integer(-880),
                Object::Integer(500),
                Object::Integer(900),
                // CID 11: w1y=-1000 v_x=520 v_y=850
                Object::Integer(-1000),
                Object::Integer(520),
                Object::Integer(850),
            ]),
        ]),
    );
    let metrics = FontInfo::parse_cid_vertical_metrics(&dict, "Test").unwrap();
    assert_eq!(
        metrics.get(&10),
        Some(&VerticalMetrics {
            w1y: -880.0,
            v_x: 500.0,
            v_y: 900.0
        })
    );
    assert_eq!(
        metrics.get(&11),
        Some(&VerticalMetrics {
            w1y: -1000.0,
            v_x: 520.0,
            v_y: 850.0
        })
    );
    assert_eq!(metrics.get(&12), None);
}

/// `/W2` Form B: `c_first c_last w1y v_x v_y` assigns the same metrics
/// to every CID in the inclusive range.
#[test]
fn test_parse_w2_range_form() {
    let mut dict: HashMap<String, Object> = HashMap::new();
    dict.insert(
        "W2".to_string(),
        Object::Array(vec![
            Object::Integer(100),
            Object::Integer(102),
            Object::Integer(-1000),
            Object::Integer(500),
            Object::Integer(880),
        ]),
    );
    let metrics = FontInfo::parse_cid_vertical_metrics(&dict, "Test").unwrap();
    let expected = VerticalMetrics {
        w1y: -1000.0,
        v_x: 500.0,
        v_y: 880.0,
    };
    assert_eq!(metrics.get(&100), Some(&expected));
    assert_eq!(metrics.get(&101), Some(&expected));
    assert_eq!(metrics.get(&102), Some(&expected));
    assert_eq!(metrics.get(&103), None);
    assert_eq!(metrics.get(&99), None);
}

/// `/W2` Form A and Form B can be intermixed in a single array. Real
/// CIDFonts use this routinely — explicit triples for outliers and
/// ranges for runs of full-width CJK glyphs.
#[test]
fn test_parse_w2_mixed_forms() {
    let mut dict: HashMap<String, Object> = HashMap::new();
    dict.insert(
        "W2".to_string(),
        Object::Array(vec![
            // Form A: CID 5 explicit triple
            Object::Integer(5),
            Object::Array(vec![
                Object::Integer(-900),
                Object::Integer(490),
                Object::Integer(870),
            ]),
            // Form B: CIDs 200..=201
            Object::Integer(200),
            Object::Integer(201),
            Object::Integer(-1000),
            Object::Integer(500),
            Object::Integer(880),
        ]),
    );
    let metrics = FontInfo::parse_cid_vertical_metrics(&dict, "Test").unwrap();
    assert_eq!(
        metrics.get(&5),
        Some(&VerticalMetrics {
            w1y: -900.0,
            v_x: 490.0,
            v_y: 870.0
        })
    );
    let range_default = VerticalMetrics {
        w1y: -1000.0,
        v_x: 500.0,
        v_y: 880.0,
    };
    assert_eq!(metrics.get(&200), Some(&range_default));
    assert_eq!(metrics.get(&201), Some(&range_default));
    assert_eq!(metrics.get(&202), None);
}

/// Missing `/W2` ⇒ `None`. Horizontal-only fonts must skip the HashMap
/// allocation so they pay no per-glyph lookup cost in the hot path.
#[test]
fn test_parse_w2_missing_returns_none() {
    let dict: HashMap<String, Object> = HashMap::new();
    assert!(FontInfo::parse_cid_vertical_metrics(&dict, "Test").is_none());
}

/// Empty `/W2` array ⇒ `None`.
#[test]
fn test_parse_w2_empty_returns_none() {
    let mut dict: HashMap<String, Object> = HashMap::new();
    dict.insert("W2".to_string(), Object::Array(vec![]));
    assert!(FontInfo::parse_cid_vertical_metrics(&dict, "Test").is_none());
}

/// `/W2` accepts real-valued metrics (some writers use floats for
/// fine-tuned vertical adjustments).
#[test]
fn test_parse_w2_real_values() {
    let mut dict: HashMap<String, Object> = HashMap::new();
    dict.insert(
        "W2".to_string(),
        Object::Array(vec![
            Object::Integer(1),
            Object::Integer(1),
            Object::Real(-987.5),
            Object::Real(501.25),
            Object::Real(879.75),
        ]),
    );
    let metrics = FontInfo::parse_cid_vertical_metrics(&dict, "Test").unwrap();
    assert_eq!(
        metrics.get(&1),
        Some(&VerticalMetrics {
            w1y: -987.5,
            v_x: 501.25,
            v_y: 879.75
        })
    );
}

/// `/W2` Form A with a malformed inner triple must not desynchronise
/// the CID assignment of subsequent triples. The original
/// implementation advanced `j` by 1 on a non-numeric element without
/// touching `emitted`, so every following triple was shifted up by
/// one CID. Spec stance: a triple is atomic — drop the whole triple
/// (advance `j` by 3 and `emitted` by 1) so the CID alignment of the
/// rest of the inner array is preserved.
#[test]
fn test_parse_w2_form_a_skips_malformed_triple_without_desync() {
    let mut dict: HashMap<String, Object> = HashMap::new();
    // CID 10 is intentionally malformed (a name where w1y should be).
    // CID 11 must remain aligned to its proper triple, not slide into
    // CID 10's slot.
    dict.insert(
        "W2".to_string(),
        Object::Array(vec![
            Object::Integer(10),
            Object::Array(vec![
                // CID 10: malformed (name instead of number).
                Object::Name("Bogus".to_string()),
                Object::Integer(500),
                Object::Integer(880),
                // CID 11: well-formed (-1000, 500, 880).
                Object::Integer(-1000),
                Object::Integer(500),
                Object::Integer(880),
            ]),
        ]),
    );
    let metrics = FontInfo::parse_cid_vertical_metrics(&dict, "Test").unwrap();
    // CID 10 was malformed: must NOT carry the metrics that belong to CID 11.
    assert!(
        !metrics.contains_key(&10),
        "malformed CID 10 must not appear in metrics; got {:?}",
        metrics.get(&10)
    );
    // CID 11 must carry its own metrics — not collapsed onto CID 10 or
    // shifted into a different CID slot.
    assert_eq!(
        metrics.get(&11),
        Some(&VerticalMetrics {
            w1y: -1000.0,
            v_x: 500.0,
            v_y: 880.0
        })
    );
}

/// `/W2` Form B near the top of the u16 range must not silently
/// collapse every overflowing CID onto u16::MAX via saturating
/// arithmetic. The loop must break (with a warning log) when the
/// requested range would wrap past 0xFFFF.
#[test]
fn test_parse_w2_form_b_overflow_does_not_collapse() {
    // c_first = 0xFFFB, c_last = 0xFFFF — fits exactly within u16 so
    // every CID in 65531..=65535 must be inserted distinctly. A
    // saturating-add bug would collapse them all onto u16::MAX (and
    // an unchecked-add bug would wrap around to 0).
    let mut dict: HashMap<String, Object> = HashMap::new();
    dict.insert(
        "W2".to_string(),
        Object::Array(vec![
            Object::Integer(0xFFFB),
            Object::Integer(0xFFFF),
            Object::Integer(-1000),
            Object::Integer(500),
            Object::Integer(880),
        ]),
    );
    let metrics = FontInfo::parse_cid_vertical_metrics(&dict, "Test").unwrap();
    let expected = VerticalMetrics {
        w1y: -1000.0,
        v_x: 500.0,
        v_y: 880.0,
    };
    for cid in 0xFFFBu16..=0xFFFFu16 {
        assert_eq!(
            metrics.get(&cid),
            Some(&expected),
            "CID 0x{:04X} must carry the range metrics",
            cid
        );
    }
    // Exactly five distinct CIDs were inserted; nothing else.
    assert_eq!(
        metrics.len(),
        5,
        "Form B near u16::MAX should insert 5 distinct entries; got {}",
        metrics.len()
    );
}

/// `/W2` Form A with a CID start near u16::MAX and an inner array
/// long enough to overflow MUST stop emitting on overflow rather than
/// silently collapsing every subsequent CID onto u16::MAX via
/// saturating arithmetic.
#[test]
fn test_parse_w2_form_a_stops_on_overflow() {
    let mut dict: HashMap<String, Object> = HashMap::new();
    // cid_start = 0xFFFE — only two slots remain (0xFFFE, 0xFFFF) so
    // the third triple would wrap. Confirm we emit exactly two
    // distinct CIDs, not three (which would imply two metrics
    // collapsed onto u16::MAX) and not zero (which would imply a
    // panic-on-overflow bug).
    dict.insert(
        "W2".to_string(),
        Object::Array(vec![
            Object::Integer(0xFFFE),
            Object::Array(vec![
                // CID 0xFFFE
                Object::Integer(-1000),
                Object::Integer(500),
                Object::Integer(880),
                // CID 0xFFFF
                Object::Integer(-900),
                Object::Integer(510),
                Object::Integer(870),
                // CID 0x10000 — overflows; must be DROPPED.
                Object::Integer(-800),
                Object::Integer(520),
                Object::Integer(860),
            ]),
        ]),
    );
    let metrics = FontInfo::parse_cid_vertical_metrics(&dict, "Test").unwrap();
    assert_eq!(
        metrics.get(&0xFFFE),
        Some(&VerticalMetrics {
            w1y: -1000.0,
            v_x: 500.0,
            v_y: 880.0
        })
    );
    assert_eq!(
        metrics.get(&0xFFFF),
        Some(&VerticalMetrics {
            w1y: -900.0,
            v_x: 510.0,
            v_y: 870.0
        })
    );
    assert_eq!(
        metrics.len(),
        2,
        "Form A overflow must drop overflowing triples; got {} entries",
        metrics.len()
    );
}

/// `/DW2` overrides only `v_y` and `w1y`; `v_x` always defaults to
/// `500` per spec (§9.7.4.3 — only two numbers are settable via /DW2).
#[test]
fn test_parse_dw2_overrides_defaults() {
    let mut dict: HashMap<String, Object> = HashMap::new();
    dict.insert(
        "DW2".to_string(),
        Object::Array(vec![Object::Integer(850), Object::Integer(-1100)]),
    );
    let dw2 = FontInfo::parse_dw2(&dict);
    assert_eq!(dw2.v_y, 850.0);
    assert_eq!(dw2.w1y, -1100.0);
    assert_eq!(dw2.v_x, 500.0, "v_x is not settable via /DW2");
}

/// Missing `/DW2` ⇒ spec defaults `(w1y=-1000, v_x=500, v_y=880)`.
#[test]
fn test_parse_dw2_missing_uses_spec_default() {
    let dict: HashMap<String, Object> = HashMap::new();
    assert_eq!(FontInfo::parse_dw2(&dict), VerticalMetrics::SPEC_DEFAULT);
}

/// Malformed `/DW2` (single element instead of two) ⇒ spec defaults.
/// Better to use safe defaults than expose half-parsed metrics that
/// would shift glyph positions in unpredictable ways.
#[test]
fn test_parse_dw2_short_array_uses_spec_default() {
    let mut dict: HashMap<String, Object> = HashMap::new();
    dict.insert("DW2".to_string(), Object::Array(vec![Object::Integer(800)]));
    assert_eq!(FontInfo::parse_dw2(&dict), VerticalMetrics::SPEC_DEFAULT);
}

/// `/DW2` with real-valued numbers parses cleanly.
#[test]
fn test_parse_dw2_real_values() {
    let mut dict: HashMap<String, Object> = HashMap::new();
    dict.insert(
        "DW2".to_string(),
        Object::Array(vec![Object::Real(875.5), Object::Real(-990.25)]),
    );
    let dw2 = FontInfo::parse_dw2(&dict);
    assert_eq!(dw2.v_y, 875.5);
    assert_eq!(dw2.w1y, -990.25);
    assert_eq!(dw2.v_x, 500.0);
}

/// `wmode_from_predefined_cmap_name` returns 1 for any name with a `-V`
/// suffix and for the bare legacy `V`. This is the cheap fast path that
/// avoids parsing the encoding CMap stream when we already know the name
/// declares vertical writing.
#[test]
fn test_wmode_from_predefined_cmap_name_vertical() {
    assert_eq!(wmode_from_predefined_cmap_name("Identity-V"), 1);
    assert_eq!(wmode_from_predefined_cmap_name("UniJIS-UTF16-V"), 1);
    assert_eq!(wmode_from_predefined_cmap_name("UniGB-UTF16-V"), 1);
    assert_eq!(wmode_from_predefined_cmap_name("UniCNS-UTF16-V"), 1);
    assert_eq!(wmode_from_predefined_cmap_name("UniKS-UTF16-V"), 1);
    assert_eq!(wmode_from_predefined_cmap_name("GBK-EUC-V"), 1);
    assert_eq!(wmode_from_predefined_cmap_name("90ms-RKSJ-V"), 1);
    assert_eq!(wmode_from_predefined_cmap_name("V"), 1);
}

/// Horizontal-mode names (the overwhelming majority) must return 0 so
/// the wmode flag stays cold for normal documents.
#[test]
fn test_wmode_from_predefined_cmap_name_horizontal() {
    assert_eq!(wmode_from_predefined_cmap_name("Identity-H"), 0);
    assert_eq!(wmode_from_predefined_cmap_name("UniJIS-UTF16-H"), 0);
    assert_eq!(wmode_from_predefined_cmap_name("UniGB-UTF16-H"), 0);
    assert_eq!(wmode_from_predefined_cmap_name("H"), 0);
    assert_eq!(wmode_from_predefined_cmap_name("WinAnsiEncoding"), 0);
    assert_eq!(wmode_from_predefined_cmap_name("MacRomanEncoding"), 0);
    assert_eq!(wmode_from_predefined_cmap_name("Adobe-Japan1-6"), 0);
    // Edge case: the substring `-V` appears inside but not as a suffix.
    assert_eq!(wmode_from_predefined_cmap_name("V-foo"), 0);
    assert_eq!(wmode_from_predefined_cmap_name("Volt"), 0);
}

// =========================================================================
// shift_jis_to_unicode
// =========================================================================

#[test]
fn test_shift_jis_single_byte_ascii() {
    // Single-byte ASCII should decode normally
    assert_eq!(shift_jis_to_unicode(0x41), Some('A'));
    assert_eq!(shift_jis_to_unicode(0x20), Some(' '));
}

#[test]
fn test_shift_jis_two_byte_katakana() {
    // 0x8341 is Shift-JIS for katakana "ア" (U+30A2)
    assert_eq!(shift_jis_to_unicode(0x8341), Some('ア'));
}

#[test]
fn test_shift_jis_invalid() {
    // 0xFFFF is not a valid Shift-JIS sequence
    assert_eq!(shift_jis_to_unicode(0xFFFF), None);
}

// =========================================================================
// standard_encoding_lookup — extended coverage
// =========================================================================

#[test]
fn test_standard_encoding_lookup_standard_encoding_ascii() {
    assert_eq!(standard_encoding_lookup("StandardEncoding", b'A'), Some("A".to_string()));
    assert_eq!(standard_encoding_lookup("StandardEncoding", b' '), Some(" ".to_string()));
}

#[test]
fn test_standard_encoding_lookup_standard_encoding_extended() {
    // StandardEncoding 0xAE → fi ligature (U+FB01)
    assert_eq!(standard_encoding_lookup("StandardEncoding", 0xAE), Some("\u{FB01}".to_string()));
    // 0xD0 → emdash (U+2014)
    assert_eq!(standard_encoding_lookup("StandardEncoding", 0xD0), Some("\u{2014}".to_string()));
    // 0xA1 → exclamdown
    assert_eq!(standard_encoding_lookup("StandardEncoding", 0xA1), Some("\u{00A1}".to_string()));
}

#[test]
fn test_standard_encoding_lookup_standard_encoding_unmapped() {
    // 0x00 is in the control range, outside 32..=126
    assert_eq!(standard_encoding_lookup("StandardEncoding", 0x00), None);
    // 0xB0 is not mapped in StandardEncoding
    assert_eq!(standard_encoding_lookup("StandardEncoding", 0xB0), None);
}

#[test]
fn test_standard_encoding_lookup_macroman_ascii() {
    assert_eq!(standard_encoding_lookup("MacRomanEncoding", b'Z'), Some("Z".to_string()));
}

#[test]
fn test_standard_encoding_lookup_macroman_extended() {
    // 0x80 → Adieresis (U+00C4)
    assert_eq!(standard_encoding_lookup("MacRomanEncoding", 0x80), Some("\u{00C4}".to_string()));
    // 0xD0 → endash (U+2013)
    assert_eq!(standard_encoding_lookup("MacRomanEncoding", 0xD0), Some("\u{2013}".to_string()));
    // 0xCA → NBSP (U+00A0)
    assert_eq!(standard_encoding_lookup("MacRomanEncoding", 0xCA), Some("\u{00A0}".to_string()));
    // 0xF0 → Apple logo (private use U+F8FF)
    assert_eq!(standard_encoding_lookup("MacRomanEncoding", 0xF0), Some("\u{F8FF}".to_string()));
}

#[test]
fn test_standard_encoding_lookup_macroman_unmapped() {
    // 0x00 is control range
    assert_eq!(standard_encoding_lookup("MacRomanEncoding", 0x00), None);
}

#[test]
fn test_standard_encoding_lookup_winansi_extended() {
    // 0x80 → Euro sign (U+20AC)
    assert_eq!(standard_encoding_lookup("WinAnsiEncoding", 0x80), Some("\u{20AC}".to_string()));
    // 0x96 → En dash (U+2013)
    assert_eq!(standard_encoding_lookup("WinAnsiEncoding", 0x96), Some("\u{2013}".to_string()));
    // 0xA0 → NBSP direct ISO-8859-1 mapping
    assert_eq!(standard_encoding_lookup("WinAnsiEncoding", 0xA0), Some("\u{00A0}".to_string()));
}

#[test]
fn test_standard_encoding_lookup_winansi_undefined_holes() {
    // 0x81 is undefined in WinAnsi/Windows-1252
    assert_eq!(standard_encoding_lookup("WinAnsiEncoding", 0x81), None);
    // 0x8D is undefined
    assert_eq!(standard_encoding_lookup("WinAnsiEncoding", 0x8D), None);
}

#[test]
fn test_standard_encoding_lookup_pdfdoc() {
    // 0x80 → bullet (U+2022)
    assert_eq!(standard_encoding_lookup("PDFDocEncoding", 0x80), Some("\u{2022}".to_string()));
    // 0x84 → emdash (U+2014)
    assert_eq!(standard_encoding_lookup("PDFDocEncoding", 0x84), Some("\u{2014}".to_string()));
    // ASCII range
    assert_eq!(standard_encoding_lookup("PDFDocEncoding", b'B'), Some("B".to_string()));
}

#[test]
fn test_standard_encoding_lookup_unknown_encoding() {
    // Unknown encoding: ASCII passthrough for printable chars
    assert_eq!(standard_encoding_lookup("SomeWeirdEncoding", b'X'), Some("X".to_string()));
    // Non-printable or < 32 → None
    assert_eq!(standard_encoding_lookup("SomeWeirdEncoding", 0x01), None);
    // High byte → None (not ASCII)
    assert_eq!(standard_encoding_lookup("SomeWeirdEncoding", 0x80), None);
}

// =========================================================================
// pdfdoc_encoding_lookup
// =========================================================================

#[test]
fn test_pdfdoc_encoding_ascii_range() {
    assert_eq!(pdfdoc_encoding_lookup(0x41), Some('A'));
    assert_eq!(pdfdoc_encoding_lookup(0x0A), Some('\n'));
    assert_eq!(pdfdoc_encoding_lookup(0x18), Some('\u{02D8}')); // breve
    assert_eq!(pdfdoc_encoding_lookup(0x1F), Some('\u{02DC}')); // tilde
    assert_eq!(pdfdoc_encoding_lookup(0x00), None);
    assert_eq!(pdfdoc_encoding_lookup(0x7F), None);
}

#[test]
fn test_pdfdoc_encoding_special_range() {
    assert_eq!(pdfdoc_encoding_lookup(0x80), Some('\u{2022}')); // bullet
    assert_eq!(pdfdoc_encoding_lookup(0x85), Some('\u{2013}')); // endash
    assert_eq!(pdfdoc_encoding_lookup(0x93), Some('\u{FB01}')); // fi ligature
    assert_eq!(pdfdoc_encoding_lookup(0x94), Some('\u{FB02}')); // fl ligature
    assert_eq!(pdfdoc_encoding_lookup(0x92), Some('\u{2122}')); // trademark
}

#[test]
fn test_pdfdoc_encoding_undefined() {
    assert_eq!(pdfdoc_encoding_lookup(0x9F), None);
}

#[test]
fn test_pdfdoc_encoding_latin1_range() {
    assert_eq!(pdfdoc_encoding_lookup(0xA0), Some('\u{20AC}')); // Euro
    assert_eq!(pdfdoc_encoding_lookup(0xAD), None);
    assert_eq!(pdfdoc_encoding_lookup(0xA1), Some('\u{00A1}'));
    assert_eq!(pdfdoc_encoding_lookup(0xFF), Some('\u{00FF}')); // ydieresis
}

// =========================================================================
// symbol_encoding_lookup — extended coverage
// =========================================================================

#[test]
fn test_symbol_encoding_greek_lowercase() {
    assert_eq!(symbol_encoding_lookup(0x61), Some('α'));
    assert_eq!(symbol_encoding_lookup(0x62), Some('β'));
    assert_eq!(symbol_encoding_lookup(0x67), Some('γ'));
    assert_eq!(symbol_encoding_lookup(0x72), Some('ρ'));
    assert_eq!(symbol_encoding_lookup(0x77), Some('ω'));
}

#[test]
fn test_symbol_encoding_greek_uppercase() {
    assert_eq!(symbol_encoding_lookup(0x44), Some('Δ'));
    assert_eq!(symbol_encoding_lookup(0x53), Some('Σ'));
    assert_eq!(symbol_encoding_lookup(0x57), Some('Ω'));
}

#[test]
fn test_symbol_encoding_math_operators() {
    assert_eq!(symbol_encoding_lookup(0xE5), Some('∑')); // summation
    assert_eq!(symbol_encoding_lookup(0xF2), Some('∫')); // integral
    assert_eq!(symbol_encoding_lookup(0xD6), Some('√')); // radical
    assert_eq!(symbol_encoding_lookup(0xB1), Some('±')); // plusminus
    assert_eq!(symbol_encoding_lookup(0xB9), Some('≠')); // notequal
}

#[test]
fn test_symbol_encoding_digits() {
    // Digits 0x30-0x39 map to themselves
    assert_eq!(symbol_encoding_lookup(0x30), Some('0'));
    assert_eq!(symbol_encoding_lookup(0x39), Some('9'));
}

#[test]
fn test_symbol_encoding_punctuation() {
    assert_eq!(symbol_encoding_lookup(0x20), Some(' '));
    assert_eq!(symbol_encoding_lookup(0x2B), Some('+'));
    assert_eq!(symbol_encoding_lookup(0x2D), Some('−')); // minus (not hyphen)
}

#[test]
fn test_symbol_encoding_unmapped() {
    assert_eq!(symbol_encoding_lookup(0x00), None);
    assert_eq!(symbol_encoding_lookup(0x01), None);
}

/// Annex D.5 defines 189 codes: 0x20–0x7E and 0xA0–0xFE except 0xF0.
#[test]
fn test_symbol_encoding_defines_exactly_annex_d5() {
    for code in 0..=255u8 {
        let defined = matches!(code, 0x20..=0x7E | 0xA0..=0xFE) && code != 0xF0;
        assert_eq!(symbol_encoding_lookup(code).is_some(), defined, "code {code:#04X}");
    }
}

// =========================================================================
// zapf_dingbats_encoding_lookup — extended coverage
// =========================================================================

#[test]
fn test_zapf_dingbats_common() {
    assert_eq!(zapf_dingbats_encoding_lookup(0x20), Some(' '));
    assert_eq!(zapf_dingbats_encoding_lookup(0x21), Some('✁'));
    assert_eq!(zapf_dingbats_encoding_lookup(0x33), Some('✓')); // checkmark
    assert_eq!(zapf_dingbats_encoding_lookup(0x34), Some('✔')); // bold checkmark
    assert_eq!(zapf_dingbats_encoding_lookup(0x48), Some('★')); // black star
}

#[test]
fn test_zapf_dingbats_geometric() {
    // Annex D.6: ● a71 154, ❍ a72 155, ■ a73 156, ❏ a74 157.
    assert_eq!(zapf_dingbats_encoding_lookup(0x6C), Some('●'));
    assert_eq!(zapf_dingbats_encoding_lookup(0x6D), Some('❍'));
    assert_eq!(zapf_dingbats_encoding_lookup(0x6E), Some('■'));
    assert_eq!(zapf_dingbats_encoding_lookup(0x6F), Some('❏'));
}

/// ZapfDingbats circled-digit ranges (Annex D.6); codes in hex of the
/// spec's octal CODE column.
#[test]
fn test_zapf_dingbats_circled_digits() {
    // ① ⑩  (a120–a129, octal 254–265) → U+2460–U+2469
    assert_eq!(zapf_dingbats_encoding_lookup(0xAC), Some('\u{2460}')); // ①
    assert_eq!(zapf_dingbats_encoding_lookup(0xB5), Some('\u{2469}')); // ⑩
                                                                       // ❶ ❿  (a130–a139, octal 266–277) → U+2776–U+277F
    assert_eq!(zapf_dingbats_encoding_lookup(0xB6), Some('\u{2776}')); // ❶
    assert_eq!(zapf_dingbats_encoding_lookup(0xBF), Some('\u{277F}')); // ❿
                                                                       // ➀ ➉  (a140–a149, octal 300–311) → U+2780–U+2789
    assert_eq!(zapf_dingbats_encoding_lookup(0xC0), Some('\u{2780}')); // ➀
    assert_eq!(zapf_dingbats_encoding_lookup(0xC9), Some('\u{2789}')); // ➉
                                                                       // ➊ ➓  (a150–a159, octal 312–323) → U+278A–U+2793
    assert_eq!(zapf_dingbats_encoding_lookup(0xCA), Some('\u{278A}')); // ➊
    assert_eq!(zapf_dingbats_encoding_lookup(0xD3), Some('\u{2793}')); // ➓
}

/// ZapfDingbats arrow ranges (Annex D.6, octal 324–376).
#[test]
fn test_zapf_dingbats_arrows() {
    assert_eq!(zapf_dingbats_encoding_lookup(0xD4), Some('\u{2794}')); // ➔
    assert_eq!(zapf_dingbats_encoding_lookup(0xD5), Some('\u{2192}')); // →
    assert_eq!(zapf_dingbats_encoding_lookup(0xD8), Some('\u{2798}')); // ➘
    assert_eq!(zapf_dingbats_encoding_lookup(0xEF), Some('\u{27AF}')); // ➯
    assert_eq!(zapf_dingbats_encoding_lookup(0xF0), None); // undefined in D.6
    assert_eq!(zapf_dingbats_encoding_lookup(0xF1), Some('\u{27B1}')); // ➱
    assert_eq!(zapf_dingbats_encoding_lookup(0xFE), Some('\u{27BE}')); // ➾
}

#[test]
fn test_zapf_dingbats_unmapped() {
    assert_eq!(zapf_dingbats_encoding_lookup(0x00), None);
    assert_eq!(zapf_dingbats_encoding_lookup(0xFF), None);
}

// =========================================================================
// glyph_name_to_unicode — extended edge cases
// =========================================================================

#[test]
fn test_glyph_name_to_unicode_tex_math() {
    assert_eq!(glyph_name_to_unicode("square"), Some('\u{25A1}'));
    assert_eq!(glyph_name_to_unicode("emptyset"), Some('\u{2205}'));
    assert_eq!(glyph_name_to_unicode("infty"), Some('\u{221E}'));
    assert_eq!(glyph_name_to_unicode("nabla"), Some('\u{2207}'));
    assert_eq!(glyph_name_to_unicode("forall"), Some('\u{2200}'));
    assert_eq!(glyph_name_to_unicode("checkmark"), Some('\u{2713}'));
}

#[test]
fn test_glyph_name_to_unicode_underscore_compound() {
    // A compound name is no single character: the one-character lookup
    // gives none, and the string form reads every component (AGL).
    assert_eq!(glyph_name_to_unicode("f_f"), None);
    assert_eq!(glyph_name_to_unicode("T_h"), None);
    assert_eq!(glyph_name_to_unicode_string("f_f").as_deref(), Some("ff"));
    assert_eq!(glyph_name_to_unicode_string("T_h").as_deref(), Some("Th"));
}

#[test]
fn test_glyph_name_to_unicode_uni_format_edge_cases() {
    // Too short (not 7 chars total)
    assert_eq!(glyph_name_to_unicode("uni004"), None);
    // Invalid hex
    assert_eq!(glyph_name_to_unicode("uniZZZZ"), None);
}

#[test]
fn test_glyph_name_to_unicode_u_format_long() {
    // u1F600 = grinning face emoji
    assert_eq!(glyph_name_to_unicode("u1F600"), Some('\u{1F600}'));
}

// =========================================================================
// glyph_name_to_unicode_string — compound names
// =========================================================================

#[test]
fn test_glyph_name_to_unicode_string_simple() {
    // Single char should just return it as string
    assert_eq!(glyph_name_to_unicode_string("A"), Some("A".to_string()));
}

#[test]
fn test_glyph_name_to_unicode_string_compound_ff() {
    // AGL specification section 2: `f_f` is the concatenation of its
    // components.
    assert_eq!(glyph_name_to_unicode_string("f_f"), Some("ff".to_string()));
}

#[test]
fn test_glyph_name_to_unicode_string_compound_all_known() {
    assert_eq!(glyph_name_to_unicode_string("T_h"), Some("Th".to_string()));
}

#[test]
fn test_glyph_name_to_unicode_string_compound_unknown_part() {
    // A component with no mapping leaves the name unread rather than
    // reading it as its known components alone.
    assert_eq!(glyph_name_to_unicode_string("f_unknownglyph"), None);
}

#[test]
fn test_compound_glyph_names_read_as_every_component() {
    assert_eq!(glyph_name_to_unicode_string("f_f_i"), Some("ffi".to_string()));
    assert_eq!(glyph_name_to_unicode_string("f_f_i.alt"), Some("ffi".to_string()));
    assert_eq!(glyph_name_to_unicode_string("uni00660069"), Some("fi".to_string()));
    assert_eq!(glyph_name_to_unicode_string("uni0066_i"), Some("fi".to_string()));
    // A single `char` cannot hold a compound name: it is not cut to its
    // first component.
    assert_eq!(glyph_name_to_unicode("f_f_i"), None);
    // Digits that are not whole groups of four are no `uni` name.
    assert_eq!(glyph_name_to_unicode_string("uni006600"), None);
    // A surrogate group is no character.
    assert_eq!(glyph_name_to_unicode_string("uniD800DC00"), None);
}

#[test]
fn test_glyph_name_to_unicode_string_totally_unknown_compound() {
    // Both parts unknown — should return None
    assert_eq!(glyph_name_to_unicode_string("xyzzy_plugh"), None);
}

#[test]
fn test_glyph_name_to_unicode_string_unknown() {
    assert_eq!(glyph_name_to_unicode_string("totallyunknown"), None);
}

// =========================================================================
// Follow-up — unified AGL fallback chain (v0.3.55)
//
// A fix added a robust ToUnicode + embedded-cmap + AGL
// fallback chain in `src/fonts/character_mapper.rs::glyph_name_to_unicode`,
// but the original full-document Type0 / Identity-H call site at
// `font_dict.rs::Font::char_code_to_unicode` was the only consumer. Simple
// fonts, Type1 / CFF embedded encodings, and `/Differences` arrays still
// routed through this `font_dict::glyph_name_to_unicode` entry, which
// lacked the newer chain's variant-suffix stripping (`.alt`, `.sc`,
// `.001`). delegates to the unified chain as a final fallback so
// all callers — including any future inline-image font-resolution path
// (PDF spec §8.9.7) — share the same behaviour.

// =========================================================================

#[test]
fn glyph_name_with_variant_suffix_resolves_via_unified_chain() {
    // Subset fonts append stylistic-variant tags (`.sc`, `.alt`, `.001`)
    // to the canonical glyph name. The chain strips the suffix
    // returns the base codepoint; this entry now picks that up too.
    assert_eq!(glyph_name_to_unicode("A.sc"), Some('A'));
    assert_eq!(glyph_name_to_unicode("bullet.alt"), Some('\u{2022}'));
    assert_eq!(glyph_name_to_unicode("fi.001"), Some('\u{FB01}'));
    // Unknown base + suffix → still unknown.
    assert_eq!(glyph_name_to_unicode("xyzzy.sc"), None);
}

#[test]
fn glyph_name_string_with_variant_suffix_resolves_via_unified_chain() {
    // Same as above through the multi-codepoint return surface used by
    // /Differences-array parsing.
    assert_eq!(glyph_name_to_unicode_string("A.sc"), Some("A".to_string()));
    assert_eq!(glyph_name_to_unicode_string("bullet.alt"), Some("\u{2022}".to_string()));
    assert_eq!(glyph_name_to_unicode_string("fi.001"), Some("\u{FB01}".to_string()));
}

#[test]
fn unified_chain_does_not_regress_existing_lookups() {
    // Belt-and-suspenders: the canonical AGL names and uniXXXX / uXXXXX
    // synth patterns the old chain handled stay byte-identical.
    assert_eq!(glyph_name_to_unicode("A"), Some('A'));
    assert_eq!(glyph_name_to_unicode("space"), Some(' '));
    assert_eq!(glyph_name_to_unicode("bullet"), Some('\u{2022}'));
    assert_eq!(glyph_name_to_unicode("fi"), Some('\u{FB01}'));
    assert_eq!(glyph_name_to_unicode("uni2022"), Some('\u{2022}'));
    assert_eq!(glyph_name_to_unicode("u1F600"), Some('\u{1F600}'));
    // Unknown stays unknown.
    assert_eq!(glyph_name_to_unicode("totallyunknown"), None);
}

// =========================================================================
// is_ligature_char and expand_ligature_char
// =========================================================================

#[test]
fn test_is_ligature_char_all_variants() {
    assert!(is_ligature_char('\u{FB00}')); // ff
    assert!(is_ligature_char('\u{FB01}')); // fi
    assert!(is_ligature_char('\u{FB02}')); // fl
    assert!(is_ligature_char('\u{FB03}')); // ffi
    assert!(is_ligature_char('\u{FB04}')); // ffl
    assert!(is_ligature_char('\u{FB05}')); // long s + t
    assert!(is_ligature_char('\u{FB06}')); // st
    assert!(!is_ligature_char('A'));
    assert!(!is_ligature_char(' '));
}

#[test]
fn test_expand_ligature_char_all_variants() {
    assert_eq!(expand_ligature_char('\u{FB00}'), Some("ff"));
    assert_eq!(expand_ligature_char('\u{FB01}'), Some("fi"));
    assert_eq!(expand_ligature_char('\u{FB02}'), Some("fl"));
    assert_eq!(expand_ligature_char('\u{FB03}'), Some("ffi"));
    assert_eq!(expand_ligature_char('\u{FB04}'), Some("ffl"));
    assert_eq!(expand_ligature_char('\u{FB05}'), Some("st"));
    assert_eq!(expand_ligature_char('\u{FB06}'), Some("st"));
    assert_eq!(expand_ligature_char('x'), None);
}

// =========================================================================
// get_glyph_width — simple font widths array
// =========================================================================

#[test]
fn test_type3_font_matrix_a_keeps_a_finite_zero() {
    let dict = |m: Vec<Object>| HashMap::from([("FontMatrix".to_string(), Object::Array(m))]);
    let rotated = dict(vec![
        Object::Integer(0),
        Object::Real(0.001),
        Object::Real(-0.001),
        Object::Integer(0),
        Object::Integer(0),
        Object::Integer(0),
    ]);
    assert_eq!(type3_font_matrix_a(&rotated), 0.0);
    assert_eq!(type3_font_matrix_a(&dict(vec![Object::Real(1e-9)])), 1e-9);
    assert_eq!(type3_font_matrix_a(&dict(vec![Object::Integer(1)])), 1.0);
    assert_eq!(type3_font_matrix_a(&HashMap::new()), 0.001);
}

// =========================================================================
// get_space_glyph_width
// =========================================================================

#[test]
fn test_normalize_cjk_radical_forms() {
    // Kangxi Radicals (U+2F00–2FDF) → unified ideograph.
    assert_eq!(normalize_cjk_radical_forms("⽋点"), "欠点");
    assert_eq!(normalize_cjk_radical_forms("⽴⾮⾔⾦"), "立非言金");
    // Mixed radical + normal text: only the radical is rewritten.
    assert_eq!(normalize_cjk_radical_forms("実⽴確率"), "実立確率");
    // Fast path: no radical-block char → returned unchanged (incl. fullwidth).
    assert_eq!(normalize_cjk_radical_forms("欠点０１２"), "欠点０１２");
    assert_eq!(normalize_cjk_radical_forms("hello"), "hello");
}

// =========================================================================
// is_symbolic — flags and name-based detection
// =========================================================================

// =========================================================================
// get_encoded_char
// =========================================================================

// =========================================================================
// has_custom_encoding
// =========================================================================

// =========================================================================
// char_to_unicode — Symbol font path
// =========================================================================

// =========================================================================
// char_to_unicode — ligature expansion path
// =========================================================================

// =========================================================================
// char_to_unicode — custom encoding with ligature
// =========================================================================

// =========================================================================
// char_to_unicode — ToUnicode with U+FFFD (replacement character skip)
// =========================================================================

// =========================================================================
// char_to_unicode — Type0 with Identity-H and CIDSystemInfo
// =========================================================================

// =========================================================================
// char_to_unicode — Type0 with Identity encoding (not Standard)
// =========================================================================

// =========================================================================
// char_to_unicode — Identity encoding for simple (non-Type0) fonts
// =========================================================================

// =========================================================================
// char_to_unicode — TrueType StandardEncoding fallback
// =========================================================================

// =========================================================================
// char_to_unicode — MacRomanEncoding
// =========================================================================

// =========================================================================
// get_font_weight — DemiBold name heuristic
// =========================================================================

// =========================================================================
// get_byte_to_char_table
// =========================================================================

// =========================================================================
// get_byte_to_width_table
// =========================================================================

// =========================================================================
// predefined_cid_text — fallback by ordering alone
// =========================================================================

// =========================================================================
// truetype_cmap() accessor — non-TrueType font
// =========================================================================

// =========================================================================
// set_truetype_cmap
// =========================================================================

// =========================================================================
// CIDToGIDMap edge cases
// =========================================================================

#[test]
fn test_cid_to_gid_explicit_empty() {
    let map = CIDToGIDMap::Explicit(vec![]);
    // An empty array covers no CID, so every lookup is out of range and
    // yields .notdef. `get_gid(0) == 0` held under the old identity
    // fallback too, for the opposite reason — CID 0 mapping to GID 0 by
    // identity — so only the second line moved.
    assert_eq!(map.get_gid(0), 0);
    assert_eq!(map.get_gid(100), 0);
}

#[test]
fn test_cid_to_gid_explicit_boundary() {
    let map = CIDToGIDMap::Explicit(vec![99, 88]);
    assert_eq!(map.get_gid(0), 99);
    assert_eq!(map.get_gid(1), 88);
    // index 2 is out of bounds → .notdef, not identity
    assert_eq!(map.get_gid(2), 0);
}

#[test]
fn test_cid_to_gid_identity_max() {
    let map = CIDToGIDMap::Identity;
    assert_eq!(map.get_gid(u16::MAX), u16::MAX);
}

// =========================================================================
// char_to_unicode — Type0 Identity encoding with CIDToGIDMap + AGL fallback
// =========================================================================

// =========================================================================
// char_to_unicode — Type0 RKSJ (Shift-JIS) path
// =========================================================================

// =========================================================================
// char_to_unicode — Type0 Identity-H/V at Priority 3 fallback
// =========================================================================

// =========================================================================
// char_to_unicode — unknown encoding for simple font
// =========================================================================

// =========================================================================
// Encoding enum Debug/Clone
// =========================================================================

#[test]
fn test_encoding_identity_clone() {
    let enc = Encoding::Identity;
    let enc2 = enc.clone();
    assert!(matches!(enc2, Encoding::Identity));
}

#[test]
fn test_encoding_custom_clone() {
    let mut map = HashMap::new();
    map.insert(1u8, 'X');
    let enc = Encoding::Custom(map);
    let enc2 = enc.clone();
    match enc2 {
        Encoding::Custom(m) => assert_eq!(m.get(&1), Some(&'X')),
        _ => panic!("Wrong encoding type"),
    }
}

#[test]
fn test_encoding_debug() {
    let enc = Encoding::Standard("WinAnsiEncoding".to_string());
    let debug = format!("{:?}", enc);
    assert!(debug.contains("WinAnsiEncoding"));
}

// =========================================================================
// CIDSystemInfo clone/debug
// =========================================================================

// =========================================================================
// CIDToGIDMap clone/debug
// =========================================================================

#[test]
fn test_cidtogidmap_clone() {
    let map = CIDToGIDMap::Explicit(vec![1, 2, 3]);
    let map2 = map.clone();
    assert_eq!(map2.get_gid(0), 1);
}

#[test]
fn test_cidtogidmap_debug() {
    let map = CIDToGIDMap::Identity;
    let debug = format!("{:?}", map);
    assert!(debug.contains("Identity"));
}

// =========================================================================
// char_to_unicode — Type0 Identity encoding with large CID (> 0xFFFF)
// =========================================================================

// =========================================================================
// char_to_unicode — Type0 predefined CMap fallback (Priority 2b)
// =========================================================================

// =========================================================================
// gid_to_standard_glyph_name — boundary checks
// =========================================================================

#[test]
fn test_gid_to_standard_glyph_name_boundary_values() {
    // First valid entry
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0x20), Some("space"));
    // Last valid in basic ASCII
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0x7E), Some("asciitilde"));
    // Just before first valid
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0x1F), None);
    // 0x7F (DEL) is not mapped
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0x7F), None);
    // Last valid entry
    assert_eq!(FontInfo::gid_to_standard_glyph_name(0xFF), Some("ydieresis"));
}

// =========================================================================
// glyph_name_to_unicode — AGL completeness spot checks
// =========================================================================

#[test]
fn test_glyph_name_to_unicode_math_symbols() {
    assert_eq!(glyph_name_to_unicode("infinity"), Some('∞'));
    assert_eq!(glyph_name_to_unicode("notequal"), Some('≠'));
    assert_eq!(glyph_name_to_unicode("lessequal"), Some('≤'));
    assert_eq!(glyph_name_to_unicode("greaterequal"), Some('≥'));
}

#[test]
fn test_glyph_name_to_unicode_german_sharp_s() {
    assert_eq!(glyph_name_to_unicode("germandbls"), Some('ß'));
}

#[test]
fn test_glyph_name_to_unicode_copyright_registered() {
    assert_eq!(glyph_name_to_unicode("copyright"), Some('©'));
    assert_eq!(glyph_name_to_unicode("registered"), Some('®'));
    assert_eq!(glyph_name_to_unicode("trademark"), Some('™'));
}

// =========================================================================
// char_to_unicode — Type0 Identity-H with non-Identity ordering (CJK)
// =========================================================================

// =========================================================================
// char_to_unicode — UCS2/UTF16 encoding variant
// =========================================================================

// =========================================================================
// Standard encoding control char handling
// =========================================================================

#[test]
fn test_standard_encoding_winansi_control_range() {
    // Codes 0-31 are control range — WinAnsi doesn't map these
    assert_eq!(standard_encoding_lookup("WinAnsiEncoding", 0x00), None);
    assert_eq!(standard_encoding_lookup("WinAnsiEncoding", 0x01), None);
    assert_eq!(standard_encoding_lookup("WinAnsiEncoding", 0x1F), None);
}

// =========================================================================
// WinAnsi full extended range spot checks
// =========================================================================

#[test]
fn test_standard_encoding_winansi_full_extended() {
    // 0x85 → Horizontal ellipsis (U+2026)
    assert_eq!(standard_encoding_lookup("WinAnsiEncoding", 0x85), Some("\u{2026}".to_string()));
    // 0x99 → Trade mark sign (U+2122)
    assert_eq!(standard_encoding_lookup("WinAnsiEncoding", 0x99), Some("\u{2122}".to_string()));
    // 0xFF → Latin small letter y with diaeresis
    assert_eq!(standard_encoding_lookup("WinAnsiEncoding", 0xFF), Some("\u{00FF}".to_string()));
}

// ==========================================
// wrap_cff_in_opentype tests
// ==========================================

#[test]
fn test_wrap_cff_in_opentype_header() {
    // Minimal CFF data (version 1.0, hdrSize=4, offSize=1)
    let cff = vec![1, 0, 4, 1, 0, 0, 0, 0];
    let otf = super::wrap_cff_in_opentype(&cff);

    // Must start with 'OTTO' tag
    assert_eq!(&otf[0..4], b"OTTO");
    // numTables = 4 (CFF, head, hhea, maxp)
    assert_eq!(u16::from_be_bytes([otf[4], otf[5]]), 4);
    // Must contain the CFF data at some offset
    assert!(otf.windows(cff.len()).any(|w| w == &cff[..]));
}

#[test]
fn test_wrap_cff_in_opentype_contains_required_tables() {
    let cff = vec![1, 0, 4, 1, 0, 0, 0, 0, 0, 0, 0, 0];
    let otf = super::wrap_cff_in_opentype(&cff);

    // Check all 4 required table tags exist in the table directory
    // Table directory starts at offset 12, each record is 16 bytes
    let mut found_tables = Vec::new();
    for i in 0..4 {
        let offset = 12 + i * 16;
        let tag = std::str::from_utf8(&otf[offset..offset + 4]).unwrap_or("????");
        found_tables.push(tag.to_string());
    }
    found_tables.sort();
    assert_eq!(found_tables, vec!["CFF ", "head", "hhea", "maxp"]);
}

#[test]
fn test_wrap_cff_in_opentype_parseable() {
    // Create a minimal but valid CFF font stub
    let cff = vec![1, 0, 4, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let otf = super::wrap_cff_in_opentype(&cff);

    // ttf-parser should be able to parse the header (head + hhea + maxp)
    // without panicking, even if CFF data is minimal
    let result = ttf_parser::Face::parse(&otf, 0);
    // May fail on CFF content but should not panic on table parsing
    // The fact that it doesn't panic is the test
    let _ = result;
}

// ==========================================
// get_standard_font_width tests
// ==========================================

// ────────────────────────────────────────────────────────────────────────────
// Fix A / B / C tests (§9.10.2 Priority-3 guard + control filter + OOB CID)
// ────────────────────────────────────────────────────────────────────────────

/// CIDs number a renumbered subset's glyphs only when they run densely
/// from 1 and stay below the program's glyph count.
#[test]
fn test_cids_number_glyphs_densely_from_one_only() {
    let dense = |cids: &[u16], glyphs: u16| {
        cids_number_glyphs_densely_from_one(cids.iter().copied(), glyphs)
    };
    assert!(dense(&[3, 1, 2], 4));
    assert!(!dense(&[1, 2, 3], 3), "glyph 3 is past a three-glyph program");
    assert!(!dense(&[1, 3], 4), "a gap");
    assert!(!dense(&[0x41, 0x42], 0x100), "not from 1");
    assert!(!dense(&[], 4));
}

// =========================================================================
// Item 1 (v0.3.58) — decimal-point / punctuation glyph recovery.
// =========================================================================

/// A minimal in-memory PDF so `parse_encoding` (which takes `&PdfDocument`)
/// can run in a unit test. The encoding dict and /Differences array below
/// use only inline objects, so the document is never actually dereferenced.
fn minimal_pdf_doc() -> crate::document::PdfDocument {
    let pdf = b"%PDF-1.4\n\
            1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
            2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
            3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>\nendobj\n\
            xref\n\
            0 4\n\
            0000000000 65535 f \n\
            0000000009 00000 n \n\
            0000000058 00000 n \n\
            0000000115 00000 n \n\
            trailer\n<< /Size 4 /Root 1 0 R >>\n\
            startxref\n197\n%%EOF\n";
    crate::document::PdfDocument::from_bytes(pdf.to_vec()).expect("minimal PDF should parse")
}

/// A synthetic CMMI-like encoding dict that parks `/period` at code 58.
fn cmmi_like_encoding_obj() -> Object {
    let mut enc: HashMap<String, Object> = HashMap::new();
    enc.insert(
        "Differences".to_string(),
        Object::Array(vec![
            Object::Integer(44),
            Object::Name("arrowhookleft".to_string()),
            Object::Integer(58),
            Object::Name("period".to_string()),
        ]),
    );
    Object::Dictionary(enc)
}

/// Task 1 verify: the /Differences glyph name survives parse time.
#[test]
fn test_diff_glyph_names_retains_period_for_code_58() {
    let doc = minimal_pdf_doc();
    let (_enc, _multi, diff_names) =
        FontInfo::parse_encoding(&cmmi_like_encoding_obj(), &doc, None).unwrap();
    assert_eq!(diff_names.get(&58).map(String::as_str), Some("period"));
    assert_eq!(diff_names.get(&44).map(String::as_str), Some("arrowhookleft"));
}

/// Task 2 verify: the closed-set AGL punctuation helper.
#[test]
fn test_punctuation_unicode_for_glyph_name_closed_set() {
    assert_eq!(punctuation_unicode_for_glyph_name("period"), Some("."));
    assert_eq!(punctuation_unicode_for_glyph_name("comma"), Some(","));
    assert_eq!(punctuation_unicode_for_glyph_name("hyphen"), Some("-"));
    assert_eq!(punctuation_unicode_for_glyph_name("minus"), Some("\u{2212}"));
    // Anything outside the closed set → None (no over-generalisation).
    assert_eq!(punctuation_unicode_for_glyph_name("colon"), None);
    assert_eq!(punctuation_unicode_for_glyph_name("logicalnot"), None);
    assert_eq!(punctuation_unicode_for_glyph_name("A"), None);
}

/// Task 2 verify: the non-sensible-symbol predicate.
#[test]
fn test_is_non_sensible_symbol() {
    // Wrong symbols that should trigger recovery.
    assert!(is_non_sensible_symbol("\u{00AC}")); // ¬ logicalnot
    assert!(is_non_sensible_symbol("\u{2192}")); // → rightwards arrow
    assert!(is_non_sensible_symbol("\u{2212}")); // − minus sign (math operator)
                                                 // Sensible punctuation / digits / letters → false.
    assert!(!is_non_sensible_symbol("."));
    assert!(!is_non_sensible_symbol(","));
    assert!(!is_non_sensible_symbol("-"));
    assert!(!is_non_sensible_symbol("5"));
    assert!(!is_non_sensible_symbol("A"));
    // Empty / multi-char never qualifies.
    assert!(!is_non_sensible_symbol(""));
    assert!(!is_non_sensible_symbol("ff"));
}

/// A Type 3 font dictionary, direct, read through `from_dict` against an
/// empty document, with `entries` added.
fn type3_font(entries: &str) -> FontInfo {
    let content = format!(
        "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
             2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
             3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>\nendobj\n\
             4 0 obj\n<< /Type /Font /Subtype /Type3 /FontMatrix [0.001 0 0 0.001 0 0] \
             /FontBBox [0 0 500 500] /CharProcs << >> \
             /Encoding << /Differences [65 /a1] >> \
             /FirstChar 65 /LastChar 65 /Widths [700] {entries} >>\nendobj\n\
             5 0 obj\n<< /Type /FontDescriptor /FontName /Face-Indirect /Flags 32 >>\nendobj\n\
             trailer\n<< /Root 1 0 R >>\n%%EOF\n"
    );
    let mut pdf = b"%PDF-1.7\n".to_vec();
    pdf.extend_from_slice(content.as_bytes());
    let doc = crate::document::PdfDocument::from_bytes(pdf).expect("synthetic PDF must parse");
    let font_obj = doc
        .load_object(crate::object::ObjectRef::new(4, 0))
        .expect("load the font dictionary");
    FontInfo::from_dict(&font_obj, &doc).expect("FontInfo::from_dict")
}

/// Table 112 gives a Type 3 font no `/BaseFont`, and Table 122 requires
/// `/FontName` of a descriptor, which is where such a font is named.
#[test]
fn test_type3_name_is_the_descriptors_and_never_its_resource_key() {
    assert_eq!(type3_font("").base_font, "Unknown");
    // `/Name` is the font's key in the resources, no name of a face.
    assert_eq!(type3_font("/Name /OldName").base_font, "Unknown");
    assert_eq!(type3_font("/FontDescriptor 5 0 R").base_font, "Face-Indirect");
    assert_eq!(type3_font("/Name /OldName /FontDescriptor 5 0 R").base_font, "Face-Indirect");
    assert_eq!(
        type3_font("/FontDescriptor << /FontName /Face-Direct >>").base_font,
        "Face-Direct"
    );
    // A descriptor that breaks its own rule names nothing.
    assert_eq!(
        type3_font("/Name /OldName /FontDescriptor << /Flags 32 >>").base_font,
        "Unknown"
    );
    assert_eq!(type3_font("/Name /X /FontDescriptor << /FontName / >>").base_font, "Unknown");
}

/// The glyph name `hyphen` must reach a hyphen, and the alternative
/// spellings a producer may use for the same glyph must too.
#[test]
fn test_soft_hyphen_glyph_names_decode_to_a_hyphen() {
    for name in ["hyphen", "sfthyphen", "softhyphen", "uni00AD"] {
        assert_eq!(
            punctuation_unicode_for_glyph_name(name),
            Some("-"),
            "glyph name {name:?} is typographically a hyphen (Annex D note 5)"
        );
    }
}

/// The counter-case, and the one that keeps this narrow: only
/// **WinAnsiEncoding** duplicates the hyphen at this code. StandardEncoding
/// puts `guilsinglright` there and MacRomanEncoding puts `notequal`, and
/// Annex D says nothing about either — so both must be untouched.
#[test]
fn standard_and_macroman_0xad_are_untouched() {
    assert_eq!(
        standard_encoding_lookup("StandardEncoding", 0xAD).as_deref(),
        Some("\u{203A}"),
        "StandardEncoding 0xAD is guilsinglright, not a hyphen"
    );
    assert_eq!(
        standard_encoding_lookup("MacRomanEncoding", 0xAD).as_deref(),
        Some("\u{2260}"),
        "MacRomanEncoding 0xAD is notequal, not a hyphen"
    );
}

/// The `/W` table answers every CID as the width map it was built from
/// does, whether its CIDs lie close together (a vector) or far apart (a
/// sorted list).
#[test]
fn test_the_cid_width_table_gives_every_cid_the_width_of_its_map() {
    let mut state: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = move |n: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state % n
    };
    for round in 0..40 {
        let span = [16, 300, 5000, 65_536][round % 4];
        let base = next(65_536 - span.min(65_535)) as u16;
        let count = 1 + next(if round % 3 == 0 { 8 } else { 600 });
        let map: HashMap<u16, f32> = (0..count)
            .map(|_| {
                let cid = base.saturating_add(next(span) as u16);
                (cid, next(2000) as f32 / 2.0)
            })
            .collect();
        let table = CidWidthTable::new(&map);
        for cid in 0..=u16::MAX {
            assert_eq!(table.get(cid), map.get(&cid).copied(), "round {round} cid {cid}");
        }
    }
    assert!(matches!(
        CidWidthTable::new(&HashMap::from([(1, 500.0), (60_000, 600.0)])),
        CidWidthTable::Sparse(_)
    ));
    assert!(matches!(
        CidWidthTable::new(&HashMap::from([(1, 500.0), (3, 600.0)])),
        CidWidthTable::Dense { .. }
    ));
}
