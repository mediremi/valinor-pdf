//! Words that a page shows, but whose letters take some finding.

mod made;

use made::{objects, pdf, stream};
use valinor_pdf::pages;

fn words(pdf: Vec<u8>) -> String {
    let pages = pages(pdf).unwrap();
    let words: Vec<&str> = pages
        .iter()
        .flat_map(|page| page.split_whitespace())
        .collect();
    words.join(" ")
}

/// An index of a CFF program, whose offsets are of two bytes.
fn index(entries: &[&[u8]]) -> Vec<u8> {
    let mut index = (entries.len() as u16).to_be_bytes().to_vec();
    if entries.is_empty() {
        return index;
    }
    index.push(2);
    let mut offset = 1u16;
    index.extend(offset.to_be_bytes());
    for entry in entries {
        offset += entry.len() as u16;
        index.extend(offset.to_be_bytes());
    }
    index.extend(entries.concat());
    index
}

/// A CFF program with an encoding of its own. Its glyphs are named by
/// `names`, which are numbers of the names that every program shares.
fn program(names: &[u16], encoding: &[u8]) -> Vec<u8> {
    let mut charset = vec![0];
    charset.extend(names.iter().flat_map(|name| name.to_be_bytes()));
    let blank: &[u8] = &[14];
    let glyphs = index(&vec![blank; names.len() + 1]);
    // Numbers in the program's dictionary take three bytes, whatever they are
    let top = |offsets: [usize; 3]| {
        let mut top = Vec::new();
        for (offset, operator) in offsets.into_iter().zip([15, 16, 17]) {
            top.push(28);
            top.extend((offset as u16).to_be_bytes());
            top.push(operator);
        }
        index(&[&top])
    };
    let mut program = vec![1, 0, 4, 2];
    program.extend(index(&[b"Made"]));
    let start = program.len() + top([0; 3]).len() + 2 * index(&[]).len();
    let encoding_at = start + charset.len();
    program.extend(top([start, encoding_at, encoding_at + encoding.len()]));
    for part in [index(&[]), index(&[]), charset, encoding.to_vec(), glyphs] {
        program.extend(part);
    }
    program
}

/// A page that writes `codes` with a font that has `program` and `encoding`.
fn with_program(codes: &str, encoding: &str, program: &[u8]) -> Vec<u8> {
    let mut objects = objects(&[&made::text(codes)]);
    objects[2] = format!(
        "<< /Type /Font /Subtype /Type1 /BaseFont /Made /FirstChar 0 /LastChar 5 \
         /Widths [500 500 500 500 500 500] {encoding} /FontDescriptor 6 0 R >>"
    )
    .into_bytes();
    objects.push(b"<< /Type /FontDescriptor /FontName /Made /Flags 4 /FontFile3 7 0 R >>".to_vec());
    objects.push(stream("/Subtype /Type1C", program));
    pdf(&objects)
}

/// Names that every program shares: "a" is 66, and "z" is 91.
const LETTERS: [u16; 5] = [66 + 14, 66 + 18, 66, 66 + 11, 66 + 4];

/// The codes from 1 are the glyphs from 1.
const IN_ORDER: &[u8] = &[0, 5, 1, 2, 3, 4, 5];

/// An encoding gives most codes a glyph's number, but the extra ones that
/// it ends with a glyph's name.
#[test]
fn extra_codes_of_a_programs_encoding_name_their_glyphs() {
    let encoding = [0x80, 2, 1, 2, 3, 3, 0, 66, 4, 0, 66 + 11, 5, 0, 66 + 4];
    let program = program(&LETTERS, &encoding);
    assert_eq!(words(with_program(r"\001\002\003\004\005", "", &program)), "osale");
}

#[test]
fn a_programs_encoding_is_the_base_of_a_fonts_differences() {
    let program = program(&LETTERS, IN_ORDER);
    let codes = r"\001\002\003\004\005";
    assert_eq!(words(with_program(codes, "", &program)), "osale");
    let encoding = "/Encoding << /Type /Encoding /Differences [2 /p] >>";
    assert_eq!(words(with_program(codes, encoding, &program)), "opale");
}

