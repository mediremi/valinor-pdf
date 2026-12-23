//! Writes some of a PDF's pages as a PDF of their own.
//!
//! It has what draws the pages and nothing else: no outline, attached files,
//! scripts, links or description. So it's made by copying what's
//! known to draw, not by leaving out what's known to do something else.

use crate::object::{Object, ObjectRef};
use crate::{Error, PdfDocument, Result};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::io::Write;
use std::rc::Rc;

type Dictionary = HashMap<String, Object>;

/// What a page has that draws it (ISO 32000-1 Table 30), besides its resources
/// and annotations.
const PAGE_KEYS: [&str; 6] = [
    "MediaBox", "CropBox", "Rotate", "UserUnit", "Contents", "Group",
];

/// What an annotation has that draws it (Tables 164 to 182): a drawing of its
/// own, in `AP`, or what a reader makes one of if it has none, or one that a
/// reader doesn't use, as some don't for a highlight.
const ANNOTATION_KEYS: [&str; 21] = [
    "Subtype",
    "Rect",
    "F",
    "OC",
    "AP",
    "AS",
    "BE",
    "BS",
    "Border",
    "C",
    "CA",
    "CL",
    "IC",
    "InkList",
    "L",
    "LE",
    "Q",
    "QuadPoints",
    "RD",
    "Rotate",
    "Vertices",
];

/// What an annotation says, which only shows if it has no drawing.
const ANNOTATION_TEXTS: [&str; 3] = ["Contents", "DA", "DS"];

/// What a form's field has that draws its value, itself or through its parents
/// (Tables 220, 222 and 228 to 231).
const FIELD_KEYS: [&str; 10] = ["FT", "V", "DA", "Q", "Ff", "MaxLen", "Opt", "TI", "I", "DS"];

/// The flags of an annotation that isn't shown (Table 165): `Hidden` and
/// `NoView`.
const NOT_SHOWN: i64 = 1 << 1 | 1 << 5;

/// What a layer has besides its name (Table 98). How it's used says who made
/// it, and only matters to what the pages aren't made for.
const LAYER_KEYS: [&str; 3] = ["Type", "Name", "Intent"];

/// What describes a thing with a type, such as a font, rather than drawing it.
const DESCRIPTIONS: [&str; 4] = ["AF", "LastModified", "Metadata", "PieceInfo"];

/// How many parents a field has at most.
const MAX_FIELD_PARENTS: usize = 32;

/// Annotations that only show where there's something else to open. A link
/// isn't one of them, as it can have a border.
const ANNOTATIONS_LEFT_OUT: [&str; 8] = [
    "Popup",
    "FileAttachment",
    "Sound",
    "Movie",
    "Screen",
    "3D",
    "RichMedia",
    "TrapNet",
];

/// What a stream's dictionary may have that isn't for drawing: its data in
/// another file, another PDF's page, and descriptions of it.
const STREAM_KEYS_LEFT_OUT: [&str; 13] = [
    "Length",
    "F",
    "FFilter",
    "FDecodeParms",
    "Ref",
    "OPI",
    "AF",
    "Metadata",
    "PieceInfo",
    "LastModified",
    "StructParent",
    "StructParents",
    "Measure",
];

/// Things that a page's drawing never needs, wherever a file may have put them.
const TYPES_LEFT_OUT: [&str; 16] = [
    "Action",
    "Annot",
    "Catalog",
    "DocTimeStamp",
    "EmbeddedFile",
    "F",
    "Filespec",
    "Metadata",
    "ObjStm",
    "Outlines",
    "Page",
    "Pages",
    "Sig",
    "StructElem",
    "StructTreeRoot",
    "XRef",
];

/// The resources that a page keeps only if it uses them, which are what can be
/// large.
const NAMED: [&str; 2] = ["Font", "XObject"];

/// More objects than any document's drawings have.
const MAX_OBJECTS: usize = 1_000_000;

/// How many bytes a stream has at least to be worth compressing.
const LEAST_COMPRESSED: usize = 200;

