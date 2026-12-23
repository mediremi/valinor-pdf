//! PDFs of some of a PDF's pages.

mod made;

use made::{has, objects, pdf, replaced, stream, text, with_texts};
use valinor_pdf::{pages, range, Refusal};

fn texts(pdf: Vec<u8>) -> Vec<String> {
    pages(pdf)
        .unwrap()
        .iter()
        .map(|page| page.trim().to_string())
        .collect()
}

#[test]
fn it_has_the_pages_asked_for_in_order() {
    let whole = with_texts(&["uno", "dos", "tres", "cuatro"]);
    for (first, last, expected) in [
        (1, 1, &["uno"][..]),
        (2, 3, &["dos", "tres"]),
        (4, 4, &["cuatro"]),
    ] {
        assert_eq!(texts(range(whole.clone(), first, last).unwrap()), expected);
    }
}

#[test]
fn pages_that_there_are_not_are_refused() {
    let whole = with_texts(&["uno", "dos"]);
    for (first, last) in [(0, 1), (2, 1), (2, 3), (3, 3), (1, usize::MAX)] {
        assert_eq!(range(whole.clone(), first, last), Err(Refusal::Unreadable));
    }
}

#[test]
fn an_encrypted_pdf_that_opens_is_written_without_encryption() {
    for name in [
        "empty-password-aes256",
        "empty-password-aes128",
        "empty-password-rc4",
        "empty-password-rc4-40",
        // Its streams' filters are in objects of their own
        "empty-password-filter-reference",
    ] {
        let pdf = std::fs::read(format!("tests/files/{name}.pdf")).unwrap();
        let made = range(pdf, 1, 1).unwrap();
        assert!(!has(&made, "/Encrypt"));
        assert_eq!(texts(made), ["uno"], "{name}");
    }
    let protected = std::fs::read("tests/files/password-aes256.pdf").unwrap();
    assert_eq!(range(protected, 1, 1), Err(Refusal::Protected));
}

/// Its page has a text and an image of 81 bytes, neither of them compressed.
#[test]
fn encrypted_drawings_are_kept_though_their_length_is_a_little_off() {
    for name in ["drawing-aes128", "drawing-aes256"] {
        let whole = std::fs::read(format!("tests/files/{name}.pdf")).unwrap();
        let end_of = |start: &str| {
            let starts = |part: &[u8]| part.starts_with(start.as_bytes());
            let at = whole.windows(start.len()).position(starts).unwrap() + start.len();
            at + whole[at..]
                .windows(10)
                .position(|part| part == b"\nendstream")
                .unwrap()
        };
        // A line end that's counted, for the page's content and for the image
        let longer =
            |length: &str, longer: &str| replaced(&whole, length.as_bytes(), longer.as_bytes());
        let mut padding = whole.clone();
        padding[end_of("/Width 9") - 1] ^= 1;
        for (pdf, image) in [
            (whole.clone(), 81),
            (longer("/Length 80 ", "/Length 81 "), 81),
            (longer("/Length 112 ", "/Length 113 "), 81),
            // What isn't padding is taken as data
            (padding, 96),
        ] {
            assert_eq!(texts(pdf.clone()), ["uno"], "{name}");
            let made = range(pdf, 1, 1).unwrap();
            assert!(has(&made, &format!("/Length {image}/")), "{name} {image}");
            assert_eq!(texts(made), ["uno"], "{name}");
        }
        // In a way that the document doesn't have
        let unknown = b"/Filter /Crypt /DecodeParms << /Name /Other >>       ";
        let pdf =
            replaced(&whole, b"/BitsPerComponent 8 /ColorSpace /DeviceGray /Height 9", unknown);
        assert_eq!(range(pdf, 1, 1), Err(Refusal::Unreadable), "{name}");
    }
}

/// A PDF of two pages with everything that a range leaves out.
fn with_everything() -> Vec<u8> {
    let mut objects = objects(&[
        &format!("q /Im1 Do Q {}", text("uno")),
        &format!("q /Im2 Do Q {}", text("dos")),
    ]);
    objects[0] = b"<< /Type /Catalog /Pages 2 0 R /Outlines 8 0 R /OpenAction 9 0 R \
        /Metadata 12 0 R /Names << /EmbeddedFiles << /Names [(a) 10 0 R] >> \
        /JavaScript << /Names [(a) 9 0 R] >> >> >>"
        .to_vec();
    // Both pages share a list of what either draws
    objects[1] = b"<< /Type /Pages /Kids [4 0 R 6 0 R] /Count 2 /MediaBox [0 0 612 792] \
        /Resources << /Font << /F1 3 0 R >> /XObject << /Im1 13 0 R /Im2 14 0 R >> >> >>"
        .to_vec();
    objects[3] = b"<< /Type /Page /Parent 2 0 R /Contents 5 0 R /AA << /O 9 0 R >> /Annots [ \
        << /Type /Annot /Subtype /Link /Rect [0 0 9 9] /A 9 0 R >> \
        << /Type /Annot /Subtype /FileAttachment /Rect [0 0 9 9] /FS 10 0 R >> \
        << /Type /Annot /Subtype /Stamp /Rect [0 0 9 9] /AP << /N 15 0 R >> /A 9 0 R >> ] >>"
        .to_vec();
    let image = "/Type /XObject /Subtype /Image /Width 1 /Height 5 /BitsPerComponent 8 \
        /ColorSpace /DeviceGray";
    objects.extend([
        b"<< /Type /Outlines /First 8 0 R /Title (an-outline) >>".to_vec(),
        b"<< /Type /Action /S /JavaScript /JS (a-script) >>".to_vec(),
        b"<< /Type /Filespec /F (a) /EF << /F 11 0 R >> >>".to_vec(),
        stream("/Type /EmbeddedFile", b"an-attached-file"),
        stream("/Type /Metadata /Subtype /XML", b"a-description"),
        stream(image, b"first"),
        stream(image, b"other"),
        stream(
            "/Type /XObject /Subtype /Form /BBox [0 0 9 9] /Metadata 12 0 R",
            b"0 0 9 9 re f",
        ),
    ]);
    pdf(&objects)
}

#[test]
fn it_has_what_draws_the_pages_and_nothing_else() {
    let made = range(with_everything(), 1, 1).unwrap();
    for kept in ["first", "/Stamp", "0 0 9 9 re f", "/Helvetica"] {
        assert!(has(&made, kept), "{kept}");
    }
    for left_out in [
        "other",
        "an-outline",
        "a-script",
        "an-attached-file",
        "a-description",
        "/JavaScript",
        "/Filespec",
        "/FileAttachment",
        "/OpenAction",
        "/AA",
        "/Names",
        "/Metadata",
        "/Action",
    ] {
        assert!(!has(&made, left_out), "{left_out}");
    }
    assert_eq!(texts(made), ["uno"]);
}

/// The document chose the names of its fonts and images, so none says what
/// they are.
#[test]
fn any_name_can_be_a_font_or_an_image() {
    let image = "/Subtype /Image /Width 1 /Height 7 /BitsPerComponent 8 /ColorSpace /DeviceGray";
    for name in [
        "EF", "JS", "AA", "S", "A", "F", "Type", "Metadata", "Length", "Filter", "Next",
    ] {
        let content = format!("/{name} Do BT /{name} 12 Tf 72 700 Td (a) Tj ET");
        let mut objects = objects(&[&content]);
        let by_name = "/Font << /X 3 0 R >> /XObject << /X 6 0 R >> \
            /ColorSpace << /X [/ICCBased 6 0 R] >> /ExtGState << /X << /CA 0.25 >> >>";
        objects[3] = format!(
            "<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Resources << {} >> >>",
            by_name.replace("/X ", &format!("/{name} "))
        )
        .into_bytes();
        objects[2] = format!(
            "<< /Type /Font /Subtype /Type3 /FontMatrix [1 0 0 1 0 0] /FontBBox [0 0 1 1] \
             /FirstChar 97 /LastChar 97 /Widths [1] /CharProcs << /{name} 7 0 R >> \
             /Encoding << /Differences [97 /{name}] >> >>"
        )
        .into_bytes();
        objects.push(stream(image, b"a-photo"));
        objects.push(stream("", b"1 0 d0 0 0 9 8 re f"));
        let made = range(pdf(&objects), 1, 1).unwrap();
        for kept in ["a-photo", "0 0 9 8 re f", "/Type3", "/ICCBased", "0.25"] {
            assert!(has(&made, kept), "{name}: {kept}");
        }
        assert!(!has(&made, "null"), "{name}");
    }
}

/// What says that something isn't for drawing can be an object of its own.
#[test]
fn what_is_left_out_is_known_by_reference_too() {
    let mut objects = objects(&[&text("uno")]);
    objects[3] = b"<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Group << /S /Transparency \
        /A << /S 6 0 R /JS (a-script) >> /B << /Type 7 0 R /Desc (a-file) >> \
        /C << /EF 8 0 R /Desc (another) >> >> >>"
        .to_vec();
    objects.push(b"/JavaScript".to_vec());
    objects.push(b"/Filespec".to_vec());
    objects.push(b"<< /UF 9 0 R >>".to_vec());
    objects.push(stream("", b"attached"));
    let made = range(pdf(&objects), 1, 1).unwrap();
    assert!(has(&made, "/Transparency"));
    for left_out in ["a-script", "a-file", "another", "attached"] {
        assert!(!has(&made, left_out), "{left_out}");
    }
}

