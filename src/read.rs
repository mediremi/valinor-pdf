//! What this crate is for: the text of a PDF's pages, and PDFs of some of its
//! pages. The PDF comes from someone else, and may be damaged or made to do
//! harm, so everything here ends in an answer that says nothing of what the
//! PDF has in it.

use crate::converters::ConversionOptions;
use crate::{budget, Error, PdfDocument};
use std::panic::{catch_unwind, AssertUnwindSafe};

/// What a page costs of a document's budget, whatever is on it: a kilobyte can
/// list a page half a million times.
const PAGE_BUDGET_UNITS: usize = 10_000;

/// Why a PDF isn't read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// It opens only with a password, or a certificate.
    Protected,
    /// It's damaged, isn't a PDF, or doesn't have all the pages asked for.
    Unreadable,
    /// It takes more work than any real document.
    TooMuch,
}

/// The text of each page, in order: `""` for one that has none, such as a
/// scanned one, or that is damaged when others aren't.
pub fn pages(pdf: Vec<u8>) -> Result<Vec<String>, Refusal> {
    budget::within(budget::MOST, || pages_within(pdf)).unwrap_or(Err(Refusal::TooMuch))
}

fn pages_within(pdf: Vec<u8>) -> Result<Vec<String>, Refusal> {
    let document = open(pdf)?;
    // Only its files, say, may need the password, so it's a page that tells
    // whether the text does
    match opens(&document) {
        Ok(()) | Err(Error::EncryptedPdf) => {},
        Err(error) => return Err(refusal(&error)),
    }
    let count = count(&document)?;
    let options = ConversionOptions {
        extract_tables: true,
        ..Default::default()
    };
    let mut pages = Vec::new();
    let mut lost = 0;
    for page in 0..count {
        budget::spend(PAGE_BUDGET_UNITS);
        let text = attempt(|| match document.extract_text_with_options(page, &options) {
            Err(Error::EncryptedPdf) => Ok(Err(Refusal::Protected)),
            text => text.map(Ok),
        });
        let text = text.unwrap_or(Ok(String::new()))?;
        if text.trim().is_empty() && is_lost(&document, page) {
            lost += 1;
        }
        pages.push(text);
    }
    // Pages without a text would pass for scanned ones
    if lost == pages.len() {
        return Err(Refusal::Unreadable);
    }
    Ok(pages.iter().map(|page| without_ligatures(page)).collect())
}

/// A PDF of the pages from `first` to `last`, counting from 1, with what
/// draws them and nothing else.
pub fn range(pdf: Vec<u8>, first: usize, last: usize) -> Result<Vec<u8>, Refusal> {
    budget::within(budget::MOST, || range_within(pdf, first, last)).unwrap_or(Err(Refusal::TooMuch))
}

fn range_within(pdf: Vec<u8>, first: usize, last: usize) -> Result<Vec<u8>, Refusal> {
    let document = open(pdf)?;
    opens(&document).map_err(|error| refusal(&error))?;
    let count = count(&document)?;
    if first < 1 || last < first || last > count {
        return Err(Refusal::Unreadable);
    }
    // The pages are looked at, which costs more than reading them, and one
    // that's lost would pass for a blank one
    if (first..=last).any(|page| is_lost(&document, page - 1)) {
        return Err(Refusal::Unreadable);
    }
    attempt(|| crate::range::write(&document, first - 1, last - 1)).ok_or(Refusal::Unreadable)
}

fn open(pdf: Vec<u8>) -> Result<PdfDocument, Refusal> {
    match catch_unwind(|| PdfDocument::from_bytes(pdf)) {
        Ok(Ok(document)) => Ok(document),
        Ok(Err(error)) => Err(refusal(&error)),
        Err(_) => Err(Refusal::Unreadable),
    }
}

/// Whether the document opens without a password.
fn opens(document: &PdfDocument) -> crate::Result<()> {
    catch_unwind(AssertUnwindSafe(|| document.require_authenticated()))
        .unwrap_or_else(|_| Err(Error::InvalidPdf("its encryption can't be read".into())))
}

/// What an error from opening a document says of it. It's protected if it's
/// encrypted for a certificate, or in a way that isn't known here.
fn refusal(error: &Error) -> Refusal {
    match error {
        Error::EncryptedPdf | Error::Unsupported(_) => Refusal::Protected,
        _ => Refusal::Unreadable,
    }
}

