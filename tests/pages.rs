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

/// The pages after it would have the wrong numbers. Object 8 is a font, and 9
/// is a page that says that it's a list of them.
#[test]
fn what_is_not_a_page_keeps_its_place() {
    for (kid, count, second) in [
        ("99 0 R", 3, ""),
        ("3", 7, ""),
        ("(a)", 7, ""),
        ("null", 7, ""),
        ("3 0 R", 7, ""),
        ("8 0 R", 7, ""),
        ("9 0 R", 7, "dos"),
        ("10 0 R", 7, ""),
    ] {
        let mut objects = objects(&[&text("uno"), &text("tres")]);
        objects[1] = format!(
            "<< /Type /Pages /Kids [4 0 R {kid} 6 0 R] /Count {count} /MediaBox [0 0 612 792] \
             /Resources << /Font << /F1 3 0 R >> >> >>"
        )
        .into_bytes();
        objects.push(b"<< /Type /Foo >>".to_vec());
        objects.push(b"<< /Type /Pages /Parent 2 0 R /Contents 11 0 R >>".to_vec());
        objects.push(b"<< /Type /Pages /Parent 2 0 R >>".to_vec());
        objects.push(stream("", text("dos").as_bytes()));
        let whole = pdf(&objects);
        assert_eq!(trimmed(whole.clone()), ["uno", second, "tres"], "{kid}");
        assert_eq!(range(whole.clone(), 2, 2).is_ok(), !second.is_empty(), "{kid}");
        assert_eq!(trimmed(range(whole, 3, 3).unwrap()), ["tres"], "{kid}");
    }
}

/// It could have been a list of any number of pages.
#[test]
fn a_page_that_may_be_many_leaves_none_with_a_number() {
    for (kid, count) in [("99 0 R", 7), ("8 0 R", 3)] {
        let mut objects = objects(&[&text("uno"), &text("tres")]);
        objects[1] =
            format!("<< /Type /Pages /Kids [4 0 R {kid} 6 0 R] /Count {count} >>").into_bytes();
        objects.push(b"<< /Type /Pages /Parent 2 0 R /Count 5 >>".to_vec());
        assert_eq!(pages(pdf(&objects)), Err(Refusal::Unreadable), "{kid}");
        assert_eq!(range(pdf(&objects), 1, 1), Err(Refusal::Unreadable), "{kid}");
    }
}

/// As every other reader does.
#[test]
fn a_list_of_pages_that_has_itself_takes_no_place() {
    let mut objects = objects(&[&text("uno"), &text("dos")]);
    let tree = replaced(&objects[1], b"[4 0 R", b"[4 0 R 2 0 R");
    objects[1] = tree;
    assert_eq!(trimmed(pdf(&objects)), ["uno", "dos"]);
}

/// The objects of a PDF whose catalog says that its pages are in an object
/// that there isn't.
fn without_its_root(root: &str) -> Vec<Vec<u8>> {
    let mut objects = objects(&[&text("uno"), &text("dos")]);
    objects[0] = b"<< /Type /Catalog /Pages 99 0 R >>".to_vec();
    objects[1] = [root.as_bytes(), &objects[1][2..]].concat();
    objects
}

#[test]
fn pages_whose_order_nothing_says_are_refused() {
    // What lists them is still there, if nothing leads to it
    let whole = pdf(&without_its_root("<< "));
    assert_eq!(trimmed(whole.clone()), ["uno", "dos"]);
    assert_eq!(trimmed(range(whole, 2, 2).unwrap()), ["dos"]);
    // It's a part of another that isn't
    let part = pdf(&without_its_root("<< /Parent 98 0 R "));
    assert_eq!(pages(part.clone()), Err(Refusal::Unreadable));
    assert_eq!(range(part, 1, 1), Err(Refusal::Unreadable));
    // It lists fewer than it says
    let whole = pdf(&without_its_root("<< "));
    let fewer = replaced(&whole, b"/Count 2", b"/Count 3");
    assert_eq!(pages(fewer), Err(Refusal::Unreadable));
    for tree in [
        &b"<< /Type /Pages /Kids [2 0 R] /Count 2 >>"[..],
        b"<< /Type /Pages /Count 2 >>",
    ] {
        let mut objects = objects(&[&text("uno"), &text("dos")]);
        objects[1] = tree.to_vec();
        assert_eq!(pages(pdf(&objects)), Err(Refusal::Unreadable));
    }
    let mut objects = objects(&[&text("uno"), &text("dos")]);
    objects[1] = b"<< /Type /Pages /Kids [] /Count 0 >>".to_vec();
    assert!(!pages(pdf(&objects)).is_ok_and(|pages| !pages.is_empty()));
}