#[test]
fn hidden_layers_stay_hidden() {
    let content = format!("/OC /L1 BDC {} EMC {}", text("oculto"), text("visible"));
    let mut objects = objects(&[&content]);
    objects[0] = b"<< /Type /Catalog /Pages 2 0 R \
        /OCProperties << /OCGs [6 0 R] /D << /OFF [6 0 R] >> >> >>"
        .to_vec();
    objects[3] = b"<< /Type /Page /Parent 2 0 R /Contents 5 0 R \
        /Resources << /Font << /F1 3 0 R >> \
        /Properties << /L1 6 0 R /Other << /Private 6 0 R >> >> >> >>"
        .to_vec();
    objects.push(b"<< /Type /OCG /Name (Capa) >>".to_vec());
    let made = range(pdf(&objects), 1, 1).unwrap();
    assert!(has(&made, "/OFF") && !has(&made, "/Private"));
    assert_eq!(texts(made), ["visible"]);
}

/// An annotation can be in a layer that's hidden, or say so itself.
#[test]
fn hidden_notes_stay_hidden() {
    let with = |entries: &str, look: &str| {
        let mut objects = objects(&[&text("uno")]);
        objects[0] = b"<< /Type /Catalog /Pages 2 0 R \
            /OCProperties << /OCGs [6 0 R] /D << /OFF [6 0 R] >> >> >>"
            .to_vec();
        objects[3] = format!(
            "<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Annots [ \
             << /Type /Annot /Subtype /Square /Rect [0 0 9 9] /Contents (a-note) {entries} {look} \
             >> ] >>"
        )
        .into_bytes();
        objects.push(b"<< /Type /OCG /Name (Capa) >>".to_vec());
        objects.push(stream("/Subtype /Form /BBox [0 0 9 9]", b"0 0 9 9 re f"));
        objects.push(b"34".to_vec());
        range(pdf(&objects), 1, 1).unwrap()
    };
    for look in ["", "/AP << /N 7 0 R >>"] {
        for shown in ["", "/F 0", "/F 4", "/F 28"] {
            assert!(has(&with(shown, look), "/Square"), "{shown} {look}");
        }
        for hidden in ["/F 2", "/F 6", "/F 32", "/F 8 0 R", "/OC 6 0 R"] {
            assert!(!has(&with(hidden, look), "/Square"), "{hidden} {look}");
        }
    }
}

/// Readers don't use the drawing that some notes have, and make their own: a
/// highlight without its colour would be black, over the words.
#[test]
fn notes_keep_their_colours() {
    let entries = "/C [1 1 0] /IC [0 1 0] /CA 0.5 /BS << /W 3 >> /Border [0 0 7] /LE [/Diamond] \
        /QuadPoints [1 2 3 4 5 6 7 8] /Vertices [21 22] /InkList [[23 24]] /L [31 32 33 34]";
    for look in [
        "",
        "/AP << >>",
        "/AP << /N 99 0 R >>",
        "/AP << /N << /On 6 0 R >> /AS /Off >>",
        "/AP << /N 6 0 R >>",
        "/AP << /N << /On 6 0 R >> >> /AS /On",
    ] {
        let mut objects = objects(&[&text("uno")]);
        objects[3] = format!(
            "<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Annots [ \
             << /Type /Annot /Subtype /Highlight /Rect [0 0 9 9] {entries} {look} \
             /Contents (a-comment) /T (an-author) >> ] >>"
        )
        .into_bytes();
        objects.push(stream("/Subtype /Form /BBox [0 0 9 9]", b"0 0 9 9 re f"));
        let made = range(pdf(&objects), 1, 1).unwrap();
        for kept in [
            "/C [1 1 0]",
            "/IC [0 1 0]",
            "/CA 0.5",
            "/W 3",
            "/Border [0 0 7]",
            "/Diamond",
            "[1 2 3 4 5 6 7 8]",
            "[21 22]",
            "[[23 24]]",
            "[31 32 33 34]",
        ] {
            assert!(has(&made, kept), "{kept} {look}");
        }
        // It opens apart from the page
        assert!(!has(&made, "a-comment"), "{look}");
        assert!(!has(&made, "an-author"));
    }
}

/// A layer that the document lists is one, whatever it says it is.
#[test]
fn a_layer_without_a_type_stays_hidden() {
    let content = format!("/OC /L1 BDC {} EMC {}", text("oculto"), text("visible"));
    let mut objects = objects(&[&content]);
    objects[0] = b"<< /Type /Catalog /Pages 2 0 R \
        /OCProperties << /OCGs [6 0 R] /D << /OFF [6 0 R] >> >> >>"
        .to_vec();
    objects[3] = b"<< /Type /Page /Parent 2 0 R /Contents 5 0 R \
        /Resources << /Font << /F1 3 0 R >> /Properties << /L1 6 0 R >> >> >>"
        .to_vec();
    objects.push(b"<< /Name (Capa) /Usage (who-made) >>".to_vec());
    let made = range(pdf(&objects), 1, 1).unwrap();
    assert!(has(&made, "/L1") && has(&made, "/OCG") && !has(&made, "who-made"));
    assert_eq!(texts(made), ["visible"]);
}

/// Who made a layer, what describes a font and who signed.
#[test]
fn what_describes_is_left_out() {
    let mut objects = objects(&["/OC /L BDC 0 0 9 9 re f EMC BT /F2 9 Tf (a) Tj ET"]);
    objects[0] = b"<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [6 0 R] /D << >> >> \
        /AcroForm << /Fields [9 0 R 10 0 R] >> >>"
        .to_vec();
    objects[3] = b"<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Annots [9 0 R 10 0 R] \
        /Resources << /Properties << /L 6 0 R >> /Font << /F2 7 0 R >> >> >>"
        .to_vec();
    objects.extend([
        b"<< /Type /OCG /Name (Capa) /Usage << /CreatorInfo << /Creator (who-made) >> >> >>"
            .to_vec(),
        b"<< /Type /Font /Subtype /Type3 /FontMatrix [1 0 0 1 0 0] /FontBBox [0 0 9 9] \
            /FirstChar 97 /LastChar 97 /Widths [9] /Encoding << /Differences [97 /a] >> \
            /CharProcs << /a 5 0 R >> /Metadata 8 0 R /PieceInfo << /A (by-an-app) >> >>"
            .to_vec(),
        stream("", b"a-description"),
        b"<< /Type /Annot /Subtype /Widget /FT /Sig /Rect [0 0 9 9] /V (who-signed) >>".to_vec(),
        b"<< /Type /Annot /Subtype /Widget /FT /Ch /Rect [0 0 9 9] \
            /V [<< /Type /Sig /Name (who-else) >>] >>"
            .to_vec(),
    ]);
    let made = range(pdf(&objects), 1, 1).unwrap();
    for left_out in [
        "who-made",
        "a-description",
        "by-an-app",
        "who-signed",
        "who-else",
        "Capa",
    ] {
        assert!(!has(&made, left_out), "{left_out}");
    }
    assert!(has(&made, "/OCG") && has(&made, "/Type3"));
}

/// A form that draws itself, and an array that's in itself.
#[test]
fn loops_end() {
    let mut objects = objects(&[&format!("/X1 Do {}", text("uno"))]);
    objects[3] = b"<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Group 7 0 R \
        /Resources << /Font << /F1 3 0 R >> /XObject << /X1 6 0 R >> >> >>"
        .to_vec();
    let form = "/Type /XObject /Subtype /Form /BBox [0 0 9 9] \
        /Resources << /XObject << /X1 6 0 R >> >>";
    objects.push(stream(form, b"/X1 Do"));
    objects.push(b"[7 0 R [7 0 R]]".to_vec());
    assert_eq!(texts(range(pdf(&objects), 1, 1).unwrap()), ["uno"]);
}

#[test]
fn the_same_pages_always_give_the_same_file() {
    assert_eq!(range(with_everything(), 1, 2), range(with_everything(), 1, 2));
}

#[test]
fn a_form_keeps_what_was_filled_in() {
    let mut objects = objects(&[&text("Nombre:")]);
    objects[0] = b"<< /Type /Catalog /Pages 2 0 R /AcroForm << /NeedAppearances true \
        /Fields [6 0 R 8 0 R] /DR << /Font << /Helv 3 0 R >> >> /DA (/Helv 10 Tf 0 g) \
        /XFA (a-form) >> >>"
        .to_vec();
    objects[3] =
        b"<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Annots [7 0 R 8 0 R 10 0 R] >>".to_vec();
    objects.extend([
        b"<< /FT /Tx /T (name) /V (uno-dos) /Kids [7 0 R] /AA << /K 9 0 R >> >>".to_vec(),
        b"<< /Type /Annot /Subtype /Widget /Parent 6 0 R /Rect [72 600 300 620] >>".to_vec(),
        b"<< /Type /Annot /Subtype /Widget /FT /Sig /T (s) /Rect [0 0 9 9] \
            /V << /Type /Sig /Name (who-signed) >> >>"
            .to_vec(),
        b"<< /S /JavaScript /JS (a-script) >>".to_vec(),
        // Of a list whose options are the same, which are chosen
        b"<< /Type /Annot /Subtype /Widget /FT /Ch /Rect [0 0 9 9] /Opt [(a) (a)] /I [41] >>"
            .to_vec(),
    ]);
    let made = range(pdf(&objects), 1, 1).unwrap();
    for left_out in ["a-form", "a-script", "(name)", "who-signed"] {
        assert!(!has(&made, left_out), "{left_out}");
    }
    assert!(has(&made, "/I [41]"));
    assert!(texts(made)[0].contains("uno-dos"));
}

