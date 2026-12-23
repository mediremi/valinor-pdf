//! The program: what goes in and out of it, and its limits.

mod made;

use made::{objects, pdf, stream, text, with_texts};
use std::io::Write;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

fn run(args: &[&str], pdf: &[u8]) -> Output {
    let mut program = Command::new(env!("CARGO_BIN_EXE_valinor-pdf"))
        .args(args)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // It may end without reading it all
    let _ = program.stdin.take().unwrap().write_all(pdf);
    program.wait_with_output().unwrap()
}

/// The next number in `rest`, which is left with what's after it.
fn number(rest: &mut &[u8]) -> usize {
    let (number, after) = rest.split_first_chunk::<4>().unwrap();
    *rest = after;
    u32::from_be_bytes(*number) as usize
}

#[test]
fn pages_are_told_apart_by_their_lengths() {
    let output = run(&["pages"], &with_texts(&["one", "", "three"]));
    assert_eq!(output.status.code(), Some(0));
    let rest = &mut &output.stdout[..];
    let mut pages = Vec::new();
    for _ in 0..number(rest) {
        let length = number(rest);
        let (page, after) = rest.split_at(length);
        pages.push(std::str::from_utf8(page).unwrap().trim());
        *rest = after;
    }
    assert_eq!(pages, ["one", "", "three"]);
    assert!(rest.is_empty());
}

#[test]
fn it_writes_the_pages_asked_for() {
    let output = run(&["range", "2", "3"], &with_texts(&["one", "two", "three"]));
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(valinor_pdf::pages(output.stdout).unwrap().len(), 2);
}

#[test]
fn it_only_says_why_not_by_its_status() {
    let protected = std::fs::read("tests/files/password-aes256.pdf").unwrap();
    let one = with_texts(&["one"]);
    for (args, pdf, status) in [
        (&["pages"][..], &protected[..], 3),
        (&["range", "1", "1"], &protected, 3),
        (&["pages"], b"%PDF-1.4 a secret", 4),
        (&["range", "1", "2"], &one, 4),
        (&["range", "1"], &one, 2),
        (&["range", "one", "1"], &one, 2),
        (&["pages", "file.pdf"], &one, 2),
        (&[], &one, 2),
    ] {
        let output = run(args, pdf);
        assert_eq!(output.status.code(), Some(status), "{args:?}");
        assert!(output.stdout.is_empty() && output.stderr.is_empty(), "{args:?}");
    }
}

#[test]
fn it_ends_when_it_takes_too_much_memory() {
    let output = run(&["pages"], &vec![b' '; 1100 * 1024 * 1024]);
    assert_eq!(output.status.code(), Some(5));
    assert!(output.stdout.is_empty() && output.stderr.is_empty());
}

/// Each font can ask for a long text for every character, and there can be many.
#[test]
fn greedy_fonts_cost_only_themselves() {
    let count = 200;
    let shown: String = (0..count)
        .map(|i| format!("/G{i} 9 Tf <0041> Tj "))
        .collect();
    let mut objects = objects(&[&format!("BT 72 700 Td {shown} ET"), &text("dos")]);
    let first = objects.len() + 1;
    let fonts: String = (0..count)
        .map(|i| format!("/G{i} {} 0 R ", first + 1 + 2 * i))
        .collect();
    objects[3] = format!(
        "<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Resources << /Font << {fonts} >> >> >>"
    )
    .into_bytes();
    objects.push(
        b"<< /Type /Font /Subtype /CIDFontType2 /BaseFont /A /CIDSystemInfo \
            << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> >>"
            .to_vec(),
    );
    for i in 0..count {
        let map = format!(
            "begincmap 1 begincodespacerange <0000> <FFFF> endcodespacerange \
             1 beginbfrange <0000> <FFFF> <{:04X}{}> endbfrange endcmap",
            0x4E00 + i,
            "0061".repeat(255)
        );
        objects.push(
            format!(
                "<< /Type /Font /Subtype /Type0 /BaseFont /A /Encoding /Identity-H \
                 /DescendantFonts [{first} 0 R] /ToUnicode {} 0 R >>",
                first + 2 + 2 * i
            )
            .into_bytes(),
        );
        objects.push(stream("", map.as_bytes()));
    }
    let output = run(&["pages"], &pdf(&objects));
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stdout.windows(3).any(|w| w == b"dos"));
}

