//! Which of a page's annotations are seen, and what draws them. The text of a
//! page and a PDF of it must have the same ones.

use crate::annotation_types::{AnnotationFlags, Presentation};
use crate::object::{Object, ObjectRef};
use crate::optional_content::KnownLayers;
use crate::PdfDocument;
use std::collections::{HashMap, HashSet};

type Dictionary = HashMap<String, Object>;

/// The annotations that only show where there's something else to open, unless
/// they have a drawing.
const SHOWN_IF_DRAWN: [&str; 7] = [
    "FileAttachment",
    "Sound",
    "Movie",
    "Screen",
    "3D",
    "RichMedia",
    "TrapNet",
];

/// A page's annotations, seen as on a screen.
pub(crate) struct Notes<'a> {
    document: &'a PdfDocument,
    /// What can be seen of the page.
    page: (f32, f32, f32, f32),
    hidden: HashSet<String>,
    layers: KnownLayers,
}

impl<'a> Notes<'a> {
    pub(crate) fn of(document: &'a PdfDocument, page: usize) -> Self {
        Notes {
            document,
            page: document
                .get_page_visible_box(page)
                .unwrap_or((0.0, 0.0, 612.0, 792.0)),
            hidden: document.default_off_layers(),
            layers: KnownLayers::default(),
        }
    }

    /// An annotation's kind, if it's one that's seen.
    pub(crate) fn seen(&mut self, note: &Dictionary) -> Option<String> {
        let kind = self.document.entry_name(note, "Subtype")?;
        let flags = self.document.entry_integer(note, "F").unwrap_or(0);
        let flags = AnnotationFlags::new((flags & 0xFFFF_FFFF) as u32);
        let drawing = drawing(self.document, note);
        let is_seen = !kind.eq_ignore_ascii_case("Popup")
            && flags.shows(Some(&kind), Presentation::Display)
            && (drawing.is_some() || !SHOWN_IF_DRAWN.contains(&kind.as_str()))
            && self.is_on_the_page(note, kind.eq_ignore_ascii_case("Widget"))
            && !self.is_in_a_hidden_layer(note)
            && !drawing.is_some_and(|of| {
                let drawing = self.document.load_object_shared(of).ok();
                let drawing = drawing.as_ref().and_then(|drawing| drawing.as_dict());
                drawing.is_some_and(|drawing| self.is_in_a_hidden_layer(drawing))
            })
            && crate::annotations::markup_3d(note, &|o| self.document.resolve_object(o).ok())
                .is_none();
        is_seen.then_some(kind)
    }

    fn is_in_a_hidden_layer(&mut self, drawn: &Dictionary) -> bool {
        drawn.get("OC").is_some_and(|layer| {
            self.layers
                .layer(layer, None, Some(self.document), &self.hidden)
                .is_hidden
        })
    }

    fn is_on_the_page(&self, note: &Dictionary, is_field: bool) -> bool {
        let Some([x0, y0, x1, y1]) = rectangle(self.document, note, "Rect") else {
            return false;
        };
        let (left, bottom, right, top) = self.page;
        let has_room = !is_field || (x1 - x0 >= 0.1 && y1 - y0 >= 0.1);
        has_room && x0 <= right && x1 >= left && y0 <= top && y1 >= bottom
    }
}

/// The corners of a rectangle, the least first.
fn rectangle(document: &PdfDocument, dict: &Dictionary, key: &str) -> Option<[f32; 4]> {
    let corners = document.resolve_shared(dict.get(key)?).ok()?;
    let corners = corners.as_array().filter(|corners| corners.len() == 4)?;
    let mut numbers = [0.0; 4];
    for (number, corner) in numbers.iter_mut().zip(corners) {
        *number = match *document.resolve_shared(corner).ok()? {
            Object::Integer(n) => n as f32,
            Object::Real(n) => n as f32,
            _ => return None,
        };
    }
    let [a, b, c, d] = numbers;
    Some([a.min(c), b.min(d), a.max(c), b.max(d)])
}

/// The drawing that an annotation shows: the one for the state that it's in, if
/// there's one for each.
pub(crate) fn drawing(document: &PdfDocument, note: &Dictionary) -> Option<ObjectRef> {
    let is_drawing = |object: &Object| {
        let of = object.as_reference()?;
        let object = document.load_object_shared(of).ok()?;
        matches!(*object, Object::Stream { .. }).then_some(of)
    };
    let looks = document.resolve_shared(note.get("AP")?).ok()?;
    let look = looks.as_dict()?.get("N")?;
    if let Some(of) = is_drawing(look) {
        return Some(of);
    }
    let states = document.resolve_shared(look).ok()?;
    let states = states.as_dict()?;
    match document.entry_name(note, "AS") {
        Some(state) => is_drawing(states.get(&state)?),
        // The only one there is, as other readers have it
        None if states.len() == 1 => is_drawing(states.values().next()?),
        None => None,
    }
}

/// Whether a reader writes what an annotation says on the page, which it does
/// for a box of text and a line's caption that have no drawing.
pub(crate) fn is_written(document: &PdfDocument, note: &Dictionary, kind: &str) -> bool {
    let has_caption = || {
        let caption = note
            .get("Cap")
            .and_then(|c| document.resolve_object(c).ok());
        matches!(caption, Some(Object::Boolean(true)))
    };
    let is_text = kind.eq_ignore_ascii_case("FreeText") || kind == "Line" && has_caption();
    is_text && drawing(document, note).is_none()
}