/// They'd pass for blank ones among the others.
#[test]
fn pages_that_have_lost_what_draws_them_are_refused() {
    let mut objects = objects(&[&text("uno"), &text("dos"), ""]);
    let blank = objects.split_off(7);
    objects.truncate(6);
    objects.push(b"null".to_vec());
    objects.extend(blank);
    for (first, last) in [(2, 2), (1, 2), (2, 3), (1, 3)] {
        assert_eq!(range(pdf(&objects), first, last), Err(Refusal::Unreadable));
    }
    assert_eq!(texts(range(pdf(&objects), 1, 1).unwrap()), ["uno"]);
    assert_eq!(texts(range(pdf(&objects), 3, 3).unwrap()), [""]);
}

fn deflated(data: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    std::io::Write::write_all(&mut encoder, data).unwrap();
    encoder.finish().unwrap()
}

/// A page is lost with its content, but a part of it is enough.
#[test]
fn a_page_with_a_part_of_its_content_is_not_lost() {
    let noise: Vec<u8> = (100..200).collect();
    let whole = deflated(text(&"palabra ".repeat(500)).as_bytes());
    let mut damaged = whole.clone();
    let half = damaged.len() / 2;
    damaged[half..].fill(0xFF);
    for (content, is_left) in [
        (&noise[..], false),
        (&whole, true),
        (&whole[..half], true),
        (&damaged, true),
        (&deflated(b""), true),
        (b"", true),
        // More than is read of any page
        (&deflated(&[b' '; 65 << 20]), true),
    ] {
        for contents in ["5 0 R", "[5 0 R]"] {
            let mut objects = objects(&[""]);
            objects[3] =
                format!("<< /Type /Page /Parent 2 0 R /Contents {contents} >>").into_bytes();
            objects[4] = stream("/Filter /FlateDecode", content);
            assert_eq!(
                range(pdf(&objects), 1, 1).is_ok(),
                is_left,
                "{:?}",
                content.first_chunk::<9>()
            );
            assert_eq!(pages(pdf(&objects)).is_ok(), is_left, "{:?}", content.first_chunk::<9>());
        }
    }
}

/// A scanned page without its image is blank, but a letter without its logo
/// or its font can be read. Object 6 is an image, 7 a form that draws it, and
/// there's no object 9.
#[test]
fn a_page_that_only_draws_what_is_lost_is_refused() {
    let page = |content: &str, image: Vec<u8>, font: &str| {
        let mut objects = objects(&[content]);
        objects[3] = format!(
            "<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Resources << \
             /Font << /F1 {font} >> \
             /XObject << /Im1 6 0 R /Fx1 7 0 R /Gone 9 0 R /Fx2 8 0 R /Box 10 0 R >> >> >>"
        )
        .into_bytes();
        objects.push(image);
        let form = "/Subtype /Form /BBox [0 0 9 9]";
        objects.push(stream(form, b"q /Im1 Do Q"));
        objects.push(stream(form, b"/Fx2 Do"));
        objects.push(b"null".to_vec());
        objects.push(stream(form, b"0 0 9 9 re f"));
        range(pdf(&objects), 1, 1).is_ok()
    };
    let entries = "/Subtype /Image /Width 9 /Height 9 /BitsPerComponent 8 /ColorSpace /DeviceGray";
    let image = || stream(entries, &[0; 81]);
    let noise = || stream(&format!("{entries} /Filter /FlateDecode"), &[0xAA; 81]);
    let words = text("uno");
    for (content, is_left) in [
        ("/Im1 Do", false),
        ("1 g 0 0 612 792 re f q 612 0 0 792 0 0 cm /Im1 Do Q", false),
        ("/Fx1 Do", false),
        ("/Fx1 Do /Im1 Do /Gone Do", false),
        ("/Im1 Do 0 0 m 9 9 l S", true),
        ("/Fx2 Do", true),
        ("/Unknown Do", true),
        // The same form in white and in black
        ("1 g /Box Do /Im1 Do", false),
        ("1 g /Box Do 0 g /Box Do /Im1 Do", true),
        ("0 g /Box Do 1 g /Box Do /Im1 Do", true),
        ("0 0 9 9 re f", true),
    ] {
        assert!(page(content, image(), "3 0 R"), "{content}");
        assert_eq!(page(content, b"null".to_vec(), "3 0 R"), is_left, "{content}");
        assert_eq!(page(content, noise(), "3 0 R"), is_left, "{content}");
        assert!(page(&format!("{content} 0 g {words}"), noise(), "9 0 R"), "{content}");
    }
    assert!(!page("/Gone Do", image(), "3 0 R"));
}

/// What someone would miss is what they could see: not the words behind a
/// scanned page, nor what's drawn in white. Object 6 is an image that's lost,
/// 7 a form that draws it, 8 and 9 forms that draw each other, 10 a stamp's
/// drawing, and 11 one that can't be read.
#[test]
fn a_page_is_lost_with_all_that_can_be_seen_on_it() {
    let with = |content: &str, page: &str| {
        let mut objects = objects(&[content]);
        objects[3] = format!("<< /Type /Page /Parent 2 0 R /Contents 5 0 R {page} >>").into_bytes();
        let form = "/Subtype /Form /BBox [0 0 9 9]";
        objects.extend([
            b"null".to_vec(),
            stream(&format!("{form} /Resources << >>"), b"q /Im1 Do Q"),
            stream(form, b"/Im1 Do /Fx3 Do"),
            stream(form, b"/Fx2 Do"),
            stream(form, b"0 0 9 9 re f"),
            stream(&format!("{form} /Filter /FlateDecode"), &[0xFF; 90]),
        ]);
        objects
    };
    let page = |content: &str, page: &str| {
        let own = "/Resources << /Font << /F1 3 0 R >> /Pattern << /P 10 0 R >> \
            /ColorSpace << /Ink [/Separation /Red /DeviceRGB 10 0 R] /Light [/ICCBased 10 0 R] >> \
            /XObject << /Im1 6 0 R /Fx1 7 0 R /Fx2 8 0 R /Fx3 9 0 R >> >>";
        range(pdf(&with(content, &format!("{own} {page}"))), 1, 1).is_ok()
    };
    for lost in [
        "BT 3 Tr /F1 9 Tf (uno) Tj [(dos)] TJ ET",
        "BT 7 Tr /F1 9 Tf (uno) ' ET",
        "BT /F1 9 Tf () Tj [() 5 ( )] TJ ET",
        "1 g BT /F1 9 Tf (uno) Tj ET",
        "0 0 m 9 9 l 9 0 l h W n",
        "0 0 m 9 9 l n",
        "1 1 1 rg 0 0 m 9 9 l 9 0 l f",
        "0 0 0 0 k 0 0 9 9 re f*",
        "/Light cs 1 sc 0 0 9 9 re f",
        "/Ink cs 0 scn 0 0 9 9 re f",
        "1 G 0 0 9 9 re S",
        "/Fx1 Do",
        "/Fx2 Do",
        "/Fx3 Do",
    ] {
        assert!(!page(&format!("q {lost} Q /Im1 Do"), ""), "{lost}");
        assert!(!page(&format!("/Im1 Do q {lost} Q"), ""), "{lost}");
    }
    for seen in [
        "BT 3 Tr /F1 9 Tf (uno) Tj 0 Tr (dos) Tj ET",
        "q 3 Tr Q BT /F1 9 Tf (uno) Tj ET",
        "q 1 g Q 0 0 9 9 re f",
        "0.5 g 0 0 9 9 re f",
        "0 0 m 9 9 l 9 0 l f",
        "1 g 0 0 9 9 re B",
        "0 0 9 9 re S",
        "0 0 0 1 k 0 0 9 9 re f",
        "1 g /Pattern cs /P scn 0 0 9 9 re f",
        "/Ink cs 1 scn 0 0 9 9 re f",
        "BI /W 1 /H 1 /BPC 8 /CS /G ID a EI",
    ] {
        assert!(page(&format!("{seen} /Im1 Do"), ""), "{seen}");
        assert!(page(&format!("/Im1 Do {seen}"), ""), "{seen}");
    }

    let note = |entries: &str| {
        format!("/Annots [<< /Type /Annot /Subtype /Stamp /Rect [0 0 9 9] {entries} >>]")
    };
    assert!(page("/Im1 Do", &note("/AP << /N 10 0 R >>")));
    assert!(!page("/Im1 Do", &note("/AP << /N 10 0 R >> /F 2")));
    assert!(!page("/Im1 Do", &note("/AP << /N 11 0 R >>")));
    assert!(!page("/Im1 Do", &note("")));

    // A page's own resources, which it can't draw images without
    for (content, resources, is_left) in [
        ("/Im1 Do", "", false),
        ("/Im1 Do", "/Resources 99 0 R", false),
        ("/Im1 Do", "/Resources << >>", true),
        ("", "", true),
    ] {
        let mut objects = with(content, resources);
        objects[1] = b"<< /Type /Pages /Kids [4 0 R] /Count 1 >>".to_vec();
        assert_eq!(range(pdf(&objects), 1, 1).is_ok(), is_left, "{content} {resources}");
    }
}