/// How deep arrays and dictionaries go inside each other.
const MAX_DEPTH: usize = 64;

/// The pages from `first` to `last`, counting from 0.
pub(crate) fn write(document: &PdfDocument, first: usize, last: usize) -> Result<Vec<u8>> {
    let mut writer = Writer {
        document,
        out: Vec::new(),
        offsets: Vec::new(),
        numbers: HashMap::new(),
        queue: VecDeque::new(),
        layers: layers_of(document),
        fields: Vec::new(),
        unwritten_fields: Vec::new(),
        borrowed: HashMap::new(),
        names: HashMap::new(),
    };
    // Readers take four bytes that aren't ASCII as a sign that it isn't text
    writer
        .out
        .extend_from_slice(b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n");

    let catalog = writer.reserve();
    let tree = writer.reserve();
    let mut kids = Vec::new();
    for index in first..=last {
        let page = document.page_object(index)?;
        let page = page
            .as_dict()
            .ok_or_else(|| Error::InvalidPdf("a page isn't one".into()))?;
        let number = writer.reserve();
        let page = writer.page(index, page, tree);
        writer.object(number, &page)?;
        for (number, field) in std::mem::take(&mut writer.unwritten_fields) {
            writer.object(number, &field)?;
        }
        kids.push(reference(number));
        writer.write_queued()?;
    }

    let count = Object::Integer(kids.len() as i64);
    writer.object(
        tree,
        &dictionary([
            ("Type", name("Pages")),
            ("Kids", Object::Array(kids)),
            ("Count", count),
        ]),
    )?;
    let mut entries = vec![("Type", name("Catalog")), ("Pages", reference(tree))];
    if let Some(form) = writer.form() {
        entries.push(("AcroForm", form));
    }
    if let Some(layers) = writer.layers() {
        entries.push(("OCProperties", layers));
    }
    let root = dictionary(entries);
    writer.object(catalog, &root)?;
    writer.write_queued()?;
    writer.finish(catalog)
}

struct Writer<'a> {
    document: &'a PdfDocument,
    out: Vec<u8>,
    /// Where each object starts, from object 1.
    offsets: Vec<Option<usize>>,
    /// The number here of each object of the document that's needed.
    numbers: HashMap<ObjectRef, usize>,
    /// Those of them that aren't written yet.
    queue: VecDeque<(ObjectRef, usize)>,
    /// The document's layers, which can be without a type of their own.
    layers: HashSet<ObjectRef>,
    /// The numbers of the pages' form fields.
    fields: Vec<usize>,
    unwritten_fields: Vec<(usize, Object)>,
    /// What each form, font, pattern or mask seen so far takes from a page's
    /// resources, as the pages of a document can share many.
    borrowed: HashMap<ObjectRef, Rc<Borrowed>>,
    /// The names in the content of each form and glyph seen so far.
    names: HashMap<ObjectRef, Rc<HashSet<String>>>,
}