/// Reads a small PDF that could take minutes, or never end. The time is generous,
/// as a computer can be slow or busy.
fn ends_soon(pdf: &[u8]) -> Vec<Option<i32>> {
    [&["pages"][..], &["range", "1", "1"]]
        .map(|args| {
            let start = Instant::now();
            let status = run(args, pdf).status.code();
            assert!(start.elapsed() < Duration::from_secs(20), "{args:?}: {:?}", start.elapsed());
            status
        })
        .to_vec()
}

#[test]
fn damage_that_goes_deep_is_read_once() {
    let twice = format!("/P {}<</K ) ", "<</K[<<]>>/K ".repeat(200));
    ends_soon(&pdf(&objects(&[&twice])));
    let mut resources = objects(&[&text("uno")]);
    let page = String::from_utf8(resources[3].clone()).unwrap();
    resources[3] = page
        .replace("/Contents", "/Resources 6 0 R /Contents")
        .into_bytes();
    resources.push(twice.into_bytes());
    ends_soon(&pdf(&resources));
    let deep = format!("/P {}", "<</A".repeat(3_000_000));
    ends_soon(&pdf(&objects(&[&deep])));
}

/// A list with one object `times` over.
fn listed(object: usize, times: usize) -> Vec<u8> {
    format!("[{}]", format!("{object} 0 R ").repeat(times)).into_bytes()
}

/// The PDF of a page of `objects` that has `annotations`, an object's number.
fn annotated(mut objects: Vec<Vec<u8>>, annotations: usize) -> Vec<u8> {
    let page = String::from_utf8(objects[3].clone()).unwrap();
    let annotations = format!("/Annots {annotations} 0 R /Contents");
    objects[3] = page.replace("/Contents", &annotations).into_bytes();
    pdf(&objects)
}

#[test]
fn what_is_listed_many_times_is_read_once() {
    let mut fields = objects(&[&text("uno")]);
    fields.extend([
        listed(7, 3_000),
        b"<< /Type /Annot /Subtype /Widget /Rect [10 10 90 30] /Parent 8 0 R >>".to_vec(),
        format!("<< /Parent 8 0 R /X [{}] >>", "0 ".repeat(100_000)).into_bytes(),
    ]);
    ends_soon(&annotated(fields, 6));

    let mut notes = objects(&[&text("uno")]);
    notes.extend([
        listed(7, 60_000),
        b"<< /Type /Annot /Subtype /FreeText /Rect [10 10 90 30] /Contents (dos) >>".to_vec(),
    ]);
    ends_soon(&annotated(notes, 6));

    let layered = format!("{} {}", "/OC /P BDC EMC ".repeat(3_000), text("uno"));
    let mut layers = objects(&[&layered]);
    let page = String::from_utf8(layers[3].clone()).unwrap();
    let resources = "/Resources << /Font << /F1 3 0 R >> /Properties << /P 6 0 R >> >> /Contents";
    layers[3] = page.replace("/Contents", resources).into_bytes();
    layers.extend([
        [&b"<< /Type /OCMD /OCGs "[..], &listed(7, 10_000), b" >>"].concat(),
        b"<< /Type /OCG /Name (a) >>".to_vec(),
    ]);
    ends_soon(&pdf(&layers));
}

#[test]
fn a_fonts_map_without_an_end_is_read_once() {
    let mut objects = objects(&["BT /F1 12 Tf 72 700 Td <0041> Tj ET"]);
    objects[2] = b"<< /Type /Font /Subtype /Type0 /BaseFont /A /Encoding /Identity-H \
        /DescendantFonts [6 0 R] /ToUnicode 7 0 R >>"
        .to_vec();
    objects.push(
        b"<< /Type /Font /Subtype /CIDFontType2 /BaseFont /A /CIDSystemInfo \
            << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> >>"
            .to_vec(),
    );
    objects.push(stream("", "beginbfchar <".repeat(400_000).as_bytes()));
    ends_soon(&pdf(&objects));
}