/// An image is lost if nothing of it can be drawn.
#[test]
fn an_image_that_is_damaged_from_its_start_is_lost() {
    let shape = "/Subtype /Image /Width 9 /Height 9 /BitsPerComponent 8 /ColorSpace /DeviceGray";
    let photo = [&b"\xFF\xD8\xFF\xE0"[..], &[0; 40], b"\xFF\xDA", &[9; 40]].concat();
    let zlib = deflated(&(0..200).collect::<Vec<u8>>().repeat(20));
    // Its header is wrong, but it isn't needed
    let headless = [b"\0\0", &zlib[2..]].concat();
    for (filter, data, is_left) in [
        ("", &[0; 81][..], true),
        ("", b"", false),
        ("/Filter 7 0 R", &zlib, true),
        ("/Filter 7 0 R", &[0xAA; 81], false),
        ("/Filter [7 0 R]", &[0xAA; 81], false),
        ("/Filter /FlateDecode", &headless, true),
        ("/Filter /FlateDecode", &zlib[2..], true),
        ("/Filter /DCTDecode", &photo, true),
        ("/Filter /DCTDecode", &photo[..60], true),
        ("/Filter /DCTDecode", &photo[..40], false),
        ("/Filter /DCTDecode", &photo[2..], false),
        ("/Filter /DCTDecode", b"1234", false),
        ("/Filter /JPXDecode", b"1234", true),
        ("/Filter /JPXDecode", b"", false),
    ] {
        let mut objects = objects(&["/Im1 Do"]);
        objects[3] = b"<< /Type /Page /Parent 2 0 R /Contents 5 0 R \
            /Resources << /XObject << /Im1 6 0 R >> >> >>"
            .to_vec();
        objects.push(stream(&format!("{shape} {filter}"), data));
        objects.push(b"/FlateDecode".to_vec());
        let made = range(pdf(&objects), 1, 1);
        assert_eq!(made.is_ok(), is_left, "{filter} {}", data.len());
    }
}

/// A form should have all that it draws with, but readers look in the page's
/// resources for what it doesn't.
#[test]
fn a_form_has_what_it_draws_with_wherever_that_is() {
    let mut objects = objects(&["/Fx1 Do"]);
    let resources = "/Font << /F1 3 0 R >> /XObject << /Fx1 6 0 R /Im1 7 0 R /Im2 8 0 R >>";
    objects[3] =
        format!("<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Resources << {resources} >> >>")
            .into_bytes();
    let form =
        "/Type /XObject /Subtype /Form /BBox [0 0 9 9] /Resources << /XObject << /Im1 7 0 R >> >>";
    let image = |data| {
        let image =
            "/Subtype /Image /Width 1 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceGray";
        stream(image, data)
    };
    objects.push(stream(form, b"/Im1 Do"));
    objects.push(image(b"1"));
    objects.push(image(b"2"));
    let one = range(pdf(&objects), 1, 1).unwrap();
    assert!(has(&one, "/Im1") && !has(&one, "/Im2"));

    objects[5] = stream(form, b"/Im1 Do /Im2 Do");
    assert!(has(&range(pdf(&objects), 1, 1).unwrap(), "/Im2"));

    // Its font has the name of an image that it takes from the page
    let form = "/Subtype /Form /BBox [0 0 9 9] /Resources << /Font << /Im2 3 0 R >> >>";
    objects[5] = stream(form, b"/Im2 Do BT /Im2 9 Tf (a) Tj ET");
    let made = range(pdf(&objects), 1, 1).unwrap();
    assert!(made.windows(10).any(|w| w == b"\nstream\n2\n"));
}

/// Every kind of drawing that a reader may look for a name in the page's
/// resources for: `/Im1` is used by each, and `/Im2` by nothing.
#[test]
fn a_page_keeps_only_what_is_drawn_from_its_resources() {
    let form = "/Subtype /Form /BBox [0 0 9 9]";
    let own = "/Resources << /XObject << /Fx2 7 0 R >> >>";
    let glyphs = "/Type /Font /Subtype /Type3 /FontMatrix [1 0 0 1 0 0] /FontBBox [0 0 9 9] \
        /FirstChar 97 /LastChar 97 /Widths [9] /Encoding << /Differences [97 /a] >> \
        /CharProcs << /a 7 0 R >>";
    let draws = || stream(form, b"/Im1 Do");
    let nothing = || b"null".to_vec();
    for (content, resources, annotations, sixth, seventh) in [
        ("/Fx1 Do", "", "", draws(), nothing()),
        ("/Fx1 Do", "", "", stream(&format!("{form} {own}"), b"/Fx2 Do"), draws()),
        (
            "/Pattern cs /P scn",
            "/Pattern << /P 6 0 R >>",
            "",
            stream("/PatternType 1", b"/Im1 Do"),
            nothing(),
        ),
        (
            "/G gs",
            "/ExtGState << /G << /SMask << /G 6 0 R >> >> >>",
            "",
            draws(),
            nothing(),
        ),
        (
            "BT /F2 9 Tf (a) Tj ET",
            "",
            "",
            format!("<< {glyphs} >>").into_bytes(),
            stream("", b"9 0 d0 /Im1 Do"),
        ),
        ("", "", "/AP << /N 6 0 R >>", draws(), nothing()),
        ("", "", "/AP << /N << /On 6 0 R /Off 7 0 R >> >> /AS /On", draws(), nothing()),
    ] {
        let mut objects = objects(&[content]);
        objects[3] = format!(
            "<< /Type /Page /Parent 2 0 R /Contents 5 0 R \
             /Annots [<< /Type /Annot /Subtype /Stamp /Rect [0 0 9 9] {annotations} >>] \
             /Resources << /Font << /F2 6 0 R >> \
             /XObject << /Fx1 6 0 R /Im1 8 0 R /Im2 9 0 R >> {resources} >> >>"
        )
        .into_bytes();
        let image = "/Subtype /Image /Width 1 /Height 6 /BitsPerComponent 8 \
            /ColorSpace /DeviceGray";
        objects.extend([
            sixth,
            seventh,
            stream(image, b"photo1"),
            stream(image, b"photo2"),
        ]);
        let made = range(pdf(&objects), 1, 1).unwrap();
        assert!(has(&made, "photo1"), "{content} {resources} {annotations}");
        assert!(!has(&made, "photo2"), "{content} {resources} {annotations}");
    }
}

/// Lists of resources that have each other, through what isn't an object of
/// its own.
#[test]
fn loops_of_resources_end() {
    let mut objects = objects(&[&text("uno")]);
    objects[3] = b"<< /Type /Page /Parent 2 0 R /Contents 5 0 R \
        /Resources << /Font << /F1 3 0 R >> /Pattern << /P 6 0 R >> >> >>"
        .to_vec();
    objects.push(stream("/PatternType 1 /Resources 7 0 R", b""));
    objects.push(b"<< /Font << /A << /Subtype /Type3 /Resources 7 0 R >> >> >>".to_vec());
    assert_eq!(texts(range(pdf(&objects), 1, 1).unwrap()), ["uno"]);
}

/// 300 pages that can each draw all of 300 forms, each of which is large.
#[test]
fn what_pages_share_is_read_once() {
    let count = 300;
    let names: String = (0..count).map(|i| format!("/X{i} Do ")).collect();
    let mut objects = objects(&vec![names.as_str(); count]);
    let first = objects.len() + 1;
    let forms: String = (0..count)
        .map(|i| format!("/X{i} {} 0 R ", first + i))
        .collect();
    let tree = String::from_utf8(objects[1].clone()).unwrap();
    let resources = format!("/Resources << /XObject << {forms} >> ");
    objects[1] = tree.replace("/Resources << ", &resources).into_bytes();
    let large = deflated(&b"0 0 1 1 re f ".repeat(20_000));
    for _ in 0..count {
        let form = "/Subtype /Form /BBox [0 0 9 9] /Resources << >> /Filter /FlateDecode";
        objects.push(stream(form, &large));
    }
    let start = std::time::Instant::now();
    range(pdf(&objects), 1, count).unwrap();
    assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
}

/// The objects of a page with its own `resources` and `annotations`, whose
/// content is object 5.
fn page_with(content: &str, resources: &str, annotations: &str) -> Vec<Vec<u8>> {
    let mut objects = objects(&[content]);
    objects[3] = format!(
        "<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Annots [{annotations}] \
         /Resources << /Font << /F1 3 0 R /F2 6 0 R >> {resources} >> >>"
    )
    .into_bytes();
    objects
}

/// Readers draw what's reached as an image, a font or a letter, whatever type
/// it says that it has.
#[test]
fn what_is_drawn_is_kept_whatever_it_says_it_is() {
    let resources = "/XObject << /X 6 0 R >>";
    let image = "/Subtype /Image /Width 1 /Height 6 /BitsPerComponent 8 /ColorSpace /DeviceGray";
    let font = "/FirstChar 97 /LastChar 97 /Widths [9] /Encoding << /Differences [97 /a] >>";
    let glyphs = format!(
        "/Subtype /Type3 /FontMatrix [1 0 0 1 0 0] /FontBBox [0 0 9 9] {font} \
         /CharProcs << /a 7 0 R >>"
    );
    for says in [
        "/Type /EmbeddedFile",
        "/Type /Annot",
        "/Type /Page",
        "/Type /Filespec",
        "/Type /Metadata",
        "/Type /F",
        "/Type /Sig",
        "/Type /XRef",
        "/Type /ObjStm",
        "/Type /Action",
        "/EF << /F 1 >>",
        "/S /JavaScript",
    ] {
        let mut objects = page_with("/X Do", resources, "");
        objects.push(stream(&format!("{image} {says}"), b"a-scan"));
        let made = range(pdf(&objects), 1, 1).unwrap();
        assert!(has(&made, "a-scan"), "{says}");
        assert!(range(made, 1, 1).is_ok(), "{says}");

        let mut objects = page_with("BT /F2 9 Tf (a) Tj ET", "", "");
        objects.push(format!("<< {glyphs} {says} >>").into_bytes());
        objects.push(stream(says, b"9 0 d0 0 0 9 9 re f"));
        let made = range(pdf(&objects), 1, 1).unwrap();
        assert!(has(&made, "/Type3") && has(&made, "0 0 9 9 re f"), "{says}");

        let mut objects = page_with("BT /F2 9 Tf 9 9 Td (bien) Tj ET", "", "");
        objects.push(format!("<< /Subtype /Type1 /BaseFont /Courier {says} >>").into_bytes());
        let made = range(pdf(&objects), 1, 1).unwrap();
        assert!(has(&made, "/Courier"), "{says}");
        assert_eq!(texts(made), ["bien"], "{says}");
    }
}