/// A name in one of the lists in [`NAMED`]: each can have its own.
type Named = (&'static str, String);

/// `names`, each of which can be in any of the lists.
fn in_any_list(names: HashSet<String>) -> HashSet<Named> {
    names
        .into_iter()
        .flat_map(|name| NAMED.map(|kind| (kind, name.clone())))
        .collect()
}

/// What draws with resources that aren't its own needs from a page's.
#[derive(Default)]
struct Borrowed {
    /// The fonts and images that it names and doesn't have.
    names: HashSet<Named>,
    /// What it draws with, which can take others.
    drawings: Vec<ObjectRef>,
}

impl Writer<'_> {
    fn reserve(&mut self) -> usize {
        self.offsets.push(None);
        self.offsets.len()
    }

    /// `page` with only what draws it.
    fn page(&mut self, index: usize, page: &Dictionary, tree: usize) -> Object {
        let mut kept = self.only(page, &PAGE_KEYS);
        if let Some(Object::Dictionary(mut resources)) = self.resolved(page.get("Resources")) {
            self.keep_used(index, page, &mut resources);
            kept.insert("Resources".into(), Object::Dictionary(self.resources(resources)));
        }
        if let Some(Object::Array(annotations)) = self.resolved(page.get("Annots")) {
            let drawn: Vec<Object> = annotations
                .iter()
                .filter_map(|a| self.annotation(a))
                .collect();
            if !drawn.is_empty() {
                kept.insert("Annots".into(), Object::Array(drawn));
            }
        }
        // Required, but a reader does without them, as the one that made
        // the file may have
        kept.entry("Resources".into())
            .or_insert_with(|| dictionary([]));
        kept.entry("MediaBox".into())
            .or_insert_with(|| Object::Array([0, 0, 612, 792].map(Object::Integer).to_vec()));
        kept.insert("Type".into(), name("Page"));
        kept.insert("Parent".into(), reference(tree));
        Object::Dictionary(kept)
    }

    /// Leaves in a page's `resources` only the fonts and images that it uses, or
    /// that what it draws may take from it: a form or a font should have all
    /// that it draws with, but readers look in the page's resources for what it
    /// doesn't. The pages of a document can share a list of everything in it,
    /// and one page would bring the images of all.
    fn keep_used(&mut self, index: usize, page: &Dictionary, resources: &mut Dictionary) {
        let Ok(content) = self.document.cached_page_content(index) else {
            return;
        };
        let mut lists: Vec<(&str, Dictionary)> = NAMED
            .into_iter()
            .filter_map(|kind| match self.resolved(resources.get(kind)) {
                Some(Object::Dictionary(entries)) => Some((kind, entries)),
                _ => None,
            })
            .collect();

        // Whatever else the page has can draw with its fonts and images
        let mut others = resources.clone();
        others.retain(|kind, _| !NAMED.contains(&kind.as_str()));
        let mut to_see = self.drawings(&others);
        to_see.extend(self.appearances(page));

        let mut used = in_any_list(names_in(&content));
        let mut names: Vec<Named> = used.iter().cloned().collect();
        let mut seen = HashSet::new();
        loop {
            for (kind, name) in names.drain(..) {
                to_see.extend(
                    lists
                        .iter()
                        .filter(|(list, _)| *list == kind)
                        .filter_map(|(_, list)| list.get(&name).cloned()),
                );
            }
            let Some(drawing) = to_see.pop() else { break };
            let borrowed = match drawing {
                Object::Reference(of) if !seen.insert(of) => continue,
                Object::Reference(of) => match self.borrowed.get(&of) {
                    Some(borrowed) => borrowed.clone(),
                    None => {
                        let borrowed = Rc::new(self.borrowed_by(&drawing));
                        self.borrowed.insert(of, borrowed.clone());
                        borrowed
                    },
                },
                drawing => Rc::new(self.borrowed_by(&drawing)),
            };
            to_see.extend(borrowed.drawings.iter().map(|of| Object::Reference(*of)));
            for name in &borrowed.names {
                if used.insert(name.clone()) {
                    names.push(name.clone());
                }
            }
        }
        for (kind, mut list) in lists.drain(..) {
            list.retain(|name, _| used.contains(&(kind, name.clone())));
            resources.insert(kind.into(), Object::Dictionary(list));
        }
    }

    /// What a form, font, pattern or mask may take from the page that draws it.
    fn borrowed_by(&mut self, drawing: &Object) -> Borrowed {
        let mut borrowed = Borrowed::default();
        // Lists of resources that are objects of their own can have each other
        let mut lists = HashSet::new();
        let mut to_see = vec![drawing.clone()];
        while let Some(drawing) = to_see.pop() {
            let of = drawing.as_reference();
            let Some(drawing) = self.resolved(Some(&drawing)) else {
                continue;
            };
            let Some(dict) = drawing.as_dict() else {
                continue;
            };
            let subtype = self.document.entry_name(dict, "Subtype");
            let mut names = HashSet::new();
            match (&drawing, subtype.as_deref(), of) {
                (Object::Stream { .. }, None | Some("Form"), Some(of)) => {
                    names = self.names_of(of).as_ref().clone();
                },
                (Object::Dictionary(_), Some("Type3"), _) => {
                    if let Some(Object::Dictionary(glyphs)) = self.resolved(dict.get("CharProcs")) {
                        for of in glyphs.values().filter_map(Object::as_reference) {
                            names.extend(self.names_of(of).iter().cloned());
                        }
                    }
                },
                _ => continue,
            }
            let mut names = in_any_list(names);
            let resources = dict.get("Resources");
            let is_seen = resources
                .and_then(Object::as_reference)
                .is_some_and(|of| !lists.insert(of));
            if let Some(Object::Dictionary(own)) = self.resolved(resources) {
                for kind in NAMED {
                    if let Some(Object::Dictionary(list)) = self.resolved(own.get(kind)) {
                        names.retain(|(of, name)| *of != kind || !list.contains_key(name));
                    }
                }
                if !is_seen {
                    for drawing in self.drawings(&own) {
                        match drawing {
                            Object::Reference(of) => borrowed.drawings.push(of),
                            drawing => to_see.push(drawing),
                        }
                    }
                }
            }
            borrowed.names.extend(names);
        }
        borrowed
    }

    /// The names in a form's content, or a glyph's.
    fn names_of(&mut self, of: ObjectRef) -> Rc<HashSet<String>> {
        if let Some(names) = self.names.get(&of) {
            return names.clone();
        }
        let content = self
            .document
            .load_object(of)
            .and_then(|stream| self.document.decode_stream_with_encryption(&stream, of));
        let names = Rc::new(names_in(&content.unwrap_or_default()));
        self.names.insert(of, names.clone());
        names
    }

    /// What `resources` has that can draw with resources: fonts, forms, patterns
    /// and masks.
    fn drawings(&self, resources: &Dictionary) -> Vec<Object> {
        let entries = |kind: &str| match self.resolved(resources.get(kind)) {
            Some(Object::Dictionary(entries)) => entries.into_values().collect(),
            _ => Vec::new(),
        };
        let mask = |state: Object| {
            let state = self.resolved(Some(&state))?;
            let mask = self.resolved(state.as_dict()?.get("SMask"))?;
            mask.as_dict()?.get("G").cloned()
        };
        let mut drawings = entries("Font");
        drawings.extend(entries("XObject"));
        drawings.extend(entries("Pattern"));
        drawings.extend(entries("ExtGState").into_iter().filter_map(mask));
        drawings
    }

    /// The drawings of a page's annotations.
    fn appearances(&self, page: &Dictionary) -> Vec<Object> {
        let Some(Object::Array(annotations)) = self.resolved(page.get("Annots")) else {
            return Vec::new();
        };
        let mut drawings = Vec::new();
        for annotation in &annotations {
            let annotation = self.resolved(Some(annotation));
            let looks = annotation
                .as_ref()
                .and_then(Object::as_dict)
                .and_then(|annotation| self.resolved(annotation.get("AP")));
            let Some(Object::Dictionary(looks)) = looks else {
                continue;
            };
            for look in looks.into_values() {
                match self.resolved(Some(&look)) {
                    // One for each state that a button can be in
                    Some(Object::Dictionary(states)) => drawings.extend(states.into_values()),
                    _ => drawings.push(look),
                }
            }
        }
        drawings
    }

    /// `resources` without the properties that marked content has, unless
    /// they say which layer it's in.
    fn resources(&mut self, mut resources: Dictionary) -> Dictionary {
        if let Some(Object::Dictionary(properties)) = self.resolved(resources.get("Properties")) {
            let layers = properties
                .into_iter()
                .filter(|(_, property)| {
                    let is_listed = property
                        .as_reference()
                        .is_some_and(|of| self.layers.contains(&of));
                    let property = self.resolved(Some(property));
                    let property = property.as_ref().and_then(Object::as_dict);
                    let kind = property.and_then(|property| kind(self.document, property));
                    is_listed || matches!(kind.as_deref(), Some("OCG" | "OCMD"))
                })
                .collect();
            resources.insert("Properties".into(), Object::Dictionary(layers));
        }
        self.map(&resources)
    }

    fn annotation(&mut self, annotation: &Object) -> Option<Object> {
        let annotation = self.resolved(Some(annotation))?;
        let annotation = annotation.as_dict()?;
        let subtype = shown(self.document, annotation)?;
        let mut kept = self.only(annotation, &ANNOTATION_KEYS);
        if !has_drawing(self.document, annotation) {
            kept.extend(self.only(annotation, &ANNOTATION_TEXTS));
        }
        kept.insert("Type".into(), name("Annot"));
        if subtype != "Widget" {
            return Some(Object::Dictionary(kept));
        }

        // A form lists its fields, so each is an object of its own
        let number = self.reserve();
        kept.extend(self.field(annotation, number));
        self.fields.push(number);
        self.unwritten_fields
            .push((number, Object::Dictionary(kept)));
        Some(reference(number))
    }

    /// What draws a field's value, for when it has no drawing or a reader
    /// makes its own.
    fn field(&mut self, widget: &Dictionary, number: usize) -> Dictionary {
        let mut kept = Dictionary::new();
        // Many can have the same parent, with a long list of its children
        let mut parents: Vec<ObjectRef> = Vec::new();
        let mut parent: Option<Arc<Object>> = None;
        loop {
            let this = match &parent {
                None => widget,
                Some(parent) => match parent.as_dict() {
                    Some(parent) => parent,
                    None => break,
                },
            };
            for key in FIELD_KEYS {
                if kept.contains_key(key) {
                    continue;
                }
                // A signature is a dictionary, and says who signed
                let value = self.resolved(this.get(key));
                if let Some(value) = value.filter(|value| value.as_dict().is_none()) {
                    let value = self.copy(&value, 0);
                    kept.insert(key.into(), value);
                }
            }
            let Some(of) = this.get("Parent").and_then(Object::as_reference) else {
                break;
            };
            if parents.contains(&of) || parents.len() == MAX_FIELD_PARENTS {
                break;
            }
            parents.push(of);
            parent = self.document.load_object_shared(of).ok();
            if parent.is_none() {
                break;
            }
        }
        if kept.get("FT").and_then(Object::as_name) == Some("Sig") {
            kept.remove("V");
        }
        // The look of a button, such as its caption and colours
        if let Some(Object::Dictionary(look)) = self.resolved(widget.get("MK")) {
            let look = self.only(&look, &["BC", "BG", "CA", "R"]);
            kept.insert("MK".into(), Object::Dictionary(look));
        }
        // Fields with the same name are one, so none keeps its own
        kept.insert("T".into(), Object::String(format!("{number}").into_bytes()));
        kept
    }

    /// The form that the pages' fields are in, with the fonts they're drawn in.
    fn form(&mut self) -> Option<Object> {
        if self.fields.is_empty() {
            return None;
        }
        let fields = self
            .fields
            .iter()
            .map(|number| reference(*number))
            .collect();
        let mut form = Dictionary::from([("Fields".to_string(), Object::Array(fields))]);
        let catalog = self.document.catalog().ok()?;
        if let Some(whole) = self.resolved(catalog.as_dict()?.get("AcroForm")) {
            form.extend(self.only(whole.as_dict()?, &["DR", "DA", "Q", "NeedAppearances"]));
        }
        Some(Object::Dictionary(form))
    }

    /// Which of the document's layers show.
    fn layers(&mut self) -> Option<Object> {
        let catalog = self.document.catalog().ok()?;
        let properties = self.resolved(catalog.as_dict()?.get("OCProperties"))?;
        let properties = properties.as_dict()?;
        let default = self.resolved(properties.get("D"))?;
        let default = self.only(default.as_dict()?, &["BaseState", "ON", "OFF"]);
        let mut layers = self.only(properties, &["OCGs"]);
        layers.insert("D".into(), Object::Dictionary(default));
        Some(Object::Dictionary(layers))
    }

    fn only(&mut self, dict: &Dictionary, keys: &[&str]) -> Dictionary {
        keys.iter()
            .filter_map(|key| Some((key.to_string(), self.copy(dict.get(*key)?, 0))))
            .collect()
    }

    fn map(&mut self, dict: &Dictionary) -> Dictionary {
        in_order(dict)
            .map(|(key, value)| (key.clone(), self.copy(value, 0)))
            .collect()
    }

    fn resolved(&self, object: Option<&Object>) -> Option<Object> {
        self.document.resolve_object(object?).ok()
    }

    /// `object` with its references to other objects as they're numbered here.
    fn copy(&mut self, object: &Object, depth: usize) -> Object {
        if depth > MAX_DEPTH {
            return Object::Null;
        }
        match object {
            Object::Reference(of) => {
                if let Some(number) = self.numbers.get(of) {
                    return reference(*number);
                }
                if self.numbers.len() >= MAX_OBJECTS {
                    return Object::Null;
                }
                let number = self.reserve();
                self.numbers.insert(*of, number);
                self.queue.push_back((*of, number));
                reference(number)
            },
            Object::Array(items) => Object::Array(
                items
                    .iter()
                    .map(|item| self.copy(item, depth + 1))
                    .collect(),
            ),
            Object::Dictionary(dict) if !draws(self.document, dict) => Object::Null,
            Object::Dictionary(dict) => {
                let kind = kind(self.document, dict);
                let is_kept = |key: &str| match kind.as_deref() {
                    Some("OCG") => LAYER_KEYS.contains(&key),
                    Some(_) => !DESCRIPTIONS.contains(&key),
                    None => true,
                };
                let kept = in_order(dict).filter(|(key, _)| is_kept(key));
                Object::Dictionary(
                    kept.map(|(key, value)| (key.clone(), self.copy(value, depth + 1)))
                        .collect(),
                )
            },
            // A stream is always an object of its own
            Object::Stream { .. } => Object::Null,
            plain => plain.clone(),
        }
    }

    fn write_queued(&mut self) -> Result<()> {
        while let Some((of, number)) = self.queue.pop_front() {
            let object = self.document.load_object(of).unwrap_or(Object::Null);
            let copied = match &object {
                Object::Stream { dict, .. } if !draws(self.document, dict) => Object::Null,
                Object::Stream { dict, data } => {
                    match self.document.decrypted_stream(dict, data, of) {
                        Ok((mut dict, mut data)) => {
                            dict.retain(|key, _| !STREAM_KEYS_LEFT_OUT.contains(&key.as_str()));
                            if !dict.contains_key("Filter") && data.len() >= LEAST_COMPRESSED {
                                data = compressed(&data)?;
                                dict.insert("Filter".into(), name("FlateDecode"));
                            }
                            // A form has resources, as a page does
                            let dict = match self.resolved(dict.get("Resources")) {
                                Some(Object::Dictionary(resources)) => {
                                    let resources = Object::Dictionary(self.resources(resources));
                                    dict.remove("Resources");
                                    let mut dict = self.map(&dict);
                                    dict.insert("Resources".into(), resources);
                                    dict
                                },
                                _ => self.map(&dict),
                            };
                            Object::Stream {
                                dict,
                                data: data.into(),
                            }
                        },
                        Err(_) => Object::Null,
                    }
                },
                Object::Dictionary(layer) if self.layers.contains(&of) => {
                    let mut layer = layer.clone();
                    layer.insert("Type".into(), name("OCG"));
                    self.copy(&Object::Dictionary(layer), 0)
                },
                other => self.copy(other, 0),
            };
            self.object(number, &copied)?;
        }
        Ok(())
    }

    fn object(&mut self, number: usize, object: &Object) -> Result<()> {
        self.offsets[number - 1] = Some(self.out.len());
        writeln!(self.out, "{number} 0 obj")?;
        self.value(object)?;
        self.out.extend_from_slice(b"\nendobj\n");
        Ok(())
    }

    fn value(&mut self, object: &Object) -> Result<()> {
        match object {
            Object::Null => self.out.extend_from_slice(b"null"),
            Object::Boolean(b) => write!(self.out, "{b}")?,
            Object::Integer(i) => write!(self.out, "{i}")?,
            // Never with an exponent, which PDF doesn't have
            Object::Real(r) if r.is_finite() => write!(self.out, "{r}")?,
            Object::Real(_) => self.out.push(b'0'),
            Object::String(bytes) => {
                self.out.push(b'<');
                for byte in bytes {
                    write!(self.out, "{byte:02X}")?;
                }
                self.out.push(b'>');
            },
            Object::Name(name) => self.name(name)?,
            Object::Array(items) => {
                self.out.push(b'[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        self.out.push(b' ');
                    }
                    self.value(item)?;
                }
                self.out.push(b']');
            },
            Object::Dictionary(dict) => self.entries(dict)?,
            Object::Stream { dict, data } => {
                let mut dict = dict.clone();
                dict.insert("Length".into(), Object::Integer(data.len() as i64));
                self.entries(&dict)?;
                self.out.extend_from_slice(b"\nstream\n");
                self.out.extend_from_slice(data);
                self.out.extend_from_slice(b"\nendstream");
            },
            Object::Reference(of) => write!(self.out, "{} 0 R", of.id)?,
        }
        Ok(())
    }

    fn entries(&mut self, dict: &Dictionary) -> Result<()> {
        self.out.extend_from_slice(b"<<");
        for (key, value) in in_order(dict) {
            self.name(key)?;
            self.out.push(b' ');
            self.value(value)?;
        }
        self.out.extend_from_slice(b">>");
        Ok(())
    }

    fn name(&mut self, name: &str) -> Result<()> {
        self.out.push(b'/');
        for byte in crate::lexer::name_to_bytes(name) {
            if byte.is_ascii_graphic() && !b"#/%()<>[]{}".contains(&byte) {
                self.out.push(byte);
            } else {
                write!(self.out, "#{byte:02X}")?;
            }
        }
        Ok(())
    }

    fn finish(mut self, catalog: usize) -> Result<Vec<u8>> {
        let start = self.out.len();
        let size = self.offsets.len() + 1;
        write!(self.out, "xref\n0 {size}\n0000000000 65535 f \n")?;
        for offset in &self.offsets {
            let offset =
                offset.ok_or_else(|| Error::InvalidPdf("an object isn't written".into()))?;
            writeln!(self.out, "{offset:010} 00000 n ")?;
        }
        write!(
            self.out,
            "trailer\n<</Root {catalog} 0 R/Size {size}>>\nstartxref\n{start}\n%%EOF\n"
        )?;
        Ok(self.out)
    }
}