/// Some programs clip each glyph to its own ink, which is a small part of
/// the box of a full stop.
#[test]
fn a_glyph_that_is_clipped_to_its_ink_is_read() {
    let glyph = |x: f32, clip: &str, text: &str| {
        format!("q {clip} re W n BT /F1 60 Tf 1 0 0 1 {x} 700 Tm ({text}) Tj ET Q ")
    };
    let page = |clip: &str| {
        let content = glyph(100.0, "100 700 33 33", "o") + &glyph(133.4, clip, ".");
        words(pdf(&objects(&[&content])))
    };
    assert_eq!(page("138 700 5 5"), "o.");
    // Outside its clip, or with nothing left of it
    assert_eq!(page("300 700 5 5"), "o");
    assert_eq!(page("138 700 0 0"), "o");
}

/// Programs that read a scan write its words behind it, each where it was
/// found, with no spaces. The gap before a word is part of the font's size.
#[test]
fn words_that_are_placed_one_by_one_are_told_apart() {
    // The widths of the letters in Helvetica
    let width = |letter: char| match letter {
        'c' | 's' | 'y' => 0.5,
        'l' | 'i' => 0.222,
        'r' => 0.333,
        't' => 0.278,
        'm' => 0.833,
        _ => 0.556,
    };
    let line = "solo dato cierto y era modelo ante todo son amor a cero";
    for gap in [0.14, 0.2, 0.25, 0.3] {
        for (between, narrow) in [("", 100.0), ("ET BT", 100.0), ("", 80.0), ("ET BT", 80.0)] {
            let mut x = 72.0;
            let mut content = format!("BT /F1 10 Tf 3 Tr {narrow} Tz ");
            for word in line.split(' ') {
                content += &format!("{between} 1 0 0 1 {x} 700 Tm ({word}) Tj ");
                x += (word.chars().map(width).sum::<f32>() + gap) * narrow / 10.0;
            }
            let read = words(pdf(&objects(&[&(content + "ET")])));
            assert_eq!(read, line, "{gap} {between} {narrow}");
        }
    }
}

/// So are what isn't a word, and a word of one letter.
#[test]
fn numbers_and_marks_that_are_placed_one_by_one_are_told_apart() {
    let width = |letter: char| match letter {
        'c' | 'y' | 'k' => 0.5,
        'i' | 'l' => 0.222,
        ',' | '.' | ':' | 't' | 'I' => 0.278,
        '(' | ')' | 'r' => 0.333,
        'm' => 0.833,
        _ => 0.556,
    };
    for line in [
        "art. 12, y a (dos) por $450 en 2024",
        "de 12 2024 a 5 7 mil",
        "uno: dos o a menos I. tres",
    ] {
        for gap in [0.15, 0.2, 0.24, 0.3] {
            let mut x = 72.0;
            let mut content = String::from("BT /F1 10 Tf 3 Tr ");
            for word in line.split(' ') {
                content += &format!("1 0 0 1 {x} 700 Tm ({word}) Tj ");
                x += (word.chars().map(width).sum::<f32>() + gap) * 10.0;
            }
            assert_eq!(words(pdf(&objects(&[&(content + "ET")]))), line, "{gap}");
        }
    }
}

/// The parts of a word are closer than that.
#[test]
fn parts_of_a_word_that_are_placed_apart_are_joined() {
    let content = "BT /F1 10 Tf 1 0 0 1 72 700 Tm (so) Tj 1 0 0 1 83.1 700 Tm (lo) Tj ET";
    assert_eq!(words(pdf(&objects(&[content]))), "solo");
}

