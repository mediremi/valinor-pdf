//! Tells a page that has lost what draws it, as in a file that was cut short,
//! from one that's blank because it was made so.

use crate::content::operators::{Operator, TextElement};
use crate::content::parser::for_each_wanted_operator;
use crate::object::{Object, ObjectRef};
use crate::optional_content::KnownLayers;
use crate::{PdfDocument, Result};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::io::Read;

/// The most bytes that a stream which holds nothing takes, as compressing
/// nothing gives some.
const MOST_FOR_NOTHING: usize = 16;

/// How deep forms draw each other at most.
const MAX_DEPTH: usize = 16;

/// How many times `q` is followed without its `Q`. More than any page has.
const MAX_SAVED: usize = 1024;

/// Whether a page has lost its content, or shows nothing but images and forms
/// that are lost. One that still shows anything else isn't lost, whatever it
/// misses: a letter without its logo or its font can be read. The text behind a
/// scanned page, which isn't shown, isn't anything else.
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
    if document.has_lost_its_ancestors(index, page) {
        return Ok(true);
    }
    let mut forms = Forms {
        document,
        seen: HashMap::new(),
        hidden: document.default_off_layers(),
        layers: KnownLayers::default(),
    };
    let page_scope = Scope {
        resources: page.get("Resources"),
        outer: None,
    };
    let shows = forms.shows(&content, &page_scope, Paint::default(), 0);
    Ok(shows == Shows::OnlyLost && !crate::range::shows_a_note(document, index, page))
}

/// What a stream of instructions says, unless it's lost: a part is enough.
/// It's empty for one that isn't read, such as one that's too long.
pub(crate) fn content(document: &PdfDocument, stream: &Object, of: ObjectRef) -> Option<Vec<u8>> {
    if !matches!(stream, Object::Stream { .. }) {
        return None;
    }
    let read = document.decode_stream_with_encryption(stream, of);
    match read {
        Ok(content) if !content.is_empty() => Some(content),
        _ => {
            let (dict, data) = decrypted(document, stream, of)?;
            let is_unread = read.is_err() && inflates(document, &dict, &data) == Some(true);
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

/// What someone sees of a drawing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Shows {
    /// Nothing, and it never did.
    Nothing,
    /// Nothing, but it did.
    OnlyLost,
    Something,
}

/// What decides whether something that's drawn can be seen.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Paint {
    fills: bool,
    strokes: bool,
    /// How text is drawn (ISO 32000-1 Table 106).
    text: u8,
    /// Whether 1 is white in the colour space, rather than all of an ink.
    one_is_white: bool,
}

impl Default for Paint {
    fn default() -> Self {
        Paint {
            fills: true,
            strokes: true,
            text: 0,
            one_is_white: true,
        }
    }
}

impl Paint {
    /// Fills with a colour of a printer's or a screen's.
    fn fill(&mut self, components: &[f32]) {
        self.one_is_white = true;
        self.fills = is_seen(components, true);
    }

    fn shows(&self, text: &[u8]) -> bool {
        let is_shown = match self.text {
            0 | 4 => self.fills,
            1 | 5 => self.strokes,
            2 | 6 => self.fills || self.strokes,
            _ => false,
        };
        is_shown && text.iter().any(|byte| *byte != b' ')
    }
}

/// Whether a colour isn't white, as paper is.
fn is_seen(components: &[f32], one_is_white: bool) -> bool {
    match components {
        [_, _, _, _] => components.iter().any(|ink| *ink > 0.0),
        _ if one_is_white => components.iter().any(|light| *light < 1.0),
        _ => components.iter().any(|ink| *ink > 0.0),
    }
}

/// The resources of a page or form, and of what draws it, where readers look for
/// what they don't have.
struct Scope<'a> {
    resources: Option<&'a Object>,
    outer: Option<&'a Scope<'a>>,
}

impl<'a> Scope<'a> {
    /// From the nearest.
    fn all(&'a self) -> impl Iterator<Item = Option<&'a Object>> {
        std::iter::successors(Some(self), |scope| scope.outer).map(|scope| scope.resources)
    }
}

struct Forms<'a> {
    document: &'a PdfDocument,
    /// What each image and form seen so far shows, as each is painted.
    seen: HashMap<(ObjectRef, Paint), Shows>,
    /// The layers that the document hides.
    hidden: HashSet<String>,
    layers: KnownLayers,
}