/// Readers don't agree on some of these, so a range has what `pages` reads.
#[test]
fn a_range_shows_the_layers_that_are_read() {
    let with = |layer: &str, default: &str, member: &str| {
        let content = format!(
            "/OC /L BDC {} EMC /X Do {}",
            text("oculto").replace("700", "500"),
            text("visible")
        );
        let resources = format!("/XObject << /X 7 0 R >> /Properties << /L {member} >>");
        let mut objects = page_with(&content, &resources, "");
        objects[0] = format!(
            "<< /Type /Catalog /Pages 2 0 R \
             /OCProperties << /OCGs [6 0 R] /D << {default} >> >> >>"
        )
        .into_bytes();
        objects.push(format!("<< /Name (Capa) {layer} >>").into_bytes());
        let form = format!(
            "/Subtype /Form /BBox [0 0 612 792] /OC {member} \
             /Resources << /Font << /F1 3 0 R >> >>"
        );
        objects.push(stream(&form, text("anexo").replace("700", "300").as_bytes()));
        pdf(&objects)
    };
    let applied = "/AS [<< /Event /View /Category [/View] /OCGs [6 0 R] >>]";
    let usage = |state| format!("/Type /OCG /Usage << /View << /ViewState /{state} >> >>");
    let (off, on) = (usage("OFF"), usage("ON"));
    let on_and_listed = format!("/OFF [6 0 R] {applied}");
    let group = "<< /OCGs [6 0 R] >>";
    let typed = "<< /Type /OCMD /OCGs 6 0 R /P /AllOff >>";
    for (layer, default, member, is_shown) in [
        ("", "/OFF [6 0 R]", "6 0 R", false),
        ("/Type /OCG", "/OFF [6 0 R]", "6 0 R", false),
        ("/Type /OCG", "/BaseState /OFF", "6 0 R", false),
        ("/Type /OCG", "/BaseState /OFF /ON [6 0 R]", "6 0 R", true),
        ("/Type /OCG /Intent /Design", "/Intent /Design /OFF [6 0 R]", "6 0 R", false),
        ("/Type /OCG /Intent /Design", "/OFF [6 0 R]", "6 0 R", true),
        (&off, applied, "6 0 R", false),
        (&on, &on_and_listed, "6 0 R", true),
        ("/Type /OCG", "/OFF [6 0 R]", group, false),
        ("/Type /OCG", "", group, true),
        ("/Type /OCG", "", typed, false),
        ("/Type /OCG", "/OFF [6 0 R]", typed, true),
    ] {
        let whole = with(layer, default, member);
        let made = range(whole.clone(), 1, 1).unwrap();
        let read = texts(whole);
        assert_eq!(read[0].contains("oculto"), is_shown, "{layer} {default} {member}");
        assert_eq!(read[0].contains("anexo"), is_shown, "{layer} {default} {member}");
        assert_eq!(texts(made.clone()), read, "{layer} {default} {member}");
        // What's a drawing of its own is left out, rather than hidden
        assert_eq!(has(&made, "/Form"), is_shown, "{layer} {default} {member}");
        assert!(!has(&made, "/OFF [] "));
    }
}

/// What a page shows of its notes is what's read of them, and all that a range
/// has.
#[test]
fn notes_say_what_they_show() {
    let look = "/AP << /N 7 0 R >>";
    let says = "/Contents (comentario)";
    let of = |kind: &str, entries: &str| {
        let rect = if entries.contains("/Rect") {
            ""
        } else {
            "/Rect [10 10 90 30]"
        };
        let note = format!("<< /Type /Annot /Subtype {kind} {rect} {entries} >>");
        let mut objects = page_with(&text("uno"), "", &note);
        objects[0] = b"<< /Type /Catalog /Pages 2 0 R \
            /OCProperties << /OCGs [10 0 R] /D << /OFF [10 0 R] >> >> >>"
            .to_vec();
        let form = "/Subtype /Form /BBox [0 0 80 20] /Resources << /Font << /F1 3 0 R >> >>";
        objects.extend([
            b"null".to_vec(),
            stream(form, b"BT /F1 9 Tf 5 5 Td (sello) Tj ET"),
            b"(comentario)".to_vec(),
            b"/FreeText".to_vec(),
            b"<< /Type /OCG /Name (Capa) >>".to_vec(),
        ]);
        pdf(&objects)
    };
    let drawn = format!("{says} {look}");
    for (kind, entries, shows) in [
        ("/Stamp", drawn.as_str(), "sello"),
        ("/FreeText", &drawn, "sello"),
        ("/Square", &drawn, "sello"),
        ("/Watermark", &drawn, "sello"),
        ("/Screen", &drawn, "sello"),
        ("/3D", &drawn, "sello"),
        ("/FileAttachment", &drawn, "sello"),
        ("/Unknown", &drawn, "sello"),
        ("/FreeText", says, "comentario"),
        ("/FreeText", "/Contents 8 0 R", "comentario"),
        ("9 0 R", says, "comentario"),
        ("/Line", &format!("{says} /Cap true"), "comentario"),
        ("/Line", says, ""),
        ("/Highlight", says, ""),
        ("/Square", says, ""),
        ("/Link", says, ""),
        ("/Text", says, ""),
        ("/Popup", &drawn, ""),
        ("/Stamp", &format!("{drawn} /OC 10 0 R"), ""),
        ("/FreeText", &format!("{says} /OC 10 0 R"), ""),
        ("/FreeText", &format!("{says} /Rect [900 900 990 930]"), ""),
        ("/Stamp", &format!("{drawn} /Rect [-90 10 -9 30]"), ""),
        ("/Widget", "/FT /Tx /V (comentario) /OC 10 0 R", ""),
        ("/Widget", "/FT /Tx /V (comentario) /Rect [900 900 990 930]", ""),
        ("/Widget", &format!("/FT /Tx /V (comentario) {look}"), "sello"),
        ("/Widget", "/FT /Tx /V (comentario)", "comentario"),
    ] {
        let whole = of(kind, entries);
        let made = range(whole.clone(), 1, 1).unwrap();
        for (pdf, which) in [(whole, "all"), (made.clone(), "a range")] {
            let read = &texts(pdf)[0];
            for word in ["sello", "comentario"] {
                assert_eq!(read.contains(word), word == shows, "{which}: {kind} {entries}: {read}");
            }
        }
        // A comment that isn't seen isn't there either
        assert_eq!(has(&made, "comentario"), shows == "comentario", "{kind} {entries}");
    }
}

/// What a field shows, without what it doesn't.
#[test]
fn fields_have_only_the_value_that_they_show() {
    let with = |form: &str, entries: &str| {
        let field = format!("<< /Type /Annot /Subtype /Widget /Rect [10 10 190 30] {entries} >>");
        let mut objects = page_with(&text("uno"), "", &field);
        objects[0] = format!("<< /Type /Catalog /Pages 2 0 R /AcroForm << {form} >> >>").into();
        let look = "/Subtype /Form /BBox [0 0 180 20] /Resources << /Font << /F1 3 0 R >> >>";
        objects.extend([
            b"null".to_vec(),
            stream(look, b"BT /F1 9 Tf 5 5 Td (visto) Tj ET"),
            stream(look, b"BT /F1 9 Tf 5 5 Td (apretado) Tj ET"),
        ]);
        range(pdf(&objects), 1, 1).unwrap()
    };
    let drawn = "/AP << /N 7 0 R /D 8 0 R /R 8 0 R >>";
    let options = "/Opt [[(clave1) (Primera)] [(clave2) (Segunda)] (Tercera)]";
    for (form, entries, kept, left_out) in [
        // A password shows as stars
        ("", "/FT /Tx /Ff 8192 /V (secreto)", &["********"][..], &["secreto"][..]),
        ("", &format!("/FT /Tx /Ff 8192 /V (secreto) {drawn}"), &["visto"], &["secreto"]),
        ("", &format!("/FT /Tx /V (otro) {drawn}"), &["visto"], &["otro", "apretado"]),
        (
            "/NeedAppearances true",
            &format!("/FT /Tx /V (otro) {drawn}"),
            &["otro"],
            &["apretado"],
        ),
        (
            "",
            &format!("/FT /Ch /Ff 131072 /V (clave2) {options}"),
            &["clave2", "Segunda"],
            &["Primera", "Tercera", "clave1"],
        ),
        (
            "",
            &format!("/FT /Ch /Ff 131072 /V (clave2) {options} {drawn}"),
            &["visto"],
            &["Segunda"],
        ),
        // A list that doesn't drop down shows them all
        (
            "",
            &format!("/FT /Ch /V (clave2) {options}"),
            &["Primera", "Segunda", "Tercera"],
            &[],
        ),
        (
            "",
            "/FT /Btn /AS /Si /AP << /N << /Si 7 0 R /No 8 0 R >> >>",
            &["/Si ", "visto"],
            &["/No ", "apretado"],
        ),
    ] {
        let made = with(form, entries);
        for text in kept {
            assert!(has(&made, text), "{text}: {entries}");
        }
        for text in left_out {
            assert!(!has(&made, text), "{text}: {entries}");
        }
    }
}