/// A linearized file has its first page before the others and what lists them
/// at its end, and says which is the first and how many there are.
#[test]
fn a_linearized_file_cut_short_has_its_pages_in_order_or_none() {
    let whole = std::fs::read("tests/files/linearized.pdf").unwrap();
    assert_eq!(trimmed(whole.clone()), ["uno", "dos", "tres"]);
    let mut read = 0;
    for cut in 1..whole.len() {
        let cut = whole[..cut].to_vec();
        if let Ok(pages) = pages(cut.clone()) {
            assert_eq!(pages.len(), 3);
            for (page, text) in pages.iter().zip(["uno", "dos", "tres"]) {
                assert!([text, ""].contains(&page.trim()), "{page} for {text}");
            }
            read += 1;
        }
        if let Ok(range) = range(cut, 2, 2) {
            assert_eq!(trimmed(range), ["dos"]);
        }
    }
    assert!(read > 0);
    // One that has been added to can have others
    let list = whole.windows(9).position(|w| w == b"\n5 0 obj\n").unwrap();
    let cut = &whole[..list];
    assert_eq!(trimmed(cut.to_vec()), ["uno", "dos", "tres"]);
    let longer = [cut, &vec![b' '; whole.len()]].concat();
    assert_eq!(pages(longer), Err(Refusal::Unreadable));
}

/// The version before a change is whole, but it isn't the document.
#[test]
fn a_file_cut_short_in_a_change_to_it_is_refused() {
    let whole = with_texts(&["uno", "dos"]);
    let start = whole.windows(5).position(|w| w == b"xref\n").unwrap();
    let change = "2 0 obj\n<< /Type /Pages /Kids [4 0 R 6 0 R 4 0 R] /Count 3 /MediaBox \
        [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> >>\nendobj\n";
    let table = format!(
        "xref\n2 1\n{:010} 00000 n \ntrailer\n<< /Root 1 0 R /Size 8 /Prev {start} >>\n\
         startxref\n{}\n%%EOF\n",
        whole.len(),
        whole.len() + change.len(),
    );
    let changed = [&whole, change.as_bytes(), table.as_bytes()].concat();
    assert_eq!(trimmed(changed.clone()), ["uno", "dos", "uno"]);
    let cut = |lost: usize| changed[..changed.len() - lost].to_vec();
    assert_eq!(trimmed(cut(6)), ["uno", "dos", "uno"]);
    for lost in [table.len(), table.len() + 9, table.len() + 100] {
        let cut = cut(lost);
        assert_eq!(pages(cut), Err(Refusal::Unreadable), "{lost}");
    }
    for other in [
        &b"\0\0\0"[..],
        b"some obj text",
        b"<p>5 obj ok</p>\n<p>\n15 obj and 7 8 obj\n6 7 8 obj</p>",
        b"\nx1 0 obj\n",
    ] {
        assert_eq!(trimmed([&whole, other].concat()), ["uno", "dos"]);
    }
}