/// As in the margin of a page that was signed, where each line is right next to
/// the one before.
#[test]
fn turned_lines_that_touch_are_told_apart() {
    let upright = "BT /F1 12 Tf 100 700 Td (una hoja con texto) Tj 0 -14 Td \
                   (que sigue en otro) Tj 0 -14 Td (y en uno que es largo) Tj ET ";
    for (turn, step) in [("0 1 -1 0", 5), ("0 -1 1 0", -5)] {
        for upright in ["", upright] {
            let line = |(at, text)| format!("BT {turn} {} 400 Tm ({text}) Tj ET ", 30 + step * at);
            let lines = [(0, "uno dos"), (1, "0123456789"), (2, "tres")];
            let lines: String = lines.map(line).concat();
            let page = pdf(&objects(&[&format!("{upright} /F1 5 Tf {lines}")]));
            let read = words(page);
            assert!(read.ends_with("uno dos 0123456789 tres"), "{turn}: {read}");
        }
    }
}

/// Some programs make text bold by drawing each letter twice or more, with a
/// step back in between.
#[test]
fn letters_drawn_over_themselves_are_read_once() {
    // Each of these letters is 0.556 wide in Helvetica
    for times in [1, 2, 3] {
        let letter = |letter| {
            let again = format!("({letter}) 536 ").repeat(times - 1);
            format!("{again}({letter}) {} ", 20 * (times - 1))
        };
        let line: String = "once dos uno pheon".chars().map(letter).collect();
        let line = line.replace("( ) 536", "( ) 258");
        let content = format!("BT /F1 16 Tf 50 700 Td [{line}] TJ ET");
        assert_eq!(words(pdf(&objects(&[&content]))), "once dos uno pheon", "{times}");
    }
    // Letters that are only close stay
    let content = "BT /F1 16 Tf 50 700 Td [(cal) 60 (le Anna)] TJ ET";
    assert_eq!(words(pdf(&objects(&[content]))), "calle Anna");
}

/// A font that says that its letters are far wider than they are, whose text
/// steps back after each one to put them right.
#[test]
fn double_letters_of_a_font_with_wrong_widths_are_kept() {
    // How wide each letter really is. Without `/W`, each is said to be 1000.
    let width = |letter| match letter {
        'l' | 'i' => 222,
        'I' => 278,
        'V' => 667,
        _ => 556,
    };
    for text in ["VIII", "calle", "XXIII", "llanas"] {
        let line: String = text
            .chars()
            .map(|letter| format!("<{:04x}> {} ", letter as u32, 1000 - width(letter)))
            .collect();
        for size in [
            "/F1 12 Tf 1 0 0 1 72 700 Tm",
            "/F1 1 Tf 12 0 0 12 72 700 Tm",
        ] {
            let content = format!("BT {size} [{line}] TJ ET");
            let mut objects = objects(&[&content]);
            objects[2] = b"<< /Type /Font /Subtype /Type0 /BaseFont /Made /Encoding /Identity-H \
                           /DescendantFonts [6 0 R] /ToUnicode 7 0 R >>"
                .to_vec();
            objects.push(
                b"<< /Type /Font /Subtype /CIDFontType2 /BaseFont /Made /CIDSystemInfo \
                  << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> >>"
                    .to_vec(),
            );
            objects.push(stream(
                "",
                b"1 begincodespacerange <0000> <ffff> endcodespacerange \
                  1 beginbfrange <0020> <007e> <0020> endbfrange",
            ));
            assert_eq!(words(pdf(&objects)), text, "{size}");
        }
    }
}

/// A line that's a letter or a digit, and one below it at the same margin.
#[test]
fn a_line_of_one_letter_is_a_word_of_its_own() {
    for (first, next) in [
        ("5", "de enero"),
        ("1", "Uno"),
        ("I", "Datos"),
        ("A", "quien"),
        ("$", "Pesos"),
    ] {
        for leading in [0.9, 1.0, 1.1, 1.15, 1.2, 1.5] {
            let content = format!(
                "BT /F1 12 Tf 72 700 Td ({first}) Tj 0 -{:.2} Td ({next}) Tj ET",
                12.0 * leading
            );
            assert_eq!(words(pdf(&objects(&[&content]))), format!("{first} {next}"), "{leading}");
        }
    }
}