/// What nothing draws is left out under any name that isn't one of what draws.
#[test]
fn what_is_under_an_unknown_name_is_left_out() {
    let junk = "/X1 << /S /URI /URI (a-link) >> /X2 7 0 R /X3 5 0 R /X4 (a-text)";
    let mut objects = page_with(
        "/G gs BT /F2 9 Tf 9 9 Td (bien) Tj ET",
        &format!("/ExtGState << /G << /CA 0.5 {junk} >> >> /ProcSet [7 0 R] {junk}"),
        &format!("<< /Subtype /Square /Rect [0 0 9 9] /BS << /W 7 {junk} >> {junk} >>"),
    );
    objects
        .push(format!("<< /Type /Font /Subtype /Type1 /BaseFont /Courier {junk} >>").into_bytes());
    objects.push(stream("", b"attached"));
    let made = range(pdf(&objects), 1, 1).unwrap();
    for kept in ["/CA 0.5", "/W 7", "/Courier"] {
        assert!(has(&made, kept), "{kept}");
    }
    for left_out in [
        "a-link", "attached", "a-text", "/X1", "/X2", "/X3", "/ProcSet",
    ] {
        assert!(!has(&made, left_out), "{left_out}");
    }
    assert_eq!(texts(made), ["bien"]);
}

/// Forms that share a list of everything, as some programs make them.
#[test]
fn what_forms_share_is_not_written_for_each() {
    let count = 300;
    let list = |of: &dyn Fn(usize) -> String| (0..count).map(of).collect::<String>();
    let names = list(&|i| format!("/X{i} Do "));
    let mut objects = page_with(&names, "/XObject 6 0 R", "");
    objects.push(format!("<< {} >>", list(&|i| format!("/X{i} {} 0 R ", i + 8))).into_bytes());
    let states = list(&|i| format!("/G{i} << /CA 0.{i} >> "));
    let shared = format!("<< /Font << /F1 3 0 R >> /XObject 6 0 R /ExtGState << {states} >> >>");
    objects.push(shared.into_bytes());
    for i in 0..count {
        let form = "/Subtype /Form /BBox [0 0 9 9] /Resources 7 0 R";
        objects.push(stream(form, format!("/G{i} gs 0 0 9 9 re f").as_bytes()));
    }
    let whole = pdf(&objects);
    let made = range(whole.clone(), 1, 1).unwrap();
    assert!(made.len() < 2 * whole.len(), "{} from {}", made.len(), whole.len());
    assert!(has(&made, "/CA 0.299"));
}

/// What can't be read to see what it draws, as it's too long, may draw anything.
#[test]
fn what_something_too_long_draws_is_kept() {
    let content = [b"1 0 d0 /I Do".to_vec(), vec![b'\n'; 65 << 20]].concat();
    let long =
        |entries: &str| stream(&format!("{entries} /Filter /FlateDecode"), &deflated(&content));
    let form = "/Subtype /Form /BBox [0 0 9 9]";
    let own = "/Resources << /XObject << /I 7 0 R >> >>";
    let glyphs = "/Type /Font /Subtype /Type3 /FontMatrix [1 0 0 1 0 0] /CharProcs << /a 8 0 R >>";
    let stamp = "<< /Subtype /Stamp /Rect [0 0 9 9] /AP << /N 8 0 R >> >>";
    let word = text("uno");
    for (drawing, resources, note, object) in [
        (
            format!("{word} /X Do"),
            "/XObject << /X 8 0 R >>",
            "",
            long(&format!("{form} {own}")),
        ),
        (format!("{word} /X Do"), "/XObject << /X 8 0 R /I 7 0 R >>", "", long(form)),
        (word.clone(), "/XObject << /I 7 0 R >>", stamp, long(form)),
        (format!("{word} BT /F2 9 Tf (a) Tj ET"), "", "", long("")),
        // The second part of the page's content
        (word.clone(), "/XObject << /I 7 0 R >>", "", long("")),
    ] {
        let mut objects = page_with(&drawing, resources, note);
        if resources == "/XObject << /I 7 0 R >>" && note.is_empty() {
            let page = String::from_utf8(objects[3].clone()).unwrap();
            objects[3] = page.replace("5 0 R", "[5 0 R 8 0 R]").into_bytes();
        }
        objects.push(format!("<< {glyphs} {own} >>").into_bytes());
        objects.push(stream("/Subtype /Image /Width 7 /Height 1", b"image"));
        objects.push(object);
        let made = range(pdf(&objects), 1, 1).unwrap();
        assert!(has(&made, "/Width 7"), "{resources} {note}");
    }
}

/// As other readers show it.
#[test]
fn a_page_without_a_size_has_the_usual_one() {
    let mut objects = objects(&[&text("uno")]);
    let tree = String::from_utf8(objects[1].clone()).unwrap();
    objects[1] = tree.replace("[0 0 612 792]", "[0 0 0 0]").into_bytes();
    let whole = pdf(&objects);
    let made = range(whole.clone(), 1, 1).unwrap();
    assert!(has(&made, "[0 0 612 792]"));
    assert_eq!(texts(whole), ["uno"]);
    assert_eq!(texts(made), ["uno"]);
}

/// Forms and notes without fonts of their own have the page's, and forms can be
/// deep in each other.
#[test]
fn what_is_drawn_takes_the_fonts_of_its_page() {
    let word = "BT /F1 9 Tf 5 5 Td (sello) Tj ET";
    let form = "/Subtype /Form /BBox [0 0 80 20]";
    let note = "<< /Subtype /Stamp /Rect [10 10 90 30] /AP << /N 7 0 R >> >>";
    for own in ["", "/Resources << >>", "/Resources << /ProcSet [/PDF] >>"] {
        for (content, annotations) in [("/X Do", ""), (&*text("uno"), note)] {
            let mut objects = page_with(content, "/XObject << /X 7 0 R >>", annotations);
            objects.push(b"null".to_vec());
            objects.push(stream(&format!("{form} {own}"), word.as_bytes()));
            let whole = pdf(&objects);
            assert!(texts(whole.clone())[0].contains("sello"), "{own} {content}");
            assert!(texts(range(whole, 1, 1).unwrap())[0].contains("sello"), "{own} {content}");
        }
    }

    let depth = 90;
    let mut objects = page_with("/X Do", "/XObject << /X 7 0 R >>", "");
    objects.push(b"null".to_vec());
    for i in 1..depth {
        let resources = format!("{form} /Resources << /XObject << /X {} 0 R >> >>", 7 + i);
        objects.push(stream(&resources, b"/X Do"));
    }
    objects.push(stream(form, word.as_bytes()));
    let whole = pdf(&objects);
    let read = || {
        assert_eq!(texts(whole.clone()), ["sello"]);
        assert_eq!(texts(range(whole, 1, 1).unwrap()), ["sello"]);
    };
    // A test has less of a stack than the program
    let thread = std::thread::Builder::new().stack_size(256 << 20);
    thread.spawn(read).unwrap().join().unwrap();
}

/// Text that goes up, down or left in a note's drawing.
#[test]
fn notes_are_read_in_any_direction() {
    let look = "/Subtype /Form /BBox [0 0 60 60] /Resources << /Font << /F1 3 0 R >> >>";
    for turn in [
        "1 0 0 1 5 5",
        "0 1 -1 0 60 0",
        "-1 0 0 -1 60 60",
        "0 -1 1 0 0 60",
    ] {
        let note = "<< /Subtype /FreeText /Rect [10 10 70 70] /AP << /N 7 0 R >> >>";
        let mut objects = page_with(&text("uno"), "", note);
        objects.push(b"null".to_vec());
        objects.push(stream(look, format!("BT /F1 9 Tf {turn} Tm (sello) Tj ET").as_bytes()));
        assert!(texts(pdf(&objects))[0].contains("sello"), "{turn}");
    }
}

/// A note that has lost its drawing shows as much in a range as before, and
/// what's in its place isn't a drawing for being there.
#[test]
fn what_is_in_a_drawings_place_is_left_out() {
    for look in [
        "",
        "/N 99 0 R",
        "/N << /Title (fuera) >>",
        "/N << /On << /Title (fuera) >> >>",
        // Neither is chosen, so neither shows
        "/N << /On 5 0 R /Title (fuera) >>",
    ] {
        let note = format!("<< /Subtype /Stamp /Rect [10 10 90 30] /AP << {look} >> >>");
        let whole = pdf(&page_with(&text("uno"), "", &note));
        let made = range(whole.clone(), 1, 1).unwrap();
        assert!(!has(&made, "fuera"), "{look}");
        assert_eq!(texts(made), texts(whole), "{look}");
    }
}

/// `keys`, each with a number of its own, which goes in `wanted` with it.
fn numbered(keys: &str, wanted: &mut Vec<String>) -> String {
    let mut entries = String::new();
    for key in keys.split_whitespace() {
        let entry = format!("/{key} {}", 1001 + wanted.len());
        entries.push_str(&entry);
        entries.push(' ');
        wanted.push(entry);
    }
    entries
}