/// What a page inherits is looked for in what it says lists it.
#[test]
fn a_page_found_without_its_list_has_what_it_inherits() {
    let with = |parent: &str| {
        let mut objects = without_its_root("<< /Parent 98 0 R /Rotate 90 ");
        objects[3] = replaced(&objects[3], b"/Parent 2 0 R", parent.as_bytes());
        objects.push(b"<< /Type /Pages /Parent 8 0 R >>".to_vec());
        let start = b"%PDF-1.7\n90 0 obj\n<< /Linearized 1 /L 99999 /N 2 /O 4 >>\nendobj\n";
        replaced(&pdf(&objects), b"%PDF-1.7\n", start)
    };
    let made = range(with("/Parent 2 0 R"), 1, 2).unwrap();
    assert_eq!(trimmed(made.clone()), ["uno", "dos"]);
    assert_eq!(made.windows(10).filter(|w| w == b"/Rotate 90").count(), 2);
    for lost in ["/Parent 97 0 R", "/Parent 8 0 R", "/A 1"] {
        let lost = with(lost);
        assert_eq!(range(lost.clone(), 1, 1), Err(Refusal::Unreadable));
        assert_eq!(trimmed(range(lost, 2, 2).unwrap()), ["dos"]);
    }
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
        ("(E X P. 1 2 3 / 2 0 0 0) Tj", "E X P. 123/2000"),
        ("(5  1 2 / 1 9 9 8) Tj", "5 12/1998"),
        ("8 Tc (SENTENCIA DEFINITIVA) Tj 0 Tc", "SENTENCIA DEFINITIVA"),
        ("[(A) -300 (C) -300 (U) -300 (E) -300 (R) -300 (D) -300 (O)] TJ", "ACUERDO"),
    ] {
        let read = page(&format!("BT /F1 12 Tf 72 700 Td {heading} {below}"));
        assert_eq!(read, format!("{word} El juzgado dicta lo siguiente."), "{heading}");
    }
    let line = "PRUEBA DE SALTO 123/2000 DEL PRIMER EJEMPLO";
    for (letters, words) in [(67, 67), (125, 125), (125, 163), (125, 369), (300, 300)] {
        let moved = line.chars().map(|c| match c {
            ' ' => format!("( ) -{words} "),
            c => format!("({c}) -{letters} "),
        });
        let moved: String = moved.collect();
        assert_eq!(page(&format!("BT /F1 12 Tf 72 700 Td [{moved}] TJ ET")), line, "{letters}");
    }
}

#[test]
fn initials_and_options_stay_apart() {
    for kept in [
        "J A R",
        "A B C D E",
        "a e i o u",
        "1 2 3 4 5",
        "1 2 / 3 4 5 6",
        "2 0 1 7",
        "1 / 2 0 1 7 8",
    ] {
        assert_eq!(page(&text(kept)), kept);
    }
}

/// The number of a note is smaller and raised, right after what it's about.
#[test]
fn the_number_of_a_note_is_a_word_of_its_own() {
    // By raising it, and by moving there. The widths are Helvetica's
    let read = |word: &str, width: f32, number: &str, size: f32| {
        [
            format!("/F1 {size} Tf 5 Ts ({number}) Tj 0 Ts"),
            format!("/F1 {size} Tf {width} 5 Td ({number}) Tj 20 -5 Td"),
        ]
        .map(|raised| {
            page(&format!("BT /F1 12 Tf 72 700 Td ({word}) Tj {raised} /F1 12 Tf ( fin) Tj ET"))
        })
    };
    for (word, width, number, both) in [
        ("45/2000", 43.4, "15", "45/2000 15"),
        ("45/2000", 43.4, "15, 16", "45/2000 15, 16"),
        ("amparo", 41.4, "3", "amparo 3"),
        ("amparo.", 44.7, "3", "amparo. 3"),
        ("20 m", 26.7, "2", "20 m2"),
        ("20 cm", 32.7, "2", "20 cm2"),
        ("1", 6.7, "\\272", "1º"),
        // A power looks the same, and would be `103` without the space
        ("10", 13.3, "3", "10 3"),
        ("1", 6.7, "er", "1er"),
    ] {
        for read in read(word, width, number, 7.0) {
            assert_eq!(read.split_once(" fin").map(|(read, _)| read), Some(both), "{word}");
        }
    }
    let sizes = "BT /F1 12 Tf 72 700 Td (45/) Tj /F1 9 Tf (2000) Tj /F1 12 Tf ( fin) Tj ET";
    assert_eq!(page(sizes), "45/2000 fin");
    let lowered = "BT /F1 12 Tf 72 700 Td (A1) Tj /F1 7 Tf -3 Ts (2) Tj ET";
    assert_eq!(page(lowered), "A12");
}

