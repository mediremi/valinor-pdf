//! Parts of the library for `fuzz/`, whose targets reach further into them
//! than a whole PDF would. Only `cargo fuzz` compiles it.

use crate::content::parser;
use crate::encryption::EncryptionHandler;
use crate::fonts::cff_encoding::{self, CffGlyphNames};
use crate::fonts::cmap;
use crate::fonts::truetype_cmap::TrueTypeCMap;
use crate::fonts::type1_encoding::parse_type1_encoding_text;
use crate::fonts::type1_program::Type1Program;
use crate::object::Object;
use crate::PdfDocument;

/// Reads the first pages of a PDF twice, and then from the last to the first with
/// nothing read before: a page's text can't depend on which others were read.
///
/// Reading twice is what PDFOxide's own targets do.
pub fn read_again(pdf: &[u8]) {
    let open = || PdfDocument::from_bytes(pdf.to_vec()).ok();
    let options = crate::converters::ConversionOptions {
        extract_tables: true,
        ..Default::default()
    };
    let read = |document: &PdfDocument, page| document.extract_text_with_options(page, &options);
    let (Some(first), Some(second)) = (open(), open()) else {
        return;
    };
    let count = first.page_count().unwrap_or(0).min(8);
    let texts: Vec<_> = (0..count).map(|page| read(&first, page).ok()).collect();
    for page in (0..count).rev() {
        assert!(read(&first, page).ok() == texts[page], "a page reads otherwise again");
        assert!(read(&second, page).ok() == texts[page], "a page reads otherwise on its own");
    }
}

/// Decodes a stream that has the `dictionary` and `data` given.
pub fn decode(dictionary: &[u8], data: Vec<u8>) -> Option<Vec<u8>> {
    let dict = dictionary_in(dictionary)?;
    let data = data.into();
    Object::Stream { dict, data }.decode_stream_data().ok()
}

/// What each way of decrypting `data` gives, with an `/Encrypt` dictionary that
/// needn't have the right password in it.
pub fn decrypt(dictionary: &[u8], id: &[u8], data: &[u8]) -> Vec<Option<Vec<u8>>> {
    let mut read = Vec::new();
    let Some(dict) = dictionary_in(dictionary) else {
        return read;
    };
    let mut filters: Vec<String> = match dict.get("CF") {
        Some(Object::Dictionary(filters)) => filters.keys().cloned().collect(),
        _ => Vec::new(),
    };
    // A dictionary's names have no order of their own
    filters.sort();
    let Ok(mut handler) = EncryptionHandler::new(&Object::Dictionary(dict), id.to_vec()) else {
        return read;
    };
    for unlocked in [false, true] {
        if unlocked {
            handler.unlock();
        } else {
            let _ = handler.authenticate(b"");
        }
        let _ = handler.perms_disagree_with_p();
        for number in [1, u32::MAX] {
            read.push(handler.decrypt_stream(data, number, 0).ok());
            read.push(handler.decrypt_string(data, number, 0).ok());
            read.push(handler.decrypt_embedded_file(data, number, 0).ok());
        }
        for filter in &filters {
            read.push(handler.decrypt_with_crypt_filter(filter, data).ok());
        }
    }
    read
}

/// Whether a password opens what an `/Encrypt` dictionary is of.
pub fn opens(dictionary: &[u8], id: &[u8], password: &[u8]) -> bool {
    let dict = Object::Dictionary(dictionary_in(dictionary).unwrap_or_default());
    EncryptionHandler::new(&dict, id.to_vec())
        .and_then(|mut handler| handler.authenticate(password))
        .unwrap_or(false)
}

/// Reads a CMap from a font's `/ToUnicode`.
pub fn read_to_unicode(data: &[u8]) {
    if let Ok(cmap) = cmap::parse_tounicode_cmap(data) {
        for code in codes() {
            let _ = cmap.get(&code);
        }
        let _ = (cmap.space_code(), cmap.lowest_code_for('a'), cmap.len());
    }
}

/// Reads a CMap from a composite font's `/Encoding`.
pub fn read_cid_cmap(data: &[u8]) {
    let cmap = cmap::parse_cid_cmap(data);
    for code in codes() {
        let _ = (cmap.cid(code), cmap.notdef_cid(code));
        let _ = cmap.code_len_wanted(&code.to_be_bytes());
    }
}

/// Reads a font's program as each kind that a PDF can have in it.
pub fn read_font_program(data: &[u8]) {
    let _ = cff_encoding::parse_cff_weight_name(data);
    let _ = cff_encoding::parse_cff_font_matrix_scale(data);
    let _ = cff_encoding::parse_cff_cid_to_gid(data);
    let _ = cff_encoding::parse_cff_encoding_text(data);
    let _ = cff_encoding::parse_cff_builtin_encoding(data);
    let _ = cff_encoding::parse_cff_gid_mapping(data);
    let _ = CffGlyphNames::parse(data);
    if let Ok(cmap) = TrueTypeCMap::from_font_data(data) {
        for code in codes() {
            let _ = (cmap.code_to_gid(code as u16), cmap.get_unicode(code as u16));
        }
    }
    let _ = parse_type1_encoding_text(data);
    if let Some(program) = Type1Program::parse(data) {
        for name in program.builtin_encoding.values() {
            let _ = program.glyph(name);
        }
    }
}

/// Reads what draws a page, in each way that the library does, and the same
/// bytes as an object and as a function, which are written alike.
pub fn read_content(data: &[u8]) {
    let _ = crate::parser::parse_object(data);
    if let Ok(program) = crate::functions::Program::compile(data) {
        let _ = program.evaluate(&[0.0, 0.5, -1.0, 300.0]);
    }
    let _ = parser::each_operator(data, |_| Ok(()));
    let _ = parser::parse_and_execute_text_only(data, |_| Ok(()));
    parser::for_each_wanted_operator(data, |_| true, |_| ());
    let _ = parser::may_draw_a_path(data);
}

fn dictionary_in(text: &[u8]) -> Option<std::collections::HashMap<String, Object>> {
    match crate::parser::parse_object(text) {
        Ok((_, Object::Dictionary(dict))) => Some(dict),
        _ => None,
    }
}

/// Every code of one byte, and some of the longer ones.
fn codes() -> impl Iterator<Item = u32> {
    (0..=0xFF).chain((8..32).flat_map(|bit| [(1 << bit) - 1, 1 << bit, u32::MAX >> (bit - 8)]))
}
