//! PDFs of some of a PDF's pages.

mod made;

use made::{has, objects, pdf, stream, text, with_texts};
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
            let made = with(shown, look);
            assert!(has(&made, "/Square") && !has(&made, "/OC "), "{shown} {look}");
        }
        for hidden in ["/F 2", "/F 6", "/F 32", "/F 8 0 R"] {
            assert!(!has(&with(hidden, look), "/Square"), "{hidden} {look}");
        }
        let made = with("/OC 6 0 R", look);
        assert!(has(&made, "/Square") && has(&made, "/OC ") && has(&made, "/OFF"), "{look}");
    }
}

/// Readers don't use the drawing that some notes have, and make their own: a
/// highlight without its colour would be black, over the words.
#[test]
fn notes_keep_their_colours() {
    let entries = "/C [1 1 0] /IC [0 1 0] /CA 0.5 /BS << /W 3 >> /Border [0 0 7] /LE [/Diamond] \
        /QuadPoints [1 2 3 4 5 6 7 8] /Vertices [21 22] /InkList [[23 24]] /L [31 32 33 34]";
    for (look, has_drawing) in [
        ("", false),
        ("/AP << >>", false),
        ("/AP << /N 99 0 R >>", false),
        ("/AP << /N << /On 6 0 R >> /AS /Off >>", false),
        ("/AP << /N 6 0 R >>", true),
        ("/AP << /N << /On 6 0 R >> >> /AS /On", true),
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
        assert_eq!(has(&made, "a-comment"), !has_drawing, "{look}");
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
    ] {
        assert!(!has(&made, left_out), "{left_out}");
    }
    assert!(has(&made, "Capa") && has(&made, "/Type3"));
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
             /XObject << /Im1 6 0 R /Fx1 7 0 R /Gone 9 0 R /Fx2 8 0 R >> >> >>"
        )
        .into_bytes();
        objects.push(image);
        let form = "/Subtype /Form /BBox [0 0 9 9]";
        objects.push(stream(form, b"q /Im1 Do Q"));
        objects.push(stream(form, b"/Fx2 Do"));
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
/// 7 a form that draws it, 8 and 9 forms that draw each other, and 10 a stamp's
/// drawing.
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
            "",
            "/Pattern << /P 6 0 R >>",
            "",
            stream("/PatternType 1", b"/Im1 Do"),
            nothing(),
        ),
        ("", "/ExtGState << /G << /SMask << /G 6 0 R >> >> >>", "", draws(), nothing()),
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
