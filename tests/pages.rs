//! The text of pages.

mod made;

use made::{objects, pdf, replaced, stream, text, with_texts};
use valinor_pdf::{pages, range, Refusal};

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

/// Scanned pages have no text either, but they have something to look at.
#[test]
fn a_file_without_any_of_what_draws_its_pages_is_unreadable() {
    let mut whole = objects(&["", ""]);
    assert_eq!(trimmed(pdf(&whole)), ["", ""]);
    whole.truncate(4);
    assert_eq!(pages(pdf(&whole)), Err(Refusal::Unreadable));
    whole[3] = b"<< /Type /Page /Parent 2 0 R >>".to_vec();
    assert_eq!(trimmed(pdf(&whole))[0], "");
}

/// The pages are those that the tree lists: a node that says it has more or
/// fewer doesn't move, repeat or hide any, and a page that nothing lists was
/// deleted.
#[test]
fn wrong_counts_change_no_page() {
    let mut objects = objects(&[&text("uno"), &text("dos"), &text("tres"), &text("borrada")]);
    objects.push(Vec::new());
    for (of_all, of_node) in [(3, 2), (2, 1), (3, 3), (0, 0), (7, 1_000_000), (3, -1)] {
        objects[1] = format!(
            "<< /Type /Pages /Kids [12 0 R 8 0 R] /Count {of_all} /MediaBox [0 0 612 792] \
             /Resources << /Font << /F1 3 0 R >> >> >>"
        )
        .into_bytes();
        objects[11] =
            format!("<< /Type /Pages /Parent 2 0 R /Kids [4 0 R 6 0 R] /Count {of_node} >>")
                .into_bytes();
        let whole = pdf(&objects);
        assert_eq!(trimmed(whole.clone()), ["uno", "dos", "tres"], "{of_all} {of_node}");
        assert_eq!(trimmed(range(whole.clone(), 3, 3).unwrap()), ["tres"]);
        assert_eq!(range(whole, 4, 4), Err(Refusal::Unreadable));
    }
}

#[test]
fn a_page_that_is_missing_keeps_its_place() {
    for missing in ["99 0 R", "3", "(a)", "2 0 R"] {
        let mut objects = objects(&[&text("uno"), &text("tres")]);
        objects[1] = format!(
            "<< /Type /Pages /Kids [4 0 R {missing} 6 0 R] /Count 7 /MediaBox [0 0 612 792] \
             /Resources << /Font << /F1 3 0 R >> >> >>"
        )
        .into_bytes();
        let whole = pdf(&objects);
        assert_eq!(trimmed(whole.clone()), ["uno", "", "tres"], "{missing}");
        assert_eq!(range(whole, 2, 2), Err(Refusal::Unreadable));
    }
}

/// Nothing says in which order they are, but it's better than no page.
#[test]
fn a_tree_that_leads_nowhere_leaves_the_pages_that_the_file_holds() {
    let mut objects = objects(&[&text("uno"), &text("dos")]);
    objects[1] = b"<< /Type /Pages /Kids [2 0 R] /Count 2 >>".to_vec();
    for i in [3, 5] {
        let own = b"/Resources << /Font << /F1 3 0 R >> >> /MediaBox [0 0 612 792] /Contents";
        objects[i] = replaced(&objects[i], b"/Contents", own);
    }
    let whole = pdf(&objects);
    assert_eq!(trimmed(whole.clone()), ["uno", "dos"]);
    assert_eq!(trimmed(range(whole, 2, 2).unwrap()), ["dos"]);
    objects[1] = b"<< /Type /Pages /Count 2 >>".to_vec();
    assert_eq!(trimmed(pdf(&objects)), ["uno", "dos"]);
    objects[1] = b"<< /Type /Pages /Kids [] /Count 0 >>".to_vec();
    assert!(!pages(pdf(&objects)).is_ok_and(|pages| !pages.is_empty()));
}

#[test]
fn a_stream_without_its_end_is_read_by_its_length() {
    for end in [&b""[..], b"ends'ream\n", b"endstrea\xFF\n"] {
        let damaged = replaced(&with_texts(&["uno", "dos"]), b"endstream\n", end);
        assert_eq!(trimmed(damaged), ["uno", "dos"]);
    }
}

#[test]
fn a_page_whose_type_is_damaged_keeps_its_place() {
    let whole = with_texts(&["uno", "dos", "tres"]);
    let page = b"/Page /Parent 2 0 R /Contents 7";
    let damaged = replaced(&whole, page, b"/Fage /Parent 2 0 R /Contents 7");
    assert_eq!(trimmed(damaged), ["uno", "dos", "tres"]);
}

