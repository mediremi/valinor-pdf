//! Tells a page that has lost what draws it, as in a file that was cut short,
//! from one that's blank because it was made so.

use crate::content::operators::Operator;
use crate::content::parser::for_each_wanted_operator;
use crate::object::{Object, ObjectRef};
use crate::{PdfDocument, Result};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::io::Read;

/// The most bytes that a stream which holds nothing takes, as compressing
/// nothing gives some.
const MOST_FOR_NOTHING: usize = 16;

/// How deep forms draw each other at most.
const MAX_DEPTH: usize = 16;

/// Whether a page has lost its content, or draws nothing but images and forms
/// that are lost. One that still draws anything else isn't lost, whatever it
/// misses: a letter without its logo or its font can be read.
pub(crate) fn is_lost(document: &PdfDocument, index: usize) -> Result<bool> {
    let page = document.page_object(index)?;
    let Some(page) = page.as_dict() else {
        return Ok(true);
    };
    let contents = match page.get("Contents") {
        None | Some(Object::Null) => return Ok(false),
        Some(contents) => contents,
    };
    let is_left = |part: &Object| {
        // Streams are never inside another object, but a list of them can be
        let Object::Reference(of) = part else {
            return false;
        };
        document
            .load_object(*of)
            .is_ok_and(|stream| content(document, &stream, *of).is_some())
    };
    let is_left = match document.resolve_object(contents)? {
        Object::Array(parts) => parts.is_empty() || parts.iter().any(is_left),
        _ => is_left(contents),
    };
    if !is_left {
        return Ok(true);
    }
    // It can be too long to be read here, and still be drawn
    let Ok(content) = document.cached_page_content(index) else {
        return Ok(false);
    };
    let mut forms = Forms {
        document,
        lost: HashMap::new(),
    };
    Ok(forms.all_is_lost(&content, page.get("Resources"), 0))
}

/// What a stream of instructions says, unless it's lost: a part is enough.
/// It's empty for one that isn't read, such as one that's too long.
fn content(document: &PdfDocument, stream: &Object, of: ObjectRef) -> Option<Vec<u8>> {
    let Object::Stream { dict, .. } = stream else {
        return None;
    };
    if !crate::range::draws(document, dict) {
        return None;
    }
    let read = document.decode_stream_with_encryption(stream, of);
    match read {
        Ok(content) if !content.is_empty() => Some(content),
        _ => {
            let (dict, data) = decrypted(document, stream, of)?;
            let is_unread = read.is_err() && inflates(&dict, &data) == Some(true);
            (is_unread || data.len() <= MOST_FOR_NOTHING).then(Vec::new)
        },
    }
}

/// A stream's dictionary and data without encryption, still compressed.
fn decrypted(
    document: &PdfDocument,
    stream: &Object,
    of: ObjectRef,
) -> Option<(HashMap<String, Object>, Vec<u8>)> {
    let Object::Stream { dict, data } = stream else {
        return None;
    };
    document.decrypted_stream(dict, data, of).ok()
}

struct Forms<'a> {
    document: &'a PdfDocument,
    /// Whether each image and form seen so far is lost.
    lost: HashMap<ObjectRef, bool>,
}

impl Forms<'_> {
    /// Whether `content` draws images or forms, all of them lost, and nothing
    /// else but boxes, such as a white one behind a scanned page.
    fn all_is_lost(&mut self, content: &[u8], resources: Option<&Object>, depth: usize) -> bool {
        let draws_more = Cell::new(false);
        let mut names = HashSet::new();
        for_each_wanted_operator(
            content,
            |operator| {
                !draws_more.get()
                    && matches!(
                        operator,
                        b"Do" | b"Tj" | b"TJ" | b"'" | b"\"" | b"sh" | b"l" | b"c" | b"v" | b"y"
                    )
            },
            |operator| match operator {
                Operator::Do { name } => {
                    names.insert(name);
                },
                Operator::Tj { .. }
                | Operator::TJ { .. }
                | Operator::Quote { .. }
                | Operator::DoubleQuote { .. }
                | Operator::PaintShading { .. }
                | Operator::InlineImage { .. }
                | Operator::LineTo { .. }
                | Operator::CurveTo { .. }
                | Operator::CurveToV { .. }
                | Operator::CurveToY { .. } => draws_more.set(true),
                _ => {},
            },
        );
        if draws_more.get() || names.is_empty() {
            return false;
        }
        let resolved = |object: Option<&Object>| self.document.resolve_object(object?).ok();
        let drawings = match resolved(resources) {
            Some(Object::Dictionary(resources)) => match resources.get("XObject") {
                Some(drawings) => resolved(Some(drawings)),
                None => return false,
            },
            _ => return resources.is_some(),
        };
        let Some(Object::Dictionary(drawings)) = drawings else {
            return true;
        };
        // A name that nothing has was always blank
        let mut drawn = names
            .iter()
            .filter_map(|name| drawings.get(name))
            .peekable();
        drawn.peek().is_some() && drawn.all(|drawing| self.is_lost(drawing, resources, depth))
    }

    /// Whether an image or form is lost, or a form has lost all that it draws.
    fn is_lost(&mut self, drawing: &Object, resources: Option<&Object>, depth: usize) -> bool {
        let Object::Reference(of) = drawing else {
            return true;
        };
        if let Some(lost) = self.lost.get(of) {
            return *lost;
        }
        // One that draws itself draws nothing by it
        self.lost.insert(*of, false);
        let lost = self.has_lost_all(*of, resources, depth);
        self.lost.insert(*of, lost);
        lost
    }

    fn has_lost_all(&mut self, of: ObjectRef, resources: Option<&Object>, depth: usize) -> bool {
        let Ok(drawing) = self.document.load_object(of) else {
            return true;
        };
        let Some(dict) = drawing.as_dict() else {
            return true;
        };
        let subtype = self.document.entry_name(dict, "Subtype");
        if subtype.as_deref() != Some("Form") {
            return decrypted(self.document, &drawing, of).is_none_or(|(dict, data)| {
                data.is_empty() || inflates(&dict, &data) == Some(false)
            });
        }
        let Some(content) = content(self.document, &drawing, of) else {
            return true;
        };
        let resources = dict.get("Resources").or(resources);
        depth < MAX_DEPTH && self.all_is_lost(&content, resources, depth + 1)
    }
}

/// Whether compressed data gives anything, or `None` if it's not compressed, or
/// not in the way that's the most common. What it gives isn't read further, as
/// an image is large and can be damaged anywhere without being lost.
fn inflates(dict: &HashMap<String, Object>, data: &[u8]) -> Option<bool> {
    let first = match dict.get("Filter") {
        Some(Object::Array(filters)) => filters.first(),
        filter => filter,
    };
    if !matches!(first.and_then(Object::as_name), Some("FlateDecode" | "Fl")) {
        return None;
    }
    // Noise can start as compressed data does without its header, but it doesn't
    // go on to give more than it takes
    let much = data.len().min(4096);
    let gives = |from: &mut dyn Read, least: usize| from.read_exact(&mut vec![0; least]).is_ok();
    let after_header = data.get(2..).unwrap_or_default();
    Some(
        gives(&mut flate2::read::ZlibDecoder::new(data), 1)
            || gives(&mut flate2::read::DeflateDecoder::new(after_header), much)
            || gives(&mut flate2::read::DeflateDecoder::new(data), much),
    )
}