fn count(document: &PdfDocument) -> Result<usize, Refusal> {
    attempt(|| document.page_count()).ok_or_else(|| {
        // The list of pages can be encrypted with the rest
        match opens(document) {
            Ok(()) => Refusal::Unreadable,
            Err(error) => refusal(&error),
        }
    })
}

/// Whether a page has lost what draws it. One that brings out a bug is lost
/// too.
fn is_lost(document: &PdfDocument, page: usize) -> bool {
    attempt(|| crate::lost::is_lost(document, page)).unwrap_or(true)
}

/// What `read` gives, or `None` if it fails or has a bug that a strange PDF
/// brings out. A document's locks recover from a panic.
fn attempt<T>(read: impl FnOnce() -> crate::Result<T>) -> Option<T> {
    catch_unwind(AssertUnwindSafe(read)).ok()?.ok()
}

/// `text` with the letters of each ligature that a font has as one
/// character, so that "oﬁcio" is found by "oficio".
fn without_ligatures(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\u{FB00}' => plain.push_str("ff"),
            '\u{FB01}' => plain.push_str("fi"),
            '\u{FB02}' => plain.push_str("fl"),
            '\u{FB03}' => plain.push_str("ffi"),
            '\u{FB04}' => plain.push_str("ffl"),
            '\u{FB05}' | '\u{FB06}' => plain.push_str("st"),
            _ => plain.push(c),
        }
    }
    plain
}

#[cfg(test)]
#[path = "../tests/made/mod.rs"]
mod made;

#[cfg(test)]
mod tests {
    use super::made::{objects, pdf, stream, text};
    use super::*;
    use crate::work;