#[test]
fn a_name_with_a_space_costs_only_itself() {
    let mut objects = objects(&[&text("uno")]);
    objects[2] = b"<< /BaseFont /Arial Unicode MS /Type /Font /Subtype /TrueType \
        /Encoding /WinAnsiEncoding >>"
        .to_vec();
    assert_eq!(trimmed(pdf(&objects)), ["uno"]);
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

/// Each hyphen that ends a line is an element of its own, with the same text
/// as the others, and lines without one are between them.
#[test]
fn words_hyphenated_in_a_tagged_pdf_are_whole() {
    let lines = [
        ("Se dicta esta senten", true),
        ("cia, que se noti", true),
        ("fica hoy mismo en los estrados", false),
        ("del juzgado al deman", true),
        ("dado", false),
    ];
    let mut content = String::from("BT /F1 12 Tf 14 TL 72 700 Td ");
    let mut elements = String::new();
    let mut id = 0;
    for (line, hyphen) in lines {
        let element = "/Type /StructElem /S /Span /P 6 0 R /Pg 4 0 R";
        content += &format!("/Span << /MCID {id} >> BDC ({line}) Tj EMC ");
        elements += &format!("<< {element} /K {id} >> ");
        id += 1;
        if hyphen {
            content += &format!("/Span << /MCID {id} >> BDC (-) Tj EMC ");
            elements += &format!("<< {element} /ActualText <FEFF00AD> /K {id} >> ");
            id += 1;
        }
        content += "T* ";
    }
    content += "ET";
    let mut objects = objects(&[&content]);
    objects[0] = b"<< /Type /Catalog /Pages 2 0 R /MarkInfo << /Marked true >> \
        /StructTreeRoot 7 0 R >>"
        .to_vec();
    objects[3] = b"<< /Type /Page /Parent 2 0 R /Contents 5 0 R /StructParents 0 >>".to_vec();
    objects.push(
        format!("<< /Type /StructElem /S /P /P 7 0 R /Pg 4 0 R /K [{elements}] >>").into_bytes(),
    );
    objects.push(b"<< /Type /StructTreeRoot /K 6 0 R >>".to_vec());
    let read = trimmed(pdf(&objects)).remove(0);
    for word in ["sentencia,", "notifica", "demandado"] {
        assert!(read.split_whitespace().any(|w| w == word), "{word}: {read}");
    }
}

#[test]
fn text_far_from_any_page_takes_no_time() {
    let far = "BT /F1 4294967296 Tf 1 0 0 1 9000000000 9000000000 Tm (b) Tj ET";
    assert_eq!(page(&format!("{} {far}", text("uno"))), "uno");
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

/// Its pages would pass for scanned ones.
#[test]
fn what_is_encrypted_in_a_way_that_cannot_be_read_is_protected() {
    let keys = "/O (................................) /U (................................)";
    for encryption in [
        "/Filter /Adobe.PubSec /SubFilter /adbe.pkcs7.s5 /V 4 /R 4 /Recipients [(a)]".to_string(),
        "/Filter /Another /V 1".to_string(),
        format!("/Filter /Standard /V 9 /R 9 /P -4 {keys}"),
        format!("/Filter /Standard /V 4 /R 4 /P -4 {keys} /StmF /A /CF << /A << /CFM /B >> >>"),
    ] {
        let trailer = format!("/Root 1 0 R /ID [(a) (a)] /Encrypt << {encryption} >>");
        let whole = replaced(&with_texts(&["uno"]), b"/Root 1 0 R", trailer.as_bytes());
        assert_eq!(pages(whole.clone()), Err(Refusal::Protected), "{encryption}");
        assert_eq!(range(whole, 1, 1), Err(Refusal::Protected), "{encryption}");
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

/// Each range of a font can be of every character, and have a long text for
/// each, so few bytes ask for a lot.
#[test]
fn a_greedy_font_costs_only_itself() {
    let widths = |entry: &str| format!("[{}]", entry.repeat(50_000));
    let map = |text: &str| {
        format!(
            "begincmap 1 begincodespacerange <0000> <FFFF> endcodespacerange \
             1 beginbfrange <0000> <FFFF> <{text}> endbfrange endcmap"
        )
    };
    for (widths, map, read) in [
        (format!("/W {}", widths("0 65535 500 ")), map("0000"), "AB"),
        (format!("/W2 {}", widths("0 65535 500 1 1 ")), map("0000"), "AB"),
        (String::new(), map(&"0061".repeat(20_000)), ""),
    ] {
        let mut objects = objects(&["BT /F1 12 Tf 72 700 Td <00410042> Tj ET", &text("dos")]);
        objects[5] = b"<< /Type /Page /Parent 2 0 R /Contents 7 0 R \
            /Resources << /Font << /F1 10 0 R >> >> >>"
            .to_vec();
        objects[2] = b"<< /Type /Font /Subtype /Type0 /BaseFont /A /Encoding /Identity-H \
            /DescendantFonts [8 0 R] /ToUnicode 9 0 R >>"
            .to_vec();
        objects.push(
            format!(
                "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /A {widths} /CIDSystemInfo \
                 << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> >>"
            )
            .into_bytes(),
        );
        objects.push(stream("", map.as_bytes()));
        objects.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec());
        let start = std::time::Instant::now();
        let read_here = trimmed(pdf(&objects));
        assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
        assert_eq!(read_here[1], "dos");
        assert!(read_here[0].contains(read), "{}", read_here[0]);
    }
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