/// `dict`'s entries, always in the same order, so that the same pages always
/// give the same file.
fn in_order(dict: &Dictionary) -> impl Iterator<Item = (&String, &Object)> {
    dict.iter().collect::<BTreeMap<_, _>>().into_iter()
}

fn compressed(data: &[u8]) -> Result<Vec<u8>> {
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(data)?;
    Ok(encoder.finish()?)
}

/// The names in a page's content, which are what it uses, and others that
/// look like one in its strings and images.
fn names_in(content: &[u8]) -> HashSet<String> {
    content
        .split(|byte| *byte == b'/')
        .skip(1)
        .map(|after| {
            let regular = |byte: &u8| !b" \t\r\n\x0C\0()<>[]{}%".contains(byte);
            let end = after
                .iter()
                .position(|byte| !regular(byte))
                .unwrap_or(after.len());
            crate::lexer::decode_name_bytes(&after[..end])
        })
        .collect()
}

/// The layers that a document lists.
fn layers_of(document: &PdfDocument) -> HashSet<ObjectRef> {
    let resolved = |object: &Object| document.resolve_object(object).ok();
    let listed = || {
        let catalog = document.catalog().ok()?;
        let properties = resolved(catalog.as_dict()?.get("OCProperties")?)?;
        resolved(properties.as_dict()?.get("OCGs")?)
    };
    match listed() {
        Some(Object::Array(layers)) => layers.iter().filter_map(Object::as_reference).collect(),
        _ => HashSet::new(),
    }
}