impl Forms<'_> {
    fn shows(&mut self, content: &[u8], scope: &Scope, mut paint: Paint, depth: usize) -> Shows {
        let shows_more = Cell::new(false);
        let mut names: Vec<(String, Paint)> = Vec::new();
        let mut drawn = HashSet::new();
        let mut saved = Vec::new();
        let mut has_path = false;
        let mut inks = HashMap::new();
        for_each_wanted_operator(
            content,
            |_| !shows_more.get(),
            |operator| match operator {
                Operator::SaveState => {
                    if saved.len() < MAX_SAVED {
                        saved.push(paint);
                    }
                },
                Operator::RestoreState => paint = saved.pop().unwrap_or(paint),
                Operator::Tr { render } => paint.text = render.min(7),
                Operator::SetFillGray { gray } => paint.fill(&[gray]),
                Operator::SetStrokeGray { gray } => paint.strokes = gray < 1.0,
                Operator::SetFillRgb { r, g, b } => paint.fill(&[r, g, b]),
                Operator::SetStrokeRgb { r, g, b } => paint.strokes = is_seen(&[r, g, b], true),
                Operator::SetFillCmyk { c, m, y, k } => paint.fill(&[c, m, y, k]),
                Operator::SetStrokeCmyk { c, m, y, k } => {
                    paint.strokes = is_seen(&[c, m, y, k], true);
                },
                Operator::SetFillColorSpace { name } => {
                    paint.fills = true;
                    paint.one_is_white = !*inks
                        .entry(name)
                        .or_insert_with_key(|name| self.is_ink(name, scope));
                },
                Operator::SetStrokeColorSpace { .. } => paint.strokes = true,
                Operator::SetFillColor { components } => {
                    paint.fills = is_seen(&components, paint.one_is_white);
                },
                Operator::SetFillColorN { components, name } => {
                    paint.fills = name.is_some() || is_seen(&components, paint.one_is_white);
                },
                Operator::SetStrokeColor { .. } | Operator::SetStrokeColorN { .. } => {
                    paint.strokes = true;
                },
                Operator::Rectangle { .. }
                | Operator::LineTo { .. }
                | Operator::CurveTo { .. }
                | Operator::CurveToV { .. }
                | Operator::CurveToY { .. } => has_path = true,
                Operator::EndPath => has_path = false,
                Operator::Fill | Operator::FillEvenOdd => {
                    shows_more.set(shows_more.get() || has_path && paint.fills);
                    has_path = false;
                },
                Operator::Stroke | Operator::CloseAndStroke => {
                    shows_more.set(shows_more.get() || has_path && paint.strokes);
                    has_path = false;
                },
                Operator::FillStroke
                | Operator::FillStrokeEvenOdd
                | Operator::CloseFillStroke
                | Operator::CloseFillStrokeEvenOdd => {
                    shows_more.set(shows_more.get() || has_path && (paint.fills || paint.strokes));
                    has_path = false;
                },
                Operator::Tj { text }
                | Operator::Quote { text }
                | Operator::DoubleQuote { text, .. } => {
                    shows_more.set(shows_more.get() || paint.shows(&text));
                },
                Operator::TJ { array } => {
                    let is_shown = array.iter().any(|element| match element {
                        TextElement::String(text) => paint.shows(text),
                        TextElement::Offset(_) => false,
                    });
                    shows_more.set(shows_more.get() || is_shown);
                },
                Operator::PaintShading { .. } | Operator::InlineImage { .. } => {
                    shows_more.set(true);
                },
                Operator::Do { name } => {
                    if drawn.insert((name.clone(), paint)) {
                        names.push((name, paint));
                    }
                },
                _ => {},
            },
        );
        if shows_more.get() {
            return Shows::Something;
        }
        let mut shows = Shows::Nothing;
        for (name, paint) in names {
            shows = shows.max(match self.named(&name, scope) {
                Named::Nothing => Shows::Nothing,
                Named::Lost => Shows::OnlyLost,
                Named::Drawing(drawing) => self.drawing(drawing, scope, paint, depth),
            });
            if shows == Shows::Something {
                break;
            }
        }
        shows
    }

    /// Whether a colour space is of inks, so that 0 is white in it.
    fn is_ink(&self, name: &str, scope: &Scope) -> bool {
        let space = scope.all().find_map(|resources| {
            let spaces = self.entry(resources, "ColorSpace")?;
            let space = self.document.resolve_object(spaces.as_dict()?.get(name)?);
            space.ok().filter(|space| !matches!(space, Object::Null))
        });
        let family = space
            .as_ref()
            .and_then(Object::as_array)
            .and_then(|space| space.first())
            .and_then(Object::as_name);
        matches!(family.unwrap_or(name), "Separation" | "DeviceN" | "Indexed" | "Pattern")
    }

    fn entry(&self, resources: Option<&Object>, key: &str) -> Option<Object> {
        let resources = self.document.resolve_object(resources?).ok()?;
        self.document
            .resolve_object(resources.as_dict()?.get(key)?)
            .ok()
    }

    /// The image or form that has a `name` where it's drawn.
    fn named(&self, name: &str, scope: &Scope) -> Named {
        let mut has_lists = true;
        let mut is_lost = false;
        for resources in scope.all() {
            let is_list = |object: Option<&Object>| {
                object.is_some_and(|object| {
                    let object = self.document.resolve_object(object);
                    object.is_ok_and(|object| object.as_dict().is_some())
                })
            };
            if !is_list(resources) {
                has_lists = false;
                continue;
            }
            match self.entry(resources, "XObject") {
                Some(Object::Dictionary(drawings)) => {
                    if let Some(Object::Reference(of)) = drawings.get(name) {
                        let drawing = self.document.load_object_shared(*of);
                        if !matches!(drawing.as_deref(), Ok(Object::Null)) {
                            return Named::Drawing(*of);
                        }
                    }
                    // A stream is always an object of its own, and one that's
                    // gone is looked for further out
                    is_lost |= drawings.contains_key(name);
                },
                Some(_) => has_lists = false,
                None => {},
            }
        }
        // A name that nothing has was always blank
        if has_lists && !is_lost {
            Named::Nothing
        } else {
            Named::Lost
        }
    }

    fn drawing(&mut self, of: ObjectRef, scope: &Scope, paint: Paint, depth: usize) -> Shows {
        if let Some(shows) = self.seen.get(&(of, paint)) {
            return *shows;
        }
        // One that draws itself, or what draws it, shows nothing by it
        self.seen.insert((of, paint), Shows::Nothing);
        let shows = self.drawing_unseen(of, scope, paint, depth);
        self.seen.insert((of, paint), shows);
        shows
    }

    fn drawing_unseen(
        &mut self,
        of: ObjectRef,
        scope: &Scope,
        paint: Paint,
        depth: usize,
    ) -> Shows {
        let drawing = self.document.load_object(of);
        let Some(dict) = drawing.as_ref().ok().and_then(Object::as_dict) else {
            return Shows::OnlyLost;
        };
        let layer = dict.get("OC");
        if layer.is_some_and(|layer| {
            self.layers
                .layer(layer, None, Some(self.document), &self.hidden)
                .is_hidden
        }) {
            return Shows::Nothing;
        }
        let drawing = drawing.as_ref().unwrap();
        let subtype = self.document.entry_name(dict, "Subtype");
        // Readers draw nothing else, such as what was only for some printers
        if subtype
            .as_deref()
            .is_some_and(|kind| !["Form", "Image"].contains(&kind))
        {
            return Shows::Nothing;
        }
        if subtype.as_deref() != Some("Form") {
            let is_left = decrypted(self.document, drawing, of).is_some_and(|(dict, data)| {
                !data.is_empty() && inflates(self.document, &dict, &data) != Some(false)
            });
            return if is_left {
                Shows::Something
            } else {
                Shows::OnlyLost
            };
        }
        let Some(content) = content(self.document, drawing, of) else {
            return Shows::OnlyLost;
        };
        if depth >= MAX_DEPTH {
            return Shows::Something;
        }
        // Without any of its own, it's as if what draws it drew what it does
        let own = Scope {
            resources: dict.get("Resources"),
            outer: Some(scope),
        };
        let scope = own.resources.map_or(scope, |_| &own);
        self.shows(&content, scope, paint, depth + 1)
    }
}

/// What a name draws.
enum Named {
    Nothing,
    Lost,
    Drawing(ObjectRef),
}

/// Whether compressed data gives anything, or `None` if it's not compressed, or
/// in a way that isn't known here. What it gives isn't read further, as an image
/// is large and can be damaged anywhere without being lost.
fn inflates(document: &PdfDocument, dict: &HashMap<String, Object>, data: &[u8]) -> Option<bool> {
    let first = match document.resolve_object(dict.get("Filter")?).ok()? {
        Object::Array(filters) => document.resolve_object(filters.first()?).ok()?,
        filter => filter,
    };
    match first.as_name()? {
        "FlateDecode" | "Fl" => {},
        // A JPEG has marks at its start and before what it shows
        "DCTDecode" | "DCT" => {
            let start = &data[..data.len().min(1024)];
            let scan = memchr::memmem::find(start, b"\xFF\xD8")
                .and_then(|at| memchr::memmem::find(&data[at..], b"\xFF\xDA"));
            return Some(scan.is_some());
        },
        _ => return None,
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