/// A document can have a mark up the page, over its text.
#[test]
fn what_crosses_a_table_sideways_is_read_apart() {
    let table = |sideways: &str| {
        let mut rules = String::new();
        let mut rows = String::from("BT /F1 10 Tf ");
        for (i, name) in ["enero", "febrero", "marzo", "abril", "mayo", "junio"]
            .iter()
            .enumerate()
        {
            let y = 700 - 20 * i;
            rules += &format!("72 {} 400 20 re S 272 {} 200 20 re S ", y - 6, y - 6);
            rows += &format!("1 0 0 1 80 {y} Tm ({name}) Tj 1 0 0 1 300 {y} Tm ({i}00.00) Tj ");
        }
        page(&format!("{rules} {rows} {sideways} ET"))
    };
    let alone = table("");
    let crossed =
        table("0 1 -1 0 285 600 Tm (XYZ - Edici\\363n) Tj 0 1 -1 0 285 668 Tm (P\\372rpura) Tj");
    assert_eq!(crossed, format!("{alone} XYZ - Edición Púrpura"));
    // It's a part of the table if it's beside no more than one of its rows
    assert_ne!(table("0 1 -1 0 285 696 Tm (mes) Tj"), format!("{alone} mes"));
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

/// A mark of UTF-8 is two letters in the encodings that aren't it.
#[test]
fn text_in_chinese_can_start_as_utf_8_does() {
    let encodings = [
        "/Subtype /TrueType /BaseFont /Song-GB2312",
        "/Subtype /Type0 /BaseFont /Song \
         /Encoding /GBK-EUC-H /DescendantFonts [<< /Type /Font /Subtype /CIDFontType0 /BaseFont \
         /Song /CIDSystemInfo << /Registry (Adobe) /Ordering (GB1) /Supplement 2 >> >>]",
    ];
    for encoding in encodings {
        let mut objects = objects(&["BT /F1 12 Tf 72 700 Td <EFBBBFE6> Tj ET"]);
        objects[2] = format!("<< /Type /Font {encoding} >>").into_bytes();
        assert_eq!(trimmed(pdf(&objects)), ["\u{9518}\u{630E}"], "{encoding}");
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
    for (widths, map) in [
        (format!("/W {}", widths("0 65535 500 ")), map("0000")),
        (format!("/W2 {}", widths("0 65535 500 1 1 ")), map("0000")),
        (String::new(), map(&"0061".repeat(20_000))),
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
        assert_eq!(read_here[0], "AB");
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

/// The text of a page that draws `content`, in a document with a layer `/L`
/// that's hidden and a form `/X` that draws `form`.
fn page_with_a_hidden_layer(content: &str, form: &str) -> String {
    let resources = "/Resources << /Font << /F1 3 0 R >> /Properties << /L 6 0 R >> \
                     /XObject << /X 7 0 R >> >>";
    let mut objects = objects(&[content]);
    objects[0] = b"<< /Type /Catalog /Pages 2 0 R \
        /OCProperties << /OCGs [6 0 R] /D << /OFF [6 0 R] >> >> >>"
        .to_vec();
    objects[3] =
        format!("<< /Type /Page /Parent 2 0 R /Contents 5 0 R {resources} >>").into_bytes();
    objects.push(b"<< /Type /OCG /Name (Capa) >>".to_vec());
    let form_entries = format!("/Subtype /Form /BBox [0 0 612 792] {resources}");
    objects.push(stream(&form_entries, form.as_bytes()));
    let pdf = pdf(&objects);
    let page = trimmed(pdf.clone()).remove(0);
    assert_eq!(trimmed(range(pdf, 1, 1).unwrap()), [page.as_str()]);
    page
}

/// A page can be made of forms, such as one for each word.
#[test]
fn a_page_with_many_forms_has_the_text_of_each() {
    let draw = |n: usize| format!("q 1 0 0 1 {} {} cm /X Do Q ", 50 * (n % 10), 700 - 8 * (n / 10));
    let content: String = (0..800).map(draw).collect();
    let form = "BT /F1 6 Tf 10 20 Td (uno) Tj ET";
    let read = page_with_a_hidden_layer(&content, form);
    assert_eq!(
        read.split_whitespace()
            .filter(|word| *word == "uno")
            .count(),
        800
    );
}

/// The first time that a form is drawn can be where nobody sees it.
#[test]
fn a_form_that_was_hidden_is_read_where_it_is_shown() {
    let form = text("uno dos");
    let in_a_layer = "/OC /L BDC /X Do EMC";
    let outside_a_clip = "q 0 0 1 1 re W n /X Do Q";
    let in_part = "q 0 0 90 792 re W n /X Do Q";
    let in_the_other_part = "q 90 0 522 792 re W n /X Do Q";
    for (content, seen) in [
        (format!("{in_a_layer} /X Do"), "uno dos"),
        (format!("{outside_a_clip} /X Do"), "uno dos"),
        (format!("{outside_a_clip} {in_a_layer} /X Do /X Do"), "uno dos"),
        (format!("/X Do {outside_a_clip} {in_a_layer} /X Do"), "uno dos"),
        (format!("{in_a_layer} {outside_a_clip}"), ""),
        (format!("{in_part} {in_the_other_part}"), "uno dos"),
        (format!("{in_the_other_part} {in_part} /X Do"), "uno dos"),
    ] {
        assert_eq!(page_with_a_hidden_layer(&content, &form), seen, "{content}");
    }
}

/// A part of the page that's in a layer ends where the form that starts it
/// does, and not where a form within it says so.
#[test]
fn a_form_ends_only_the_marks_that_it_starts() {
    let (uno, dos) = (text("uno"), text("dos"));
    let page = page_with_a_hidden_layer(&format!("/X Do {uno}"), &format!("/OC /L BDC {dos}"));
    assert_eq!(page, "uno");
    let hidden = format!("/OC /L BDC /X Do {uno} EMC");
    assert_eq!(page_with_a_hidden_layer(&hidden, &format!("EMC {dos}")), "");
    let after = format!("/OC /L BDC /X Do EMC {uno}");
    assert_eq!(page_with_a_hidden_layer(&after, &format!("EMC EMC {dos}")), "uno");
}

/// Content has no streams in it, so nothing after the word is one's data.
#[test]
fn a_stray_stream_in_a_page_takes_nothing() {
    for stray in [
        "<< >> stream",
        "<< /Length 9 >>\nstream\n",
        "[<< >>] stream",
        "/A << >> stream",
    ] {
        let content = format!("{stray} {}", text("uno"));
        assert_eq!(page_with_a_hidden_layer(&content, ""), "uno", "{stray}");
        assert_eq!(page(&content), "uno", "{stray}");
    }
}

/// Pages that draw the same form, whose own resources are `own`, with one of
/// two fonts under the same name: `a` is as it is or an `x`.
fn pages_with_a_form(fonts: &str, own: &str, content: &str) -> Vec<String> {
    let mut objects = objects(&vec!["/X Do"; fonts.len()]);
    let first = objects.len() + 1;
    for (i, font) in fonts.chars().enumerate() {
        let font = if font == 'a' { 3 } else { first };
        objects[3 + 2 * i] = format!(
            "<< /Type /Page /Parent 2 0 R /Contents {} 0 R /Resources << /Font << /F1 {font} 0 R \
             >> /XObject << /X {} 0 R /Y {} 0 R >> /Properties << /P {} 0 R >> >> >>",
            5 + 2 * i,
            first + 1,
            first + 2,
            first + 3,
        )
        .into_bytes();
    }
    let form = "/Type /XObject /Subtype /Form /BBox [0 0 612 792]";
    objects[0] = format!(
        "<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [{0} 0 R] /D << /OFF [{0} 0 R] >> \
         >> >>",
        first + 3
    )
    .into_bytes();
    objects.push(
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding << /Differences [97 /x] >> \
          >>"
        .to_vec(),
    );
    let own = own.replace("OTHER", &format!("{first} 0 R"));
    objects.push(stream(&format!("{form} {own}"), content.as_bytes()));
    objects.push(stream(form, text("a").as_bytes()));
    objects.push(b"<< /Type /OCG /Name (oculta) >>".to_vec());
    let read = pages(pdf(&objects)).unwrap();
    read.iter().map(|page| page.trim().to_string()).collect()
}

/// A form can use what its page names, though it has resources of its own, and
/// another page that draws it can name something else.
#[test]
fn a_form_uses_the_fonts_of_the_page_that_draws_it() {
    let owns = [
        "",
        "/Resources << >>",
        "/Resources << /ProcSet [/PDF] >>",
        "/Resources << /Font << >> >>",
        "/Resources << /Font << /F9 OTHER >> >>",
    ];
    for own in owns {
        for fonts in ["aabba", "bbaab", "ab", "ba", "aaaa"] {
            let wanted: Vec<String> = fonts
                .chars()
                .map(|f| f.to_string().replace('b', "x"))
                .collect();
            for content in [&*text("a"), "/Y Do"] {
                assert_eq!(pages_with_a_form(fonts, own, content), wanted, "{own} {content}");
            }
        }
        let hidden = format!("/OC /P BDC {} EMC", text("a"));
        assert_eq!(pages_with_a_form("aab", own, &hidden), ["", "", ""], "{own}");
    }
}

/// Other readers don't draw a form within itself, wherever it's found. Each of
/// these moves a little, so it would be another drawing each time.
#[test]
fn a_form_is_not_drawn_within_itself() {
    let form = |own: &str, word: &str, drawn: &str| {
        let content =
            format!("BT /F1 12 Tf 72 700 Td ({word}) Tj ET q 1 0 0 1 9 -30 cm {drawn} Do Q");
        stream(&format!("/Subtype /Form /BBox [0 0 612 792] {own}"), content.as_bytes())
    };
    let itself = "/Resources << /Font << /F1 3 0 R >> /XObject << /X 18 0 R /Y 19 0 R >> >>";
    for own in ["", "/Resources << >>", itself] {
        for (within_x, xs, ys) in [("/X", "uno", "dosuno"), ("/Y", "unodos", "dosuno")] {
            // Those that come first aren't kept for the others
            let drawn = [
                "/X Do", "/Y Do", "/X Do", "/Y Do", "/X Do", "/Y Do", "/X Do",
            ];
            let mut objects = objects(&drawn);
            objects[1] = format!(
                "<< /Type /Pages /Kids [{}] /Count 7 /MediaBox [0 0 612 792] {itself} >>",
                (0..7)
                    .map(|i| format!("{} 0 R ", 4 + 2 * i))
                    .collect::<String>()
            )
            .into_bytes();
            objects.push(form(own, "uno", within_x));
            objects.push(form(own, "dos", "/X"));
            let whole = pdf(&objects);
            for (page, drawn) in pages(whole).unwrap().iter().zip(drawn) {
                let page: String = page.split_whitespace().collect();
                assert_eq!(page, if drawn == "/X Do" { xs } else { ys }, "{own} {within_x}");
            }
        }
    }
}

/// A TrueType font with a glyph for each of `letters`, from glyph 1.
fn truetype(letters: &str) -> Vec<u8> {
    let numbers = |numbers: &[u16]| numbers.iter().flat_map(|n| n.to_be_bytes()).collect();
    let mut head = vec![0u16; 27];
    (head[0], head[6], head[7], head[9]) = (1, 0x5F0F, 0x3CF5, 1000);
    let mut hhea = vec![0; 18];
    (hhea[0], hhea[2], hhea[17]) = (1, 800, 1);
    let glyphs = letters.len() as u16 + 1;
    // One table of characters: from the first of them, the glyph of each
    let first = *letters.as_bytes().iter().min().unwrap();
    let last = *letters.as_bytes().iter().max().unwrap();
    let glyph_of = |c: u8| {
        letters
            .bytes()
            .position(|l| l == c)
            .map_or(0, |i| i as u16 + 1)
    };
    let count = u16::from(last - first) + 1;
    let mut cmap = vec![
        0,
        1,
        3,
        1,
        0,
        12,
        6,
        10 + 2 * count,
        0,
        u16::from(first),
        count,
    ];
    cmap.extend((first..=last).map(glyph_of));
    let tables: [(&[u8], Vec<u8>); 5] = [
        (b"cmap", numbers(&cmap)),
        (b"head", numbers(&head)),
        (b"hhea", numbers(&hhea)),
        (b"hmtx", numbers(&[500, 0].repeat(glyphs.into()))),
        (b"maxp", numbers(&[0, 0x5000, glyphs])),
    ];
    let mut font = numbers(&[1, 0, tables.len() as u16, 0, 0, 0]);
    let mut data: Vec<u8> = Vec::new();
    for (tag, table) in &tables {
        let start = 12 + 16 * tables.len() + data.len();
        font.extend([tag, &[0; 4][..]].concat());
        font.extend((start as u32).to_be_bytes());
        font.extend((table.len() as u32).to_be_bytes());
        data.extend(table);
        data.resize(data.len().next_multiple_of(4), 0);
    }
    font.extend(data);
    font
}

/// Without a map of its characters, a font is read with that of another of its
/// name, but only if they're named together: one page's isn't kept for the
/// next, and what a form has isn't read with what its page does.
#[test]
fn a_font_takes_the_characters_only_of_those_beside_it() {
    let program = |of: usize| {
        format!(
            "<< /Type /Font /Subtype /TrueType /BaseFont /Foo /FirstChar 97 /LastChar 97 \
             /Widths [500] /Encoding /WinAnsiEncoding /FontDescriptor << /Type /FontDescriptor \
             /FontName /Foo /Flags 32 /FontFile2 {of} 0 R >> >>"
        )
    };
    let without = "<< /Type /Font /Subtype /Type0 /BaseFont /Foo /Encoding /Identity-H \
                   /DescendantFonts [<< /Type /Font /Subtype /CIDFontType2 /BaseFont /Foo \
                   /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> \
                   >>] >>";
    let read = |pages_fonts: &str, beside: &str| -> Vec<String> {
        let contents: Vec<&str> = pages_fonts.chars().map(|_| "/X Do").collect();
        let mut objects = objects(&contents);
        let first = objects.len() + 1;
        for (i, font) in pages_fonts.chars().enumerate() {
            objects[3 + 2 * i] = format!(
                "<< /Type /Page /Parent 2 0 R /Contents {} 0 R /Resources << /Font << /F1 {} 0 R \
                 >> /XObject << /X {} 0 R >> >> >>",
                5 + 2 * i,
                first + usize::from(font == 'b'),
                first + 5
            )
            .into_bytes();
        }
        objects.push(program(first + 2).into_bytes());
        objects.push(program(first + 3).into_bytes());
        objects.push(stream("", &truetype("uno")));
        objects.push(stream("", &truetype("dos")));
        objects.push(without.as_bytes().to_vec());
        let beside = beside.replace("BESIDE", &format!("{first} 0 R"));
        let entries = format!(
            "/Subtype /Form /BBox [0 0 612 792] /Resources << /Font << /F9 {} 0 R {beside} >> >>",
            first + 4
        );
        objects.push(stream(&entries, b"BT /F9 12 Tf 72 700 Td <000100020003> Tj ET"));
        trimmed(pdf(&objects))
    };
    for of_pages in ["aaabb", "bbbaa", "a", "b"] {
        for page in read(of_pages, "/F2 BESIDE") {
            assert_eq!(page, "uno", "{of_pages}");
        }
        let alone = read(of_pages, "");
        assert!(alone.iter().all(|page| *page == alone[0]), "{alone:?}");
        assert!(!["uno", "dos"].contains(&&*alone[0]), "{alone:?}");
    }
}

/// Each name is only looked for once in what draws a form, however many times
/// it's used.
#[test]
fn a_name_that_a_deep_form_lacks_costs_little() {
    let depth = 98;
    let mut objects = objects(&["/X Do"]);
    objects[3] = b"<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Resources \
        << /Font << /F1 3 0 R >> /XObject << /X 6 0 R >> >> >>"
        .to_vec();
    // The resources of each are an object of their own, after it, and list
    // what they have in another
    let list = 6 + 2 * depth;
    for i in 1..=depth {
        let form = format!("/Subtype /Form /BBox [0 0 612 792] /Resources {} 0 R", 5 + 2 * i);
        let (content, name) = if i < depth {
            ("/X Do".to_string(), format!("/X {} 0 R", 6 + 2 * i))
        } else {
            let lacking = "/N 1 Tf /F1 1 Tf /M gs ".repeat(300_000);
            (format!("BT {lacking} ET {}", text("uno")), String::new())
        };
        objects.push(stream(&form, content.as_bytes()));
        let lists = format!("/Font {list} 0 R /ExtGState {list} 0 R /XObject << {name} >>");
        objects.push(format!("<< {lists} >>").into_bytes());
    }
    objects.push(b"<< /Q 3 0 R >>".to_vec());
    let whole = pdf(&objects);
    let start = std::time::Instant::now();
    // As much of a stack as the program has
    let reader = std::thread::Builder::new().stack_size(256 << 20);
    let read = reader.spawn(move || trimmed(whole)).unwrap();
    assert_eq!(read.join().unwrap(), ["uno"]);
    assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
}

/// Forms can share a long list, which isn't gone through for each of them.
#[test]
fn a_long_list_that_forms_share_costs_little() {
    let forms = 400;
    let drawn: String = (0..forms).map(|i| format!("/Y{i} Do ")).collect();
    let mut objects = objects(&[&(drawn + &text("uno"))]);
    let names: String = (0..forms)
        .map(|i| format!("/Y{i} {} 0 R ", 7 + i))
        .collect();
    objects[3] = format!(
        "<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Resources \
         << /Font << /F1 3 0 R >> /XObject << {names} >> >> >>"
    )
    .into_bytes();
    let shared: String = (0..50_000).map(|i| format!("/X{i} 3 0 R ")).collect();
    objects.push(format!("<< {shared} >>").into_bytes());
    for _ in 0..forms {
        let form = "/Subtype /Form /BBox [0 0 9 9] /Resources << /XObject 6 0 R >>";
        objects.push(stream(form, b"0 0 9 9 re f /X1 Do"));
    }
    let whole = pdf(&objects);
    let start = std::time::Instant::now();
    assert_eq!(trimmed(whole), ["uno"]);
    assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
}

/// A name that stands for nothing is the same as one that isn't there.
#[test]
fn a_form_uses_what_its_page_has_for_a_name_of_nothing() {
    for nothing in ["null", "99 0 R"] {
        let own = format!(
            "/Resources << /Font << /F1 {nothing} >> /XObject << /Y {nothing} >> \
             /Properties << /P {nothing} >> >>"
        );
        for content in [&*text("a"), "/Y Do"] {
            assert_eq!(pages_with_a_form("abba", &own, content), ["a", "x", "x", "a"], "{own}");
        }
        let hidden = format!("/OC /P BDC {} EMC", text("a"));
        assert_eq!(pages_with_a_form("ab", &own, &hidden), ["", ""], "{own}");
    }
}

/// A stamp is drawn on its page as a form is, whatever it has itself.
#[test]
fn a_stamp_uses_what_its_page_has() {
    let form = "/Subtype /Form /BBox [0 0 200 50]";
    let word = "BT /F1 12 Tf 5 5 Td (a) Tj ET";
    let within = format!("{word} q 1 0 0 1 9 9 cm /X Do Q");
    for own in [
        "",
        "/Resources << >>",
        "/Resources << /Font << /F9 3 0 R >> >>",
        "/Resources << /Font << /F1 null >> /XObject << /Y 99 0 R >> >>",
    ] {
        for (content, wanted) in [(word, "x"), ("/Y Do", "x"), (&within, "x")] {
            let mut objects = objects(&["", ""]);
            for (page, font) in [(3, 8), (5, 9)] {
                objects[page] = format!(
                    "<< /Type /Page /Parent 2 0 R /Resources << /Font << /F1 {font} 0 R >> \
                     /XObject << /X 10 0 R /Y 11 0 R >> >> /Annots [<< /Type /Annot /Subtype \
                     /Stamp /Rect [100 100 300 150] /AP << /N 10 0 R >> >>] >>"
                )
                .into_bytes();
            }
            for letter in ["x", "y"] {
                let font = format!(
                    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding \
                     << /Differences [97 /{letter}] >> >>"
                );
                objects.push(font.into_bytes());
            }
            objects.push(stream(&format!("{form} {own}"), content.as_bytes()));
            objects.push(stream(form, word.as_bytes()));
            assert_eq!(trimmed(pdf(&objects)), [wanted, "y"], "{own} {content}");
        }
    }
}
