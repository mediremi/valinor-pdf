//! What this crate is for: the text of a PDF's pages, and PDFs of some of its
//! pages. The PDF comes from someone else, and may be damaged or made to do
//! harm, so everything here ends in an answer that says nothing of what the
//! PDF has in it.

use crate::converters::ConversionOptions;
use crate::object::Object;
use crate::{Error, PdfDocument};
use std::panic::{catch_unwind, AssertUnwindSafe};

/// Why a PDF isn't read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// It opens only with a password, or a certificate.
    Protected,
    /// It's damaged, isn't a PDF, or doesn't have the pages asked for.
    Unreadable,
}

/// The text of each page, in order: `""` for one that has none, such as a
/// scanned one, or that is damaged when others aren't.
pub fn pages(pdf: Vec<u8>) -> Result<Vec<String>, Refusal> {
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
    let document = open(pdf)?;
    opens(&document).map_err(|error| refusal(&error))?;
    let count = count(&document)?;
    if first < 1 || last < first || last > count {
        return Err(Refusal::Unreadable);
    }
    if (first..=last).all(|page| is_lost(&document, page - 1)) {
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

/// Whether nothing is left of what draws a page, as in a file that was cut
/// short. A page that says it has nothing is a blank one.
fn is_lost(document: &PdfDocument, page: usize) -> bool {
    let Some(page) = attempt(|| document.page_object(page)) else {
        return true;
    };
    let Some(contents) = page.as_dict().and_then(|page| page.get("Contents")) else {
        return false;
    };
    // Streams are never inside another object, but a list of them can be
    let is_left = |object: &Object| {
        let Object::Reference(of) = object else {
            return false;
        };
        match attempt(|| document.load_object(*of)) {
            Some(Object::Stream { dict, data }) if crate::range::draws(document, &dict) => {
                attempt(|| document.decrypted_stream(&dict, &data, *of)).is_some()
            },
            _ => false,
        }
    };
    match attempt(|| document.resolve_object(contents)) {
        Some(Object::Array(parts)) => !parts.is_empty() && !parts.iter().any(is_left),
        _ => !is_left(contents),
    }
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
