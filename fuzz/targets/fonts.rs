//! Reads any font. The first byte of the input, from 0 to 4, says what the rest is: a CMap,
//! a font's program, or the font's dictionary and what it refers to.
#![no_main]

use libfuzzer_sys::fuzz_target;
use valinor_pdf::fuzzing;
use valinor_pdf_fuzz::{objects_in, stream, with_stack, with_table};

/// What comes before the font, which is number 5. The page writes with every
/// code of one byte, and with some of two.
fn page() -> Vec<Vec<u8>> {
    let codes: String = (0..=255).map(|code| format!("{code:02X}")).collect();
    let content =
        format!("BT /F1 12 Tf 9 700 Td <{codes}> Tj 0 -20 Td <0001000220AC4E00FFFF> Tj ET");
    let mut objects = objects_in(
        b"<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
          << /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
          << /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R \
             /Resources << /Font << /F1 5 0 R >> >> >>",
    );
    objects.push(stream(b"<<", content.as_bytes()));
    objects
}

/// A font with `program` in it.
fn with_program(program: &[u8]) -> Vec<Vec<u8>> {
    let mut font = objects_in(
        b"<< /Type /Font /Subtype /TrueType /BaseFont /Made /FontDescriptor 6 0 R >>\nendobj\n\
          << /Type /FontDescriptor /FontName /Made /Flags 4 /FontFile 7 0 R \
             /FontFile2 7 0 R /FontFile3 7 0 R >>",
    );
    font.push(stream(b"<< /Subtype /OpenType", program));
    font
}

fn read(font: Vec<Vec<u8>>) {
    let objects = [page(), font].concat();
    let _ = valinor_pdf::pages(with_table(&objects));
}

fuzz_target!(|input: &[u8]| {
    with_stack(input, |input| {
        let Some((kind, input)) = input.split_first() else {
            return;
        };
        match kind.wrapping_sub(b'0') % 5 {
            0 => fuzzing::read_to_unicode(input),
            1 => fuzzing::read_cid_cmap(input),
            2 => fuzzing::read_font_program(input),
            3 => read(with_program(input)),
            _ => read(objects_in(input)),
        }
    });
});
