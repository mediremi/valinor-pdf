//! The text of pages.

mod made;

use made::{objects, pdf, replaced, stream, text, with_texts};
use valinor_pdf::{pages, Refusal};

fn trimmed(pdf: Vec<u8>) -> Vec<String> {
    pages(pdf)
        .unwrap()
        .iter()
        .map(|page| page.trim().to_string())
        .collect()
}

/// The only page of a PDF that draws `content`, on one line.
fn page(content: &str) -> String {
    let page = trimmed(pdf(&objects(&[content]))).remove(0);
    page.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn each_page_has_its_text_in_its_place() {
    assert_eq!(trimmed(with_texts(&["one", "", "three", ""])), ["one", "", "three", ""]);
}

#[test]
fn a_form_feed_in_a_page_makes_no_other_page() {
    assert_eq!(pages(with_texts(&["one\\ftwo", "three"])).unwrap().len(), 2);
}

/// As some scanners write them: the table of objects says that everything is
/// one byte further, and a carriage return alone starts each stream.
#[test]
fn a_table_of_objects_off_by_one_is_put_right() {
    let whole = with_texts(&["uno", "dos"]);
    let start = whole.windows(5).position(|w| w == b"xref\n").unwrap();
    let mut damaged = replaced(&whole, b"stream\nBT", b"stream\rBT");
    for (i, line) in String::from_utf8(whole[start..].to_vec())
        .unwrap()
        .lines()
        .enumerate()
    {
        if let (3..=9, Some(offset)) = (i, line.strip_suffix(" 00000 n ")) {
            let further = format!("{:010}", offset.parse::<usize>().unwrap() + 1);
            damaged = replaced(&damaged, offset.as_bytes(), further.as_bytes());
        }
    }
    let damaged = replaced(
        &damaged,
        format!("startxref\n{start}").as_bytes(),
        format!("startxref\n{}", start + 1).as_bytes(),
    );
    assert_eq!(trimmed(damaged), ["uno", "dos"]);
}

#[test]
fn a_file_cut_short_has_the_pages_that_are_left() {
    let mut whole = with_texts(&["uno", "dos", "tres"]);
    let cut = whole.windows(8).position(|w| w == b"9 0 obj\n").unwrap();
    whole.truncate(cut);
    assert_eq!(trimmed(whole)[..2], ["uno", "dos"]);
}

#[test]
fn headings_set_with_room_between_their_letters_are_words() {
    let below = "0 -30 Td (El juzgado dicta lo siguiente.) Tj ET";
    for (heading, word) in [
        ("(R E S U L T A N D O) Tj", "RESULTANDO"),
        ("(R E S U E L V E :) Tj", "RESUELVE :"),
        ("(R E S U E L V E:) Tj", "RESUELVE:"),
        ("(P R I M E R O.- Se declara) Tj", "PRIMERO.- Se declara"),
        ("(V I S T O S   Y   C O N S I D E R A N D O) Tj", "VISTOS Y CONSIDERANDO"),
        ("8 Tc (SENTENCIA DEFINITIVA) Tj 0 Tc", "SENTENCIA DEFINITIVA"),
        ("[(A) -300 (C) -300 (U) -300 (E) -300 (R) -300 (D) -300 (O)] TJ", "ACUERDO"),
    ] {
        let read = page(&format!("BT /F1 12 Tf 72 700 Td {heading} {below}"));
        assert_eq!(read, format!("{word} El juzgado dicta lo siguiente."), "{heading}");
    }
}

#[test]
fn initials_and_options_stay_apart() {
    for kept in ["J A R", "A B C D E", "a e i o u", "1 2 3 4 5"] {
        assert_eq!(page(&text(kept)), kept);
    }
}

#[test]
fn ligatures_are_letters() {
    let mut objects = objects(&["BT /F1 12 Tf 72 700 Td (o\\001cio y con\\002icto) Tj ET"]);
    objects[2] = b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding \
        << /BaseEncoding /WinAnsiEncoding /Differences [1 /fi /fl] >> >>"
        .to_vec();
    assert_eq!(trimmed(pdf(&objects)), ["oficio y conflicto"]);
}

#[test]
fn what_needs_a_password_is_told_from_what_is_damaged() {
    let read = |name: &str| pages(std::fs::read(format!("tests/files/{name}.pdf")).unwrap());
    for name in [
        "password-aes256",
        "password-rc4",
        "password-aes256-object-streams",
    ] {
        assert_eq!(read(name), Err(Refusal::Protected), "{name}");
    }
    for name in [
        "empty-password-aes256",
        "empty-password-aes128",
        "empty-password-rc4",
        "empty-password-rc4-40",
    ] {
        assert_eq!(read(name).unwrap()[0].trim(), "uno", "{name}");
    }
    let whole = with_texts(&["uno"]);
    for damaged in [&b""[..], b"%PDF-1.4", b"<html></html>", &whole[..60]] {
        assert_eq!(pages(damaged.to_vec()), Err(Refusal::Unreadable));
    }
}

#[test]
fn a_bomb_is_an_answer() {
    // Each filter expands what the one before it gives
    let mut data = vec![b' '; 200_000_000];
    for _ in 0..3 {
        let best = flate2::Compression::best();
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), best);
        std::io::Write::write_all(&mut encoder, &data).unwrap();
        data = encoder.finish().unwrap();
    }
    let mut objects = objects(&["", &text("dos")]);
    objects[4] = stream("/Filter [/FlateDecode /FlateDecode /FlateDecode]", &data);
    assert_eq!(trimmed(pdf(&objects)), ["", "dos"]);
}

#[test]
fn deep_nesting_is_an_answer() {
    for nested in ["[", "<< /A "] {
        let mut objects = objects(&[&text("uno")]);
        objects.push(nested.repeat(200_000).into_bytes());
        objects[3] = b"<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Annots 6 0 R >>".to_vec();
        assert_eq!(pages(pdf(&objects)).unwrap().len(), 1);
    }
}