/// A page would look different without any of these, so it has something of
/// each kind, with all that it can have.
#[test]
fn all_that_draws_is_kept() {
    let mut wanted = Vec::new();
    let mut with = |keys: &str| numbered(keys, &mut wanted);
    let lab = format!("[/Lab << {} >>]", with("BlackPoint Gamma Matrix Range WhitePoint"));
    let information = format!("<< {} >>", with("Ordering Registry Supplement"));
    let caption = with("BC BG CA R");
    let style = with("D I S W");
    let state = format!(
        "{} /Font [40 0 R 1] /SMask << {} /G 25 0 R /TR 10 0 R >> /TR 11 0 R /TR2 41 0 R",
        with("AIS BM CA D LC LJ LW ML OP OPM RI SA TK ca op"),
        with("BC S"),
    );
    let annotations = format!(
        "<< /Subtype /Square /Rect [0 0 90 90] /BS << {style} >> /BE << {} >> {} >> \
         << /Subtype /Widget /Rect [0 0 90 90] /FT /Btn /MK << {caption} >> >>",
        with("I S"),
        with("Border C CA CL IC InkList L LE LL LLE LLO Q QuadPoints RD Rotate Vertices"),
    );
    let mut objects = page_with(
        "/I Do /G gs /P scn /S sh /ICC cs /Ink cs /Inks cs /Table cs /Lab cs /F2 9 Tf /F3 9 Tf (a) Tj",
        &format!(
            "/Font << /F2 6 0 R /F3 43 0 R >> /XObject << /I 7 0 R >> /ExtGState << /G << {state} >> >> /Pattern << /P 14 0 R >> \
             /Shading << /S 15 0 R >> /ColorSpace << /ICC [/ICCBased 16 0 R] \
             /Ink [/Separation /Uno 19 0 R 20 0 R] /Inks [/DeviceN [/Dos] 21 0 R 22 0 R] \
             /Table [/Indexed 23 0 R 9 24 0 R] /Lab {lab} \
             /DefaultGray [/CalGray << /Gamma 4001 >>] /DefaultRGB [/CalRGB << /Gamma 4002 >>] \
             /DefaultCMYK [/ICCBased 17 0 R] >>"
        ),
        &annotations,
    );
    // The page's own fonts are among the rest of what it draws with
    objects[3] = String::from_utf8(objects[3].clone())
        .unwrap()
        .replacen("/Font << /F1 3 0 R /F2 6 0 R >>", "", 1)
        .into_bytes();
    let object = |entries: String| format!("<< {entries} >>").into_bytes();
    // A stream whose data tells it from the others
    let data = |entries: &str, number: usize| stream(entries, format!("data {number}").as_bytes());
    let image = |number| data("/Subtype /Image /Width 1 /Height 1", number);
    let space = |number: usize| format!("[/CalGray << /Gamma {number} >>]").into_bytes();
    objects.extend([
        // 6, a font of many characters, and 7, an image
        object(format!(
            "/Type /Font {} /CIDSystemInfo {information} /CIDToGIDMap 26 0 R \
             /DescendantFonts [27 0 R] /Encoding 28 0 R /ToUnicode 29 0 R /FontDescriptor 30 0 R",
            with("BaseFont DW DW2 FirstChar FontBBox FontMatrix LastChar Name Subtype W W2 Widths")
        )),
        data(
            &format!(
                "/Subtype /Image {} /CS 12 0 R /ColorSpace 13 0 R /Mask 8 0 R /SMask 9 0 R \
                 /Group << {} /CS 18 0 R >> /Filter /JBIG2Decode \
                 /DecodeParms << {} /JBIG2Globals 31 0 R >>",
                with(
                    "BBox BPC BitsPerComponent D Decode FormType H Height I IM ImageMask Intent \
                     Interpolate Matrix Matte SMaskInData W Width"
                ),
                with("I K S"),
                with(
                    "BitsPerComponent BlackIs1 ColorTransform Colors Columns \
                     DamagedRowsBeforeError EarlyChange EncodedByteAlign EndOfBlock EndOfLine K \
                     Predictor Rows"
                ),
            ),
            5007,
        ),
        image(5008),
        image(5009),
        // 10 and 11, functions
        data(&with("BitsPerSample Decode Domain Encode FunctionType Order Range Size"), 5010),
        object(format!("{} /Functions [42 0 R]", with("Bounds C0 C1 N"))),
        space(5012),
        space(5013),
        // 14, a pattern, and 15, a shading
        stream(
            &format!(
                "{} /Shading 32 0 R /ExtGState << /CA 5014 >> \
                 /Resources << /ExtGState << /G << /CA 5045 >> >> >>",
                with("BBox Matrix PaintType PatternType TilingType XStep YStep")
            ),
            b"/G gs",
        ),
        data(
            &format!(
                "{} /ColorSpace 33 0 R /Function 34 0 R",
                with(
                    "AntiAlias BBox Background BitsPerComponent BitsPerCoordinate BitsPerFlag \
                     Coords Decode Domain Extend Matrix ShadingType VerticesPerRow"
                )
            ),
            5015,
        ),
        // 16 and 17, profiles
        data(&format!("{} /Alternate 35 0 R", with("N Range")), 5016),
        data("/N 4", 5017),
        space(5018),
        space(5019),
        data("/FunctionType 4", 5020),
        space(5021),
        data("/FunctionType 4", 5022),
        space(5023),
        data("", 5024),
        stream(
            "/Subtype /Form /BBox [0 0 9 9] /Resources << /ExtGState << /G << /CA 5046 >> >> >>",
            b"data 5025 /G gs",
        ),
        data("", 5026),
        object("/Type /Font /Subtype /CIDFontType2 /DW 5027".into()),
        // 28 and 29, a font's encoding and what its characters say
        data(
            &format!(
                "{} /CIDSystemInfo << /Supplement 5049 >> /UseCMap 36 0 R",
                with("BaseEncoding CMapName Differences WMode")
            ),
            5028,
        ),
        data(
            &format!(
                "{} /CIDSystemInfo << /Supplement 5047 >> /UseCMap 48 0 R",
                with("CMapName WMode")
            ),
            5029,
        ),
        object(format!(
            "/Type /FontDescriptor {} /FontFile 37 0 R /FontFile2 38 0 R /FontFile3 39 0 R",
            with(
                "Ascent AvgWidth CapHeight CharSet Descent Flags FontBBox FontFamily FontName \
                 FontStretch FontWeight ItalicAngle Leading MaxWidth MissingWidth StemH StemV \
                 XHeight"
            )
        )),
        data("", 5031),
        data("/ShadingType 2", 5032),
        space(5033),
        data("/FunctionType 4", 5034),
        space(5035),
        data("/CMapName /Otro", 5036),
        data(&with("Length1 Length2 Length3 Subtype"), 5037),
        data("", 5038),
        data("", 5039),
        // 40, a font, 41 and 42, functions, and 43, a font with drawn characters
        object("/Type /Font /Subtype /Type1 /DW 5040".into()),
        data("/FunctionType 4", 5041),
        data("/FunctionType 4", 5042),
        object(
            "/Type /Font /Subtype /Type3 /DW 5043 /FontBBox [0 0 9 9] /FontMatrix [1 0 0 1 0 0] \
             /FirstChar 97 /LastChar 97 /Widths [9] /Encoding << /Differences [97 /a] >> \
             /CharProcs << /a 44 0 R >> /Resources << /ExtGState << /G << /CA 5050 >> >> >>"
                .into(),
        ),
        stream("", b"data 5044 /G gs"),
        // 45 to 47 are only numbers above, and 48 is a map
        b"null".to_vec(),
        b"null".to_vec(),
        b"null".to_vec(),
        data("/CMapName /Mas", 5048),
    ]);
    let made = range(pdf(&objects), 1, 1).unwrap();
    for wanted in &wanted {
        assert!(has(&made, wanted), "{wanted}");
    }
    for own in 5007..=5050 {
        let has = ["data", "/Gamma", "/CA", "/DW", "/Supplement"]
            .iter()
            .any(|entry| has(&made, &format!("{entry} {own}")));
        // Two of them have only what's numbered above
        assert!(has || own == 5011 || own == 5030, "{own}");
    }
    assert!(has(&made, "/Gamma 4001") && has(&made, "/Gamma 4002"));
}

/// A form's font that can't be read isn't there, so the page's is used.
#[test]
fn a_form_has_the_font_of_its_page_when_its_own_is_damaged() {
    let font = |letter: &str| {
        let letter = format!("/Encoding << /Differences [97 /{letter}] >>");
        format!("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica {letter} >>").into_bytes()
    };
    let mut objects = objects(&[""]);
    objects[2] = font("x");
    objects[3] = b"<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Resources \
        << /Font << /F1 3 0 R >> /XObject << /X 6 0 R >> >> >>"
        .to_vec();
    objects[4] = stream("", b"/X Do");
    let own = "/Subtype /Form /BBox [0 0 612 792] /Resources << /Font << /F1 7 0 R >> >>";
    objects.push(stream(own, b"BT /F1 12 Tf 72 700 Td (a) Tj ET"));
    objects.push(font("y"));
    let mut whole = pdf(&objects);
    assert_eq!(texts(range(whole.clone(), 1, 1).unwrap()), ["y"]);

    let start = memchr::memmem::find(&whole, b"7 0 obj").unwrap();
    whole[start + 3] = b'$';
    assert_eq!(texts(whole.clone()), ["x"]);
    assert_eq!(texts(range(whole, 1, 1).unwrap()), ["x"]);
}

