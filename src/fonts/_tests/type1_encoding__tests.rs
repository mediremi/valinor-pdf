use super::*;

/// A built-in encoding that names only a font's own glyphs (`a19`, `a23`
/// of ZapfDingbats) reads through the names the caller supplies, and is
/// nothing without them.
#[test]
fn test_a_built_in_encoding_of_font_glyph_names_reads_through_the_fonts_names() {
    let program = b"%!PS-AdobeFont-1.0: XXXXXX+Dingbats\n/Encoding 256 array\n\
            0 1 255 {1 index exch /.notdef put} for\ndup 51 /a19 put\ndup 55 /a23 put\n\
            readonly def\ncurrentdict end\ncurrentfile eexec\n";
    let names = |n: &str| match n {
        "a19" => Some('\u{2713}'),
        "a23" => Some('\u{2717}'),
        _ => None,
    };
    let map = parse_type1_encoding_text_with(program, names).expect("an encoding");
    assert_eq!(map.get(&51).map(String::as_str), Some("\u{2713}"));
    assert_eq!(map.get(&55).map(String::as_str), Some("\u{2717}"));
    assert!(parse_type1_encoding_text(program).is_none());
}