    /// A PDF whose pages draw one form, of a million spaces, `times` in all.
    fn drawing(times: usize) -> Vec<u8> {
        let compressed = {
            use std::io::Write;
            let mut form = flate2::write::ZlibEncoder::new(Vec::new(), Default::default());
            form.write_all(&vec![b' '; 1_000_000]).unwrap();
            form.finish().unwrap()
        };
        let list = |of: &dyn Fn(usize) -> String| (0..times).map(of).collect::<String>();
        let mut pdf = format!(
            "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
             2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
             3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 9 9] /Contents 4 0 R \
             /Resources << /Font << >> /XObject << {} >> >> >>\nendobj\n\
             4 0 obj\n<< >>\nstream\n{}\nendstream\nendobj\n",
            list(&|i| format!("/X{i} {} 0 R ", i + 5)),
            list(&|i| format!("/X{i} Do ")),
        )
        .into_bytes();
        for i in 0..times {
            pdf.extend(format!(
                "{} 0 obj\n<< /Subtype /Form /BBox [0 0 9 9] /Filter /FlateDecode /Length {} >>\nstream\n",
                i + 5,
                compressed.len()
            ).bytes());
            pdf.extend(&compressed);
            pdf.extend(b"\nendstream\nendobj\n");
        }
        pdf
    }

    #[test]
    fn a_page_that_is_listed_often_costs_each_time() {
        let pdf = |times: usize| {
            format!(
                "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
                 2 0 obj\n<< /Type /Pages /Kids [{}] /Count {times} >>\nendobj\n\
                 3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 9 9] >>\nendobj\n",
                "3 0 R ".repeat(times)
            )
            .into_bytes()
        };
        let read = |times| budget::within(5_000_000, || pages_within(pdf(times)));
        assert_eq!(read(100).map(|pages| pages.unwrap().len()), Some(100));
        assert_eq!(read(1000), None);
    }

    #[test]
    fn a_document_with_too_many_pages_is_refused_before_they_are_counted() {
        // Each list has the next one, or the page, 30 times
        let listed = |levels: usize| {
            let mut objects = vec![b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()];
            for level in 0..levels {
                let kids = format!("{} 0 R ", level + 3).repeat(30);
                let count = 30usize.pow((levels - level) as u32);
                let list = format!("<< /Type /Pages /Count {count} /Kids [{kids}] >>");
                objects.push(list.into_bytes());
            }
            objects.push(b"<< /Type /Page /MediaBox [0 0 9 9] >>".to_vec());
            pdf(&objects)
        };
        assert!(range(listed(2), 1, 1).is_ok());
        work::reset();
        assert_eq!(range(listed(4), 1, 1), Err(Refusal::TooMuch));
        let looked_at = work::count(work::Work::PageTreeNodeLoads);
        assert!(looked_at < 25_000, "{looked_at}");
    }

    #[test]
    fn a_document_has_a_limit_of_its_own() {
        for (times, is_read) in [(1, true), (30, false)] {
            let pdf = drawing(times);
            let pages = budget::within(50_000_000, || pages_within(pdf.clone()));
            assert_eq!(pages.is_some(), is_read, "{times}");
            assert!(!is_read || pages.unwrap().is_ok());
            let range = budget::within(50_000_000, || range_within(pdf, 1, 1));
            assert_eq!(range.is_some(), is_read, "{times}");
        }
    }

    /// The pages of a PDF of `objects`, if they take less than a hundredth of
    /// what one can.
    fn takes(objects: &[Vec<u8>]) -> Option<Result<Vec<String>, Refusal>> {
        budget::within(budget::MOST / 100, || pages_within(pdf(objects)))
    }

    /// The objects of a PDF of `count` pages that have the same `entries`.
    fn like_each_other(count: usize, entries: &str) -> Vec<Vec<u8>> {
        let mut objects = objects(&vec![""; count]);
        for page in objects.iter_mut().skip(3).step_by(2) {
            *page = format!("<< /Type /Page /Parent 2 0 R {entries} >>").into_bytes();
        }
        objects
    }

    /// The objects of a PDF of 500 pages that share a list of 2,000 names of a
    /// `kind`, each for the object `of`.
    fn like_each_other_with_names(kind: &str, of: usize) -> Vec<Vec<u8>> {
        let shared = 4 + 2 * 500;
        let entries = format!("/Contents {} 0 R /Resources << /{kind} {shared} 0 R >>", shared + 1);
        let mut objects = like_each_other(500, &entries);
        let names: String = (0..2_000).map(|i| format!("/N{i} {of} 0 R ")).collect();
        objects.push(format!("<< {names} >>").into_bytes());
        objects.push(stream("", b"/N1 Do BT /N1 9 Tf (a) Tj ET"));
        objects
    }

    /// Only the names that a page draws are looked for in a list of drawings, so
    /// a long one that pages share takes no more for each.
    #[test]
    fn a_list_of_drawings_that_pages_share_takes_what_they_draw() {
        assert!(takes(&like_each_other_with_names("XObject", 5))
            .unwrap()
            .is_ok());
    }

    /// What many pages, fonts or marks share is looked at for each of them.
    #[test]
    fn what_is_shared_by_many_takes_its_size_each_time() {
        let pages = 500;
        let shared = 4 + 2 * pages;
        let list =
            |count: usize, of: &dyn Fn(usize) -> String| (0..count).map(of).collect::<String>();

        let mut notes = like_each_other(pages, &format!("/Annots {shared} 0 R"));
        notes
            .push(format!("[{}]", list(500, &|i| format!("{} 0 R ", shared + 1 + i))).into_bytes());
        for _ in 0..500 {
            notes.push(b"<< /Type /Annot /Subtype /Link /Rect [0 0 9 9] >>".to_vec());
        }
        assert_eq!(takes(&notes), None, "{}", "annotations");

        let mut layers = like_each_other(pages, "/Annots []");
        let groups = list(500, &|i| format!("{} 0 R ", shared + i));
        layers[0] = format!(
        "<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [{groups}] /D << /OFF [{groups}] >> \
         >> >>"
    )
        .into_bytes();
        for i in 0..500 {
            layers.push(format!("<< /Type /OCG /Name (capa{i}) >>").into_bytes());
        }
        assert_eq!(takes(&layers), None, "{}", "hidden layers");

        assert_eq!(takes(&like_each_other_with_names("Font", 3)), None, "{}", "fonts");

        let marks = "/OC /P BDC EMC ".repeat(500) + &text("uno");
        let mut members = objects(&[&marks]);
        let groups = "6 0 R ".repeat(1_000);
        members[3] = format!(
            "<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Resources << /Font << /F1 3 0 R >> \
         /Properties << /P << /Type /OCMD /OCGs [{groups}] >> >> >> >>"
        )
        .into_bytes();
        members.push(b"<< /Type /OCG /Name (capa) >>".to_vec());
        assert_eq!(takes(&members), None, "{}", "groups of a layer");

        for shared in [
            format!("/Encoding << /Differences [{}] >>", "9 /a ".repeat(2500)),
            format!("/Widths [{}]", "500 ".repeat(5_000)),
        ] {
            let (key, value) = shared.split_once(' ').unwrap();
            let shown = list(300, &|i| format!("BT /N{i} 9 Tf (a) Tj ET "));
            let mut fonts = objects(&[&shown]);
            fonts[3] = format!(
                "<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Resources << /Font << {} >> >> >>",
                list(300, &|i| format!("/N{i} {} 0 R ", 7 + i))
            )
            .into_bytes();
            fonts.push(value.as_bytes().to_vec());
            for i in 0..300 {
                let font = format!(
                    "<< /Type /Font /Subtype /Type1 /BaseFont /B{i} /FirstChar 0 {key} 6 0 R >>"
                );
                fonts.push(font.into_bytes());
            }
            assert_eq!(takes(&fonts), None, "{}", key);
        }
    }

    /// Only the names that a form draws are looked for in the resources that it
    /// shares with others.
    #[test]
    fn a_list_that_forms_share_takes_what_they_draw() {
        let forms = |names: usize| {
            let list = |of: &dyn Fn(usize) -> String| (0..100).map(of).collect::<String>();
            let mut objects = objects(&[&list(&|i| format!("/Y{i} Do "))]);
            objects[3] = format!(
                "<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Resources << /XObject << {} >> >> >>",
                list(&|i| format!("/Y{i} {} 0 R ", 7 + i))
            )
            .into_bytes();
            let shared: String = (0..names).map(|i| format!("/X{i} 3 0 R ")).collect();
            objects.push(format!("<< {shared} >>").into_bytes());
            for _ in 0..100 {
                let form = "/Subtype /Form /BBox [0 0 9 9] /Resources << /XObject 6 0 R >>";
                objects.push(stream(form, b"0 0 9 9 re f"));
            }
            budget::within(budget::MOST / 100, || range_within(pdf(&objects), 1, 1))
        };
        assert!(forms(100).unwrap().is_ok());
        assert!(forms(5_000).unwrap().is_ok());
    }

    /// Its lines are looked for wherever a form is drawn, as they can be a table's.
    #[test]
    fn a_form_takes_its_size_wherever_it_is_drawn() {
        let drawn = |times: usize| {
            let draw = |i| format!("q 1 0 0 1 {i} 0 cm /X Do Q ");
            let content: String = (0..times).map(draw).collect();
            let mut objects = objects(&[&content]);
            objects[3] = b"<< /Type /Page /Parent 2 0 R /Contents 5 0 R \
                           /Resources << /XObject << /X 6 0 R >> >> >>"
                .to_vec();
            let form = " 0 0 m".repeat(9_000);
            objects.push(stream("/Subtype /Form /BBox [0 0 9 9]", form.as_bytes()));
            takes(&objects)
        };
        assert!(drawn(50).unwrap().is_ok());
        assert_eq!(drawn(500), None);
    }

    /// Pages that name other fonts each have a form of their own, though a file
    /// has it once.
    #[test]
    fn a_form_that_is_written_again_takes_its_size() {
        let forms = |pages: usize| {
            let mut objects = objects(&vec!["/X Do"; pages]);
            let form = objects.len() + 1;
            for i in 0..pages {
                objects[3 + 2 * i] = format!(
                    "<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Resources \
                     << /XObject << /X {form} 0 R >> /Font << /F1 {} 0 R >> >> >>",
                    form + 1 + i
                )
                .into_bytes();
            }
            let mut noise = 1u32;
            let noise: String = (0..100_000)
                .map(|_| {
                    noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    char::from(b'A' + (noise >> 24) as u8 % 26)
                })
                .collect();
            let drawn = format!("%{noise}\nBT /F1 9 Tf (a) Tj ET");
            objects.push(stream("/Subtype /Form /BBox [0 0 9 9]", drawn.as_bytes()));
            objects.extend(vec![objects[2].clone(); pages]);
            budget::within(budget::MOST / 100, || range_within(pdf(&objects), 1, pages))
        };
        assert!(forms(5).unwrap().is_ok());
        assert_eq!(forms(50), None);
    }

    /// Each letter is looked for among the others on its line.
    #[test]
    fn a_line_of_many_letters_takes_what_they_do() {
        let line = |letters: usize| {
            let letters = "(A) Tj 12 0 Td ".repeat(letters);
            objects(&[&format!("BT /F1 9 Tf 9 9 Td {letters} ET")])
        };
        assert_eq!(takes(&line(40)).unwrap().unwrap()[0].trim(), ["A"; 40].join(" "));
        assert_eq!(takes(&line(20_000)), None);
    }
}