/// A form that a font's glyphs can draw is drawn by the page too, each with what
/// it finds there.
#[test]
fn a_form_that_a_font_has_too_has_what_its_page_does() {
    let mut objects = objects(&[""]);
    objects[2] = b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding \
        << /Differences [97 /x] >> >>"
        .to_vec();
    objects[3] = b"<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Resources \
        << /Font << /F1 3 0 R /F0 7 0 R >> /XObject << /X 6 0 R >> >> >>"
        .to_vec();
    objects[4] = stream("", b"/X Do BT /F0 12 Tf 72 600 Td (b) Tj ET");
    let form = "/Subtype /Form /BBox [0 0 612 792]";
    objects.push(stream(form, b"BT /F1 12 Tf 72 700 Td (a) Tj ET"));
    objects.push(
        b"<< /Type /Font /Subtype /Type3 /FontBBox [0 0 9 9] /FontMatrix [1 0 0 1 0 0] \
          /FirstChar 98 /LastChar 98 /Widths [1] /Encoding << /Differences [98 /b] >> \
          /CharProcs << /b 8 0 R >> /Resources << /XObject << /X 6 0 R >> >> >>"
            .to_vec(),
    );
    objects.push(stream("", b"1 0 d0 /X Do"));
    let whole = pdf(&objects);
    let read = texts(whole.clone());
    assert!(read[0].contains('x'), "{read:?}");
    assert_eq!(texts(range(whole, 1, 1).unwrap()), read);
}

/// A form without what it uses finds it in what draws it, from the nearest, so
/// the same one can say something else each time.
#[test]
fn a_form_has_what_it_finds_where_it_is_drawn() {
    let font = |letter: &str| {
        format!(
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding \
             << /Differences [97 /{letter}] >> >>"
        )
    };
    let word = "BT /F1 12 Tf 72 700 Td (a) Tj ET";
    let form = "/Subtype /Form /BBox [0 0 612 792]";
    let read = |content: &str, first: &str, second: &str, within: &str| {
        let resources =
            "/Resources << /Font << /F1 8 0 R >> /XObject << /A 10 0 R /B 11 0 R /W 12 \
                         0 R /V 13 0 R >> /Properties << /P 14 0 R >> >>";
        let mut objects = objects(&[content, content]);
        objects[0] = b"<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [14 0 R 15 0 R] \
            /D << /OFF [15 0 R] >> >> >>"
            .to_vec();
        for (page, content, f1) in [(3, 5, 8), (5, 7, 9)] {
            let resources = resources.replace("8 0 R", &format!("{f1} 0 R"));
            objects[page] =
                format!("<< /Type /Page /Parent 2 0 R /Contents {content} 0 R {resources} >>")
                    .into_bytes();
        }
        objects.push(font("x").into_bytes());
        objects.push(font("y").into_bytes());
        objects.push(stream(&format!("{form} {first}"), b"/W Do"));
        objects.push(stream(&format!("{form} {second}"), b"/W Do"));
        objects.push(stream(&format!("{form} {within}"), word.as_bytes()));
        objects.push(stream(form, word.replace('a', "aa").as_bytes()));
        objects.push(b"<< /Type /OCG /Name (Una) >>".to_vec());
        objects.push(b"<< /Type /OCG /Name (Otra) >>".to_vec());
        objects.push(stream(&format!("{form} /OC 15 0 R"), word.as_bytes()));
        let whole = pdf(&objects);
        let read = texts(whole.clone());
        assert_eq!(texts(range(whole.clone(), 1, 2).unwrap()), read, "{first} {within}");
        assert_eq!(texts(range(whole, 2, 2).unwrap()), read[1..], "{first} {within}");
        let letters = |text: &String| text.split_whitespace().collect::<String>();
        read.iter().map(letters).collect::<Vec<_>>()
    };
    let both = "/A Do 1 0 0 1 0 -50 cm /B Do 1 0 0 1 0 -50 cm /W Do";
    let has = |entries: &str| format!("/Resources << {entries} >>");
    let y = has("/Font << /F1 9 0 R >>");
    for within in [
        "",
        "/Resources << >>",
        "/Resources << /Font << /F1 99 0 R >> >>",
    ] {
        assert_eq!(read(both, "", &y, within), ["xyx", "yyy"]);
        assert_eq!(read(both, &y, "/Resources << >>", within), ["yxx", "yyy"]);
        let other = has("/XObject << /W 13 0 R >>");
        assert_eq!(read(both, &other, &y, within), ["xxyx", "yyyy"]);
        // Nothing is seen of the nearest, so it's not the page's that is
        let hidden = has("/XObject << /W 16 0 R >>");
        assert_eq!(read(both, &hidden, &y, within), ["yx", "yy"]);
        let not_one = has("/XObject << /W 8 0 R >>");
        assert_eq!(read(both, &not_one, &y, within), ["yx", "yy"]);
    }
    let itself = "/A Do /B Do";
    let again = has("/Font << /F1 9 0 R >> /XObject << /W 10 0 R >>");
    assert_eq!(read(itself, &again, "", ""), ["x", "y"]);
}

/// A PDF of two pages that draw the same forms, some of which have some of the
/// fonts, forms and layers that they use, or list nothing for them. Each piece
/// of text has a number of its own and an `a`, which each font reads as another
/// letter.
fn forms_within_forms(seed: u64) -> Vec<u8> {
    const LEVELS: u64 = 4;
    let mut state = seed;
    let mut below = |most: u64| {
        // SplitMix64
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut n = state;
        n = (n ^ (n >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        n = (n ^ (n >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (n ^ (n >> 31)) % most
    };
    let mut texts = 0;
    // The form /Xi is one of two of its level, and draws those of the next ones
    let mut content = |below: &mut dyn FnMut(u64) -> u64, level: u64| {
        let mut content = String::new();
        for _ in 0..=below(3) {
            texts += 1;
            let mut drawn = if level == LEVELS || below(2) == 0 {
                let x = 20 + 60 * below(9);
                format!("BT /F{} 9 Tf {x} 700 Td ({texts}a) Tj ET", below(3))
            } else {
                format!("/X{} Do", level + below(LEVELS - level))
            };
            if below(5) == 0 {
                drawn = format!("/OC /P{} BDC {drawn} EMC", below(2));
            }
            // Not where another way to draw the same form has it
            let (right, down) = (below(50), 12 * texts);
            content += &format!("q 1 0 0 1 {right} -{down} cm {drawn} Q ");
        }
        content
    };
    let resources = |below: &mut dyn FnMut(u64) -> u64, has_all: bool| {
        let mut lists = String::new();
        for (list, name, count, first, of_each) in [
            ("Font", "F", 3, 10, 3),
            ("XObject", "X", LEVELS, 20, 2),
            ("Properties", "P", 2, 13, 2),
        ] {
            if !has_all && below(4) == 0 {
                continue;
            }
            lists += &format!("/{list} << ");
            for i in 0..count {
                let of = match list {
                    "XObject" => first + 2 * i + below(of_each),
                    _ => first + below(of_each),
                };
                match below(10) {
                    _ if has_all => lists += &format!("/{name}{i} {of} 0 R "),
                    0 => lists += &format!("/{name}{i} 99 0 R "),
                    1..=4 => lists += &format!("/{name}{i} {of} 0 R "),
                    _ => {},
                }
            }
            lists += ">> ";
        }
        format!("/Resources << {lists} >>")
    };
    let mut objects = objects(&["", "", ""]);
    objects[0] = b"<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [13 0 R 14 0 R] \
        /D << /OFF [13 0 R] >> >> >>"
        .to_vec();
    objects[4] = stream("", content(&mut below, 0).as_bytes());
    for page in [3, 5, 7] {
        let resources = resources(&mut below, true);
        objects[page] =
            format!("<< /Type /Page /Parent 2 0 R /Contents 5 0 R {resources} >>").into_bytes();
    }
    for letter in ["x", "y", "z"] {
        let font = "/Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding";
        objects.push(format!("<< {font} << /Differences [97 /{letter}] >> >>").into_bytes());
    }
    objects.push(b"<< /Type /OCG /Name (Una) >>".to_vec());
    objects.push(b"<< /Type /OCG /Name (Otra) >>".to_vec());
    objects.resize(19, b"null".to_vec());
    for level in 0..LEVELS {
        for _ in 0..2 {
            let own = match below(3) {
                0 => String::new(),
                _ => resources(&mut below, false),
            };
            let form = format!("/Subtype /Form /BBox [0 0 612 792] {own}");
            objects.push(stream(&form, content(&mut below, level + 1).as_bytes()));
        }
    }
    pdf(&objects)
}

#[test]
fn a_range_says_what_its_pages_do_however_forms_are_nested() {
    let start = std::time::Instant::now();
    let mut said = 0;
    for seed in 0..1000 {
        if start.elapsed().as_secs() >= 3 {
            break;
        }
        let whole = forms_within_forms(seed);
        let read = texts(whole.clone());
        for (first, last) in [(1, 3), (2, 2)] {
            let made = range(whole.clone(), first, last).unwrap();
            assert_eq!(texts(made), read[first - 1..last], "seed {seed}, from {first} to {last}");
        }
        said += read.iter().filter(|page| !page.is_empty()).count();
    }
    assert!(said > 20, "{said}");
}