/// The kind of an annotation that's seen on its page.
fn shown(document: &PdfDocument, annotation: &Dictionary) -> Option<String> {
    let kind = document.entry_name(annotation, "Subtype")?;
    let flags = document.entry_integer(annotation, "F").unwrap_or(0);
    let is_shown = !ANNOTATIONS_LEFT_OUT.contains(&kind.as_str()) && flags & NOT_SHOWN == 0;
    is_shown.then_some(kind)
}

/// Whether an annotation has a drawing that can be used.
fn has_drawing(document: &PdfDocument, annotation: &Dictionary) -> bool {
    let resolved = |object: Option<&Object>| document.resolve_object(object?).ok();
    let is_drawing = |object: &Object| {
        resolved(Some(object)).is_some_and(|look| match &look {
            Object::Stream { data, .. } => !data.is_empty(),
            _ => false,
        })
    };
    let Some(Object::Dictionary(looks)) = resolved(annotation.get("AP")) else {
        return false;
    };
    match resolved(looks.get("N")) {
        // One for each state that a button can be in
        Some(Object::Dictionary(states)) => match document.entry_name(annotation, "AS") {
            Some(state) => states.get(&state).is_some_and(is_drawing),
            None => false,
        },
        Some(look) => is_drawing(&look),
        None => false,
    }
}

/// Whether a page has an annotation with a drawing of its own, such as a stamp.
pub(crate) fn shows_a_note(document: &PdfDocument, page: &Dictionary) -> bool {
    let resolved = |object: &Object| document.resolve_object(object).ok();
    let Some(Object::Array(annotations)) = page.get("Annots").and_then(resolved) else {
        return false;
    };
    annotations.iter().filter_map(resolved).any(|annotation| {
        annotation.as_dict().is_some_and(|annotation| {
            shown(document, annotation).is_some_and(|kind| kind != "Link")
                && has_drawing(document, annotation)
        })
    })
}

/// Whether a dictionary could be part of a drawing. It may be one of things by
/// the names that the document gave them, such as a font `/EF` or an image
/// `/S`, so a key says what it is only with its value.
pub(crate) fn draws(document: &PdfDocument, dict: &Dictionary) -> bool {
    let is_script = document.entry_name(dict, "S").as_deref() == Some("JavaScript");
    let is_left_out =
        kind(document, dict).is_some_and(|kind| TYPES_LEFT_OUT.contains(&kind.as_str()));
    !is_left_out && !is_script && !has_files(document, dict)
}

/// Whether a dictionary is of attached files (ISO 32000-1 Table 44): their
/// streams are in its `EF`, by the systems they're for.
fn has_files(document: &PdfDocument, dict: &Dictionary) -> bool {
    let files = dict
        .get("EF")
        .and_then(|files| document.resolve_object(files).ok());
    matches!(files, Some(Object::Dictionary(files))
        if ["F", "UF", "DOS", "Mac", "Unix"].iter().any(|system| files.contains_key(*system)))
}

fn kind(document: &PdfDocument, dict: &Dictionary) -> Option<String> {
    document.entry_name(dict, "Type")
}

fn name(name: &str) -> Object {
    Object::Name(name.to_string())
}

fn reference(number: usize) -> Object {
    Object::Reference(ObjectRef::new(number as u32, 0))
}

fn dictionary<'k>(entries: impl IntoIterator<Item = (&'k str, Object)>) -> Object {
    Object::Dictionary(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}
